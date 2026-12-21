mod delicate_solver;
mod simple_solver;

use core::{
	Compiler, Invertible,
	connectivity::{Connectivity, ConnectivityNode},
	qubit_map::QubitMap,
};
use std::{collections::BTreeSet, marker::PhantomData};

use circuit::Circuit;
use delicate_solver::{delicate_solver, fastest_delicate};
use graph::{Cardinality, ConstCardinalityEdge, Edge, Graph, GraphExt, subgraph::Subgraph};
use pauli::{CliffordAngle, PauliGadget, PauliLetter, PauliString};
use simple_solver::{fastest, simple_solver};

use crate::CliffordTableau;

/// Giving this to synthesize as chooser, decomposer, and tableau decomposition
/// leadst to an algorithm similar to https://arxiv.org/abs/2611.06139v1
pub struct ToEvenArityGadgets<const ARITY: usize> {
	/// This is here only so that users have to use the new function that checks
	/// the arity.
	_cant_construct: PhantomData<()>,
}

impl<const ARITY: usize> ToEvenArityGadgets<ARITY> {
	/// If ARITY is not a >0 even number the creation fails.
	pub fn new() -> Option<Self> {
		if ARITY == 0 || ARITY % 2 == 1 {
			return None;
		}

		Some(Self {
			_cant_construct: PhantomData,
		})
	}
}

impl<const ARITY: usize> Compiler<CliffordTableau, Circuit<PauliGadget<CliffordAngle>>>
	for ToEvenArityGadgets<ARITY>
{
	fn compile(&self, mut input: CliffordTableau, _: &()) -> Circuit<PauliGadget<CliffordAngle>> {
		decompose_full_connectivity(&mut input, ARITY)
	}
}

impl<const ARITY: usize> Compiler<CliffordTableau, (Circuit<PauliGadget<CliffordAngle>>, QubitMap)>
	for ToEvenArityGadgets<ARITY>
{
	fn compile(
		&self,
		mut input: CliffordTableau,
		_: &(),
	) -> (Circuit<PauliGadget<CliffordAngle>>, QubitMap) {
		(
			decompose_full_connectivity(&mut input, ARITY),
			QubitMap::default(),
		)
	}
}

impl<const ARITY: usize, E: Edge + ConstCardinalityEdge<CARDINALITY = Cardinality<ARITY>>>
	Compiler<CliffordTableau, Circuit<PauliGadget<CliffordAngle>>, Connectivity<E>>
	for ToEvenArityGadgets<ARITY>
{
	fn compile(
		&self,
		mut input: CliffordTableau,
		device: &Connectivity<E>,
	) -> Circuit<PauliGadget<CliffordAngle>> {
		decompose_with_connectivity::<ARITY, E>(&mut input, device)
	}
}

impl<const ARITY: usize, E: Edge + ConstCardinalityEdge<CARDINALITY = Cardinality<ARITY>>>
	Compiler<CliffordTableau, (Circuit<PauliGadget<CliffordAngle>>, QubitMap), Connectivity<E>>
	for ToEvenArityGadgets<ARITY>
{
	fn compile(
		&self,
		mut input: CliffordTableau,
		device: &Connectivity<E>,
	) -> (Circuit<PauliGadget<CliffordAngle>>, QubitMap) {
		(
			decompose_with_connectivity::<ARITY, E>(&mut input, device),
			QubitMap::default(),
		)
	}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum QubitProtection {
	X,
	Z,
	None,
}

fn decompose_with_connectivity<
	const ARITY: usize,
	E: Edge + ConstCardinalityEdge<CARDINALITY = Cardinality<ARITY>>,
>(
	tableau: &mut CliffordTableau,
	connectivity: &Connectivity<E>,
) -> Circuit<PauliGadget<CliffordAngle>> {
	let mut decomposition: Vec<PauliGadget<CliffordAngle>> = Vec::new();
	let terminals: Vec<_> = (0..tableau.size())
		.filter(|i| !tableau.is_identity_qubit_up_to_sign(*i))
		.collect();
	let mut tree = connectivity.steiner_tree(&terminals);

	while !tree.is_empty() {
		//let leaf_indices: Vec<_> = tree.enumerate_leaf_nodes().map(|(i, _)| i).collect();
		let leaf_edges: Vec<_> = tree.enumerate_leaf_edges().map(|(i, _)| i).collect();
		for edge_index in leaf_edges {
			//let Some(node) = tree.get_node(index) else {
			//	// already handled
			//	continue;
			//};
			//let Some(&edge_index) = node.edges().first() else {
			//	// Orphan node, meaning that it is not used or single qubit
			//	// operation.
			//	continue;
			//};
			let edge = tree.get_edge(edge_index).unwrap();

			let mut to_remove: Vec<usize> = Vec::default();
			for qubit in edge.original.nodes() {
				if tableau.is_identity_qubit_up_to_sign(qubit) {
					// already solved
					to_remove.push(qubit);
					continue;
				}
				let nnode = tree.get_node(qubit).unwrap();
				if nnode.edges().len() > 1 {
					// This qubit is also contained in another edge, and will
					// be handled later.
					continue;
				}

				decomposition.append(&mut solve_qubit_under_connectivity::<ARITY, E>(
					tableau,
					qubit,
					QubitProtection::None,
					PauliLetter::X,
					tree.clone(),
				));

				decomposition.append(&mut solve_qubit_under_connectivity::<ARITY, E>(
					tableau,
					qubit,
					QubitProtection::X,
					PauliLetter::Z,
					tree.clone(),
				));

				assert_eq!(tableau.get_x_row(qubit), PauliString::x(qubit));
				assert_eq!(tableau.get_z_row(qubit), PauliString::z(qubit)); // FAILS
				to_remove.push(qubit);
			}

			for qubit in to_remove {
				tree.remove_node(qubit);
			}
			tree.remove_edge(edge_index);
		}
	}

	// Fix signs (shared between with and without connectivity, put in own function)
	let last = tableau
		.x_signs
		.last_one()
		.unwrap_or_default()
		.max(tableau.z_signs.last_one().unwrap_or_default());

	for i in 0..=last {
		let x = tableau.x_signs.get(i);
		let z = tableau.z_signs.get(i);

		let string = match (x, z) {
			(true, true) => PauliString::y(i),
			(true, false) => PauliString::z(i),
			(false, true) => PauliString::x(i),
			_ => {
				continue;
			}
		};

		let gadget = PauliGadget {
			string: string.clone(),
			angle: CliffordAngle::NegPiOver4,
		};

		tableau.merge_clifford(&gadget);
		tableau.merge_clifford(&gadget);
		decomposition.push(gadget.inverse());
		decomposition.push(gadget.inverse());
	}

	assert_eq!(*tableau, CliffordTableau::id());

	Circuit {
		gates: decomposition.into_iter().rev().collect(),
	}
}

fn solve_qubit_under_connectivity<
	const ARITY: usize,
	E: Edge + ConstCardinalityEdge<CARDINALITY = Cardinality<ARITY>>,
>(
	tableau: &mut CliffordTableau,
	target: usize,
	protection: QubitProtection,
	target_letter: PauliLetter,
	mut tree: Subgraph<'_, ConnectivityNode, E>,
) -> Vec<PauliGadget<CliffordAngle>> {
	let mut result: Vec<PauliGadget<CliffordAngle>> = Vec::new();

	while !tree.is_empty() {
		let leaf_edges: Vec<_> = tree.enumerate_leaf_edges().map(|(i, _)| i).collect();
		for edge_index in leaf_edges {
			let edge = tree.get_edge(edge_index).unwrap();
			if edge.nodes().contains(&target) && tree.enumerate_edges().count() != 1 {
				continue;
			}

			let usable_qubits: BTreeSet<_> = edge.original.nodes().into_iter().collect();
			let dirty_qubits: BTreeSet<_> = usable_qubits
				.iter()
				.copied()
				.filter(|q| !tableau.is_identity_qubit_up_to_sign(*q))
				.collect();
			let goal_options: BTreeSet<_> = usable_qubits
				.iter()
				.copied()
				.filter(|q| match tree.get_node(*q) {
					Some(qubit) => qubit.edges().len() > 1,
					_ => false,
				})
				.collect();

			// These are in general
			let need_to_solve = dirty_qubits.difference(&goal_options);

			let original_string = match target_letter {
				PauliLetter::X => tableau.get_x_row(target),
				PauliLetter::Z => tableau.get_z_row(target),
				_ => panic!("Cant solve for Y or I"),
			};
			// These are what now
			let need_to_solve: Vec<_> = need_to_solve
				.into_iter()
				.copied()
				.filter(|q| original_string.get(*q) != PauliLetter::I)
				.collect();

			// we need to only handle qubits that are not goal and dirty without I
			if need_to_solve.is_empty() {
				// Nothing to solve
				for qubit in usable_qubits.difference(&goal_options) {
					tree.remove_node(*qubit);
				}
				tree.remove_edge(edge_index);
				continue;
			}

			let goal = if tree.iter_edges().count() == 1 {
				assert!(edge.original.nodes().contains(&target));
				target
			} else {
				let intersection = dirty_qubits.intersection(&goal_options);
				intersection
					.into_iter()
					.next()
					.copied()
					.unwrap_or_else(|| *goal_options.first().unwrap())
			};

			let string = {
				let mut string = PauliString::default();
				let original = match target_letter {
					PauliLetter::X => tableau.get_x_row(target),
					PauliLetter::Z => tableau.get_z_row(target),
					_ => panic!("Cant solve for Y or I"),
				};
				for qubit in usable_qubits.iter() {
					string.set(*qubit, original.get(*qubit));
				}
				string
			};

			let strings = if dirty_qubits.len() == ARITY {
				let dirty_qubits_vec: Vec<_> = dirty_qubits.iter().copied().collect();
				simple_solver(
					string,
					ARITY,
					goal,
					target_letter,
					&dirty_qubits_vec,
					if goal == target {
						protection
					} else {
						QubitProtection::None
					},
				)
			} else {
				let usable_qubits_vec: Vec<_> = usable_qubits.iter().copied().collect();
				delicate_solver(
					&string,
					ARITY,
					goal,
					target_letter,
					Some(&usable_qubits_vec),
				)
			};

			for string in strings {
				let gadget = PauliGadget {
					angle: CliffordAngle::PiOver4,
					string,
				};
				tableau.merge_clifford(&gadget);
				// the decomposition has the reverse operation
				result.push(gadget.inverse());
			}

			for qubit in usable_qubits.difference(&goal_options) {
				tree.remove_node(*qubit);
			}
			tree.remove_edge(edge_index);
		}
	}
	result
}

fn decompose_full_connectivity(
	tableau: &mut CliffordTableau,
	gate_size: usize,
) -> Circuit<PauliGadget<CliffordAngle>> {
	let mut decomposition: Vec<PauliGadget<CliffordAngle>> = Vec::new();
	let mut dirty_qubits: Vec<usize> = (0..tableau.size()).collect();

	while dirty_qubits.len() >= gate_size {
		let (qubit, letter) = fastest(tableau, &dirty_qubits, gate_size).unwrap();

		match letter {
			PauliLetter::X => {
				let x_moves = simple_solver(
					tableau.get_x_row(qubit),
					gate_size,
					qubit,
					PauliLetter::X,
					&dirty_qubits,
					QubitProtection::None,
				);
				for string in x_moves {
					let gadget = PauliGadget {
						angle: CliffordAngle::PiOver4,
						string,
					};
					tableau.merge_clifford(&gadget);
					// the decomposition has the reverse operation
					decomposition.push(gadget.inverse());
				}
				let z_moves = simple_solver(
					tableau.get_z_row(qubit),
					gate_size,
					qubit,
					PauliLetter::Z,
					&dirty_qubits,
					QubitProtection::X,
				);
				for string in z_moves {
					let gadget = PauliGadget {
						angle: CliffordAngle::PiOver4,
						string,
					};
					tableau.merge_clifford(&gadget);
					// the decomposition has the reverse operation
					decomposition.push(gadget.inverse());
				}
			}
			PauliLetter::Z => {
				let z_moves = simple_solver(
					tableau.get_z_row(qubit),
					gate_size,
					qubit,
					PauliLetter::Z,
					&dirty_qubits,
					QubitProtection::None,
				);
				for string in z_moves {
					let gadget = PauliGadget {
						angle: CliffordAngle::PiOver4,
						string,
					};
					tableau.merge_clifford(&gadget);
					// the decomposition has the reverse operation
					decomposition.push(gadget.inverse());
				}
				let x_moves = simple_solver(
					tableau.get_x_row(qubit),
					gate_size,
					qubit,
					PauliLetter::X,
					&dirty_qubits,
					QubitProtection::Z,
				);
				for string in x_moves {
					let gadget = PauliGadget {
						angle: CliffordAngle::PiOver4,
						string,
					};
					tableau.merge_clifford(&gadget);
					// the decomposition has the reverse operation
					decomposition.push(gadget.inverse());
				}
			}
			_ => unreachable!(),
		}

		// Now the qubit is not dirty anymore
		dirty_qubits.retain(|q| *q != qubit);
	}

	// then for remaining use delicate solver
	while !dirty_qubits.is_empty() {
		let (qubit, letter) = fastest_delicate(tableau, &dirty_qubits).unwrap();

		match letter {
			PauliLetter::X => {
				let x_moves = delicate_solver(
					&tableau.get_x_row(qubit),
					gate_size,
					qubit,
					PauliLetter::X,
					None,
				);
				for string in x_moves {
					let gadget = PauliGadget {
						angle: CliffordAngle::PiOver4,
						string,
					};
					tableau.merge_clifford(&gadget);
					// the decomposition has the reverse operation
					decomposition.push(gadget.inverse());
				}
				let z_moves = delicate_solver(
					&tableau.get_z_row(qubit),
					gate_size,
					qubit,
					PauliLetter::Z,
					None,
				);
				for string in z_moves {
					let gadget = PauliGadget {
						angle: CliffordAngle::PiOver4,
						string,
					};
					tableau.merge_clifford(&gadget);
					// the decomposition has the reverse operation
					decomposition.push(gadget.inverse());
				}
			}
			PauliLetter::Z => {
				let z_moves = delicate_solver(
					&tableau.get_z_row(qubit),
					gate_size,
					qubit,
					PauliLetter::Z,
					None,
				);
				for string in z_moves {
					let gadget = PauliGadget {
						angle: CliffordAngle::PiOver4,
						string,
					};
					tableau.merge_clifford(&gadget);
					// the decomposition has the reverse operation
					decomposition.push(gadget.inverse());
				}
				let x_moves = delicate_solver(
					&tableau.get_x_row(qubit),
					gate_size,
					qubit,
					PauliLetter::X,
					None,
				);
				for string in x_moves {
					let gadget = PauliGadget {
						angle: CliffordAngle::PiOver4,
						string,
					};
					tableau.merge_clifford(&gadget);
					// the decomposition has the reverse operation
					decomposition.push(gadget.inverse());
				}
			}
			_ => unreachable!(),
		}

		// Now the qubit is not dirty anymore
		dirty_qubits.retain(|q| *q != qubit);
	}

	// Fix signs
	let last = tableau
		.x_signs
		.last_one()
		.unwrap_or_default()
		.max(tableau.z_signs.last_one().unwrap_or_default());

	for i in 0..=last {
		let x = tableau.x_signs.get(i);
		let z = tableau.z_signs.get(i);

		let string = match (x, z) {
			(true, true) => PauliString::y(i),
			(true, false) => PauliString::z(i),
			(false, true) => PauliString::x(i),
			_ => {
				continue;
			}
		};

		let gadget = PauliGadget {
			string: string.clone(),
			angle: CliffordAngle::NegPiOver4,
		};

		tableau.merge_clifford(&gadget);
		tableau.merge_clifford(&gadget);
		decomposition.push(gadget.inverse());
		decomposition.push(gadget.inverse());
	}

	assert_eq!(*tableau, CliffordTableau::id());

	Circuit {
		gates: decomposition.into_iter().rev().collect(),
	}
}

#[cfg(test)]
mod tests {
	use circuit::{Circuit, gatesets::CNotHSV};
	use pauli::{CliffordAngle, PauliGadget};
	use rand::SeedableRng;
	use rand_chacha::ChaCha8Rng;

	use crate::{CliffordTableau, to_even_arity_gadgets::ToEvenArityGadgets};

	use core::{Compiler, connectivity::ConstConnectivityEdge};

	#[test]
	fn random_tableau_to_even_arity_full_connectivity_test() {
		const GATE_SIZE: usize = 4;
		const ROUNDS: usize = 10;
		const QUBITS: usize = 50;
		const GATES: usize = QUBITS * 100;
		let compiler = ToEvenArityGadgets::<GATE_SIZE>::new().unwrap();

		let mut rng = ChaCha8Rng::seed_from_u64(67);
		for round in 0..ROUNDS {
			let input: Circuit<CNotHSV> = Circuit::random(GATES, QUBITS, &mut rng);
			let mut tableau = CliffordTableau::id();
			for gate in input.iter() {
				tableau.merge_clifford(gate);
			}
			let result: Circuit<PauliGadget<CliffordAngle>> =
				compiler.compile(tableau.clone(), &());
			let mut result_tableau = CliffordTableau::id();
			for gate in result.iter() {
				result_tableau.merge_clifford(gate);
			}

			assert_eq!(result_tableau, tableau);
			println!(
				"Round {round} went from {} to {} multi qubit gates",
				input.filtered_len(|g| { matches!(g, CNotHSV::CNot(_)) }),
				result.filtered_len(|g| { g.len() > 1 })
			);
		}
	}

	#[test]
	fn random_tableau_to_even_arity_line_test() {
		const GATE_SIZE: usize = 4;
		const ROUNDS: usize = 10;
		const QUBITS: usize = 30;
		const GATES: usize = QUBITS * 100;
		let compiler = ToEvenArityGadgets::<GATE_SIZE>::new().unwrap();
		let connectivity = ConstConnectivityEdge::<GATE_SIZE>::create_line(QUBITS);

		let mut rng = ChaCha8Rng::seed_from_u64(67);
		for round in 0..ROUNDS {
			let input: Circuit<CNotHSV> = Circuit::random(GATES, QUBITS, &mut rng);
			let mut tableau = CliffordTableau::id();
			for gate in input.iter() {
				tableau.merge_clifford(gate);
			}
			let result: Circuit<PauliGadget<CliffordAngle>> =
				compiler.compile(tableau.clone(), &connectivity);
			let mut result_tableau = CliffordTableau::id();
			for gate in result.iter() {
				if !connectivity.supports(gate) {
					panic!("Broke connectivity constraints");
				}
				result_tableau.merge_clifford(gate);
			}

			assert_eq!(result_tableau, tableau);
			println!(
				"Round {round} went from {} to {} multi qubit gates",
				input.filtered_len(|g| { matches!(g, CNotHSV::CNot(_)) }),
				result.filtered_len(|g| { g.len() > 1 })
			);
		}
	}
}
