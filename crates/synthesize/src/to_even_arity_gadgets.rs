use core::{Compiler, connectivity::Connectivity, qubit_map::QubitMap};
use std::collections::BTreeSet;

use circuit::Circuit;
use clifford_tableau::{CliffordTableau, to_even_arity_gadgets::ToEvenArityGadgets};
use graph::{Cardinality, ConstCardinalityEdge, Edge, Graph, GraphExt};
use pauli::{Clifford, CliffordAngle, PauliGadget, PauliLetter, PauliString};

use crate::{DecomposeGadget, SelectGadget, Statefull, SynthesizeState};

impl<const ARITY: usize> Statefull for ToEvenArityGadgets<ARITY> {
	type State = ();
}

impl<const ARITY: usize, A> DecomposeGadget<PauliGadget<CliffordAngle>, A, ()>
	for ToEvenArityGadgets<ARITY>
{
	fn decompose_gadget(
		&self,
		gadget: &PauliGadget<A>,
		_: SynthesizeState<'_, Self, PauliGadget<CliffordAngle>, A, ()>,
	) -> Vec<PauliGadget<CliffordAngle>> {
		let mut result: Vec<PauliGadget<CliffordAngle>> = Vec::new();
		if gadget.len() < 2 {
			return result;
		}

		let mut string = gadget.string.clone();

		while string.len() > 2 * ARITY - 2 {
			let mut new_string = PauliString::id();
			for (i, letter) in string.enumerate_non_trivial() {
				new_string.set(i, letter);
				if new_string.len() == ARITY {
					break;
				}
			}

			// makes it so that we anticommute
			let (index, letter) = new_string.enumerate_non_trivial().next().unwrap();
			new_string.set(index, letter.next());
			let gadget = PauliGadget {
				angle: CliffordAngle::PiOver4,
				string: new_string,
			};
			string = gadget.conjugate(&string).1;
			result.push(gadget);
		}

		// if even and not ARITY, make it so that we are uneven and under 4
		if string.len().is_multiple_of(2) && string.len() != ARITY {
			let mut new_string = PauliString::id();
			for (i, letter) in string.enumerate_non_trivial() {
				new_string.set(i, letter);
				if new_string.len() == ARITY {
					break;
				}
			}

			// makes it so that we anticommute
			let (index, letter) = new_string.enumerate_non_trivial().next().unwrap();
			new_string.set(index, letter.next());

			// make sure that the len is correct
			for qubit in 0..ARITY {
				if new_string.len() == ARITY {
					break;
				}
				if new_string.get(qubit) == PauliLetter::I {
					new_string.set(qubit, PauliLetter::X);
				}
			}

			let gadget = PauliGadget {
				angle: CliffordAngle::PiOver4,
				string: new_string,
			};
			string = gadget.conjugate(&string).1;
			result.push(gadget);
		}

		assert!(string.len() % 2 == 1 || string.len() == ARITY);

		// if uneven make it so that we get to ARITY
		if string.len() % 2 == 1 {
			if string.len() < ARITY {
				let mut new_string = PauliString::id();
				for (i, letter) in string.enumerate_non_trivial() {
					new_string.set(i, letter.next());
				}

				// add qubits
				for qubit in 0..ARITY {
					// new string contains letters on same locations as string
					if new_string.get(qubit) == PauliLetter::I {
						new_string.set(qubit, PauliLetter::X);
					}

					if new_string.len() == ARITY {
						break;
					}
				}

				let gadget = PauliGadget {
					angle: CliffordAngle::PiOver4,
					string: new_string,
				};
				string = gadget.conjugate(&string).1;
				result.push(gadget);
			} else {
				// This clause is for len > ARITY so we need to remove qubits
				let mut new_string = PauliString::id();
				for (i, (letter_i, letter)) in
					string.enumerate_non_trivial().take(ARITY).enumerate()
				{
					// We need to to end up with n letters. This means that we
					// need to remove exp.len() - n letters. This means that
					// from the n many letters, we only want to keep
					// n - (exp.len() -n ) = 2n - exp.len() many.
					// As these are the ones we keep, we make them anticommute
					// (the amount is always uneven because exp.len() is)
					if i < 2 * ARITY - string.len() {
						new_string.set(letter_i, letter.next());
					} else {
						new_string.set(letter_i, letter);
					}
				}

				let gadget = PauliGadget {
					angle: CliffordAngle::PiOver4,
					string: new_string,
				};
				string = gadget.conjugate(&string).1;
				result.push(gadget);
			}
		}

		assert_eq!(string.len(), ARITY);

		// convert to single qubit one
		{
			let mut new_string = PauliString::id();
			for (i, letter) in string.enumerate_non_trivial() {
				new_string.set(i, letter);
				if new_string.len() == ARITY {
					break;
				}
			}

			// makes it so that we anticommute
			let (index, letter) = new_string.enumerate_non_trivial().next().unwrap();
			new_string.set(index, letter.next());
			let gadget = PauliGadget {
				angle: CliffordAngle::PiOver4,
				string: new_string,
			};
			string = gadget.conjugate(&string).1;
			result.push(gadget);
		}
		assert_eq!(string.len(), 1);

		result
	}
}

impl<const ARITY: usize, E: ConstCardinalityEdge<CARDINALITY = Cardinality<ARITY>>, A>
	DecomposeGadget<PauliGadget<CliffordAngle>, A, Connectivity<E>> for ToEvenArityGadgets<ARITY>
{
	fn decompose_gadget(
		&self,
		gadget: &PauliGadget<A>,
		state: SynthesizeState<'_, Self, PauliGadget<CliffordAngle>, A, Connectivity<E>>,
	) -> Vec<PauliGadget<CliffordAngle>> {
		let mut string = gadget.string.clone();
		let mut result: Vec<PauliGadget<CliffordAngle>> = Vec::new();
		let terminals: Vec<_> = string.non_trivial_indices();
		if terminals.len() < 2 {
			return result;
		}
		let mut tree = state.device.steiner_tree(&terminals);

		while !tree.is_empty() {
			let leaf_edges: Vec<_> = tree.enumerate_leaf_edges().map(|(i, _)| i).collect();
			for edge_index in leaf_edges {
				let edge = tree.get_edge(edge_index).unwrap();

				let usable_qubits: BTreeSet<_> = edge.original.nodes().into_iter().collect();
				let dirty_qubits: BTreeSet<_> = usable_qubits
					.iter()
					.copied()
					.filter(|q| string.get(*q) != PauliLetter::I)
					.collect();
				let goal_options: BTreeSet<_> = usable_qubits
					.iter()
					.copied()
					.filter(|q| match tree.get_node(*q) {
						Some(qubit) => qubit.edges().len() > 1,
						_ => false,
					})
					.collect();

				let need_to_solve: Vec<_> = dirty_qubits.difference(&goal_options).collect();
				if need_to_solve.is_empty() {
					// Nothing to solve
					for qubit in usable_qubits.difference(&goal_options) {
						tree.remove_node(*qubit);
					}
					tree.remove_edge(edge_index);
					continue;
				}

				let goal = match goal_options.first() {
					Some(&goal) => goal,
					_ => {
						assert!(tree.iter_edges().count() == 1);
						*usable_qubits.first().unwrap()
					}
				};

				let reduced_string = {
					let mut new_string = PauliString::default();
					for qubit in usable_qubits.iter() {
						new_string.set(*qubit, string.get(*qubit));
					}
					new_string
				};

				let extras: [usize; ARITY] = edge.original.nodes().try_into().unwrap();
				for new_string in simple_solver::<ARITY>(reduced_string, goal, &extras) {
					let gadget = PauliGadget {
						angle: CliffordAngle::PiOver4,
						string: new_string,
					};
					string = gadget.conjugate(&string).1;
					result.push(gadget);
				}

				for qubit in usable_qubits.difference(&goal_options) {
					tree.remove_node(*qubit);
				}
				tree.remove_edge(edge_index);
			}
		}
		result
	}
}

pub fn simple_solver<const ARITY: usize>(
	mut string: PauliString,
	end_qubit: usize,
	usable: &[usize; ARITY],
) -> Vec<PauliString> {
	let mut pushing: Vec<PauliString> = Vec::new();

	while string.len() > 2 * ARITY - 2 {
		let mut new_string = PauliString::id();
		for (i, letter) in string.enumerate_non_trivial() {
			if i != end_qubit {
				new_string.set(i, letter);
				if new_string.len() == ARITY {
					break;
				}
			}
		}

		// makes it so that we anticommute
		let a = new_string.enumerate_non_trivial().collect::<Vec<_>>();
		let (index, letter) = a.first().unwrap();
		new_string.set(*index, letter.next());
		let gadget = PauliGadget {
			angle: CliffordAngle::PiOver4,
			string: new_string,
		};
		string = gadget.conjugate(&string).1;
		pushing.push(gadget.string);
	}

	// Make sure that the end_qubit has a letter
	if string.get(end_qubit) == PauliLetter::I {
		let mut new_string = PauliString::id();
		new_string.set(end_qubit, PauliLetter::X);

		let mut n_remove = (string.len() + 1).saturating_sub(ARITY);
		if n_remove % 2 == 1 {
			n_remove += 1;
		}
		let n_remove = n_remove.min(ARITY - 2);
		let mut iter = string.enumerate_non_trivial();
		for _ in 0..n_remove {
			let (index, letter) = iter.next().unwrap();
			new_string.set(index, letter);
		}

		let mut rest: Vec<_> = iter.collect();
		let additional = if !rest.is_empty() && rest.len() % 2 == 0 {
			Some(rest.pop().unwrap())
		} else {
			None
		};

		for (index, letter) in rest {
			if new_string.len() == ARITY {
				break;
			}
			new_string.set(index, letter.next());
		}

		for qubit in usable.iter() {
			if new_string.len() == ARITY {
				break;
			}

			if new_string.get(*qubit) != PauliLetter::I {
				continue;
			}

			if let Some((additional, _)) = additional
				&& qubit == &additional
			{
				continue;
			}

			new_string.set(*qubit, PauliLetter::X);
		}

		// We may need to remove one more. This is because we need to anticommute on uneven amount
		if new_string.len() < ARITY {
			assert_eq!(new_string.len(), ARITY - 1);
			assert!(additional.is_some());
			let (index, letter) = additional.unwrap();
			new_string.set(index, letter);
		}

		assert_eq!(new_string.len(), ARITY);
		let gadget = PauliGadget {
			angle: CliffordAngle::PiOver4,
			string: new_string,
		};
		string = gadget.conjugate(&string).1;
		pushing.push(gadget.string);
	}

	assert_ne!(string.get(end_qubit), PauliLetter::I);

	// if even and not 4, make it so that we are uneven and under 4
	if string.len().is_multiple_of(2) && string.len() != ARITY {
		let mut new_string = PauliString::id();

		// anticummute on target to keep it
		new_string.set(end_qubit, string.get(end_qubit).next());

		// remove as many as possible
		let iter = string
			.enumerate_non_trivial()
			.filter(|(i, _)| *i != end_qubit);
		for (index, letter) in iter {
			if new_string.len() == ARITY {
				break;
			}
			new_string.set(index, letter);
		}

		// make sure that the len is correct
		for qubit in usable.iter() {
			if new_string.len() == ARITY {
				break;
			}

			if new_string.get(*qubit) == PauliLetter::I {
				new_string.set(*qubit, PauliLetter::X);
			}
		}

		let gadget = PauliGadget {
			angle: CliffordAngle::PiOver4,
			string: new_string,
		};
		string = gadget.conjugate(&string).1;
		pushing.push(gadget.string);
	}

	assert!(string.len() % 2 == 1 || string.len() == ARITY);

	// if uneven make it so that we get to 4
	if string.len() % 2 == 1 {
		if string.len() < ARITY {
			// add qubits
			let mut new_string = PauliString::id();
			for (i, letter) in string.enumerate_non_trivial() {
				new_string.set(i, letter.next());
			}

			// these are added
			for qubit in usable.iter() {
				if new_string.get(*qubit) == PauliLetter::I {
					new_string.set(*qubit, PauliLetter::X);
					if new_string.len() == ARITY {
						break;
					}
				}
			}

			let gadget = PauliGadget {
				angle: CliffordAngle::PiOver4,
				string: new_string,
			};
			string = gadget.conjugate(&string).1;
			pushing.push(gadget.string);
		} else {
			// remove qubits
			let mut letters: Vec<(usize, PauliLetter)> = string
				.enumerate_non_trivial()
				.filter(|(i, _)| *i != end_qubit)
				.take(ARITY)
				.collect();

			// These are the ones we keep (we make them anticommute)
			for (_, l) in letters.iter_mut().take(2 * ARITY - string.len()) {
				*l = l.next();
			}

			let mut new_string = PauliString::id();
			for (i, l) in letters {
				new_string.set(i, l);
			}

			let gadget = PauliGadget {
				angle: CliffordAngle::PiOver4,
				string: new_string,
			};
			string = gadget.conjugate(&string).1;
			pushing.push(gadget.string);
		}
	}

	assert_eq!(string.len(), ARITY);

	// convert to single qubit one
	let mut to_single = string.clone();
	to_single.set(end_qubit, string.get(end_qubit).next());
	let gadget = PauliGadget {
		angle: CliffordAngle::PiOver4,
		string: to_single,
	};
	string = gadget.conjugate(&string).1;
	pushing.push(gadget.string);

	assert_eq!(string.len(), 1);
	assert_ne!(string.get(end_qubit), PauliLetter::I);
	pushing
}

impl<const ARITY: usize, C: Clifford, A> SelectGadget<C, A, ()> for ToEvenArityGadgets<ARITY> {
	fn select_gadget(
		&self,
		selectable: &[usize],
		state: SynthesizeState<'_, Self, C, A, ()>,
	) -> usize {
		*selectable
			.iter()
			.min_by_key(|i| {
				let len = state.remaining.get(**i).unwrap().len();
				if len == 1 {
					return 0;
				}
				if len < ARITY {
					return if len.is_multiple_of(2) { 3 } else { 2 };
				}

				let len_over = (len - ARITY) as f64;
				let mut k = (len_over / (ARITY - 1) as f64).ceil() as usize;

				// Make sure that k is even if and only if len is
				if k % 2 != len % 2 {
					k += 1
				}

				k + 1
			})
			.unwrap()
	}
}

impl<const ARITY: usize, C: Clifford, A, E: ConstCardinalityEdge<CARDINALITY = Cardinality<ARITY>>>
	SelectGadget<C, A, Connectivity<E>> for ToEvenArityGadgets<ARITY>
{
	fn select_gadget(
		&self,
		selectable: &[usize],
		state: SynthesizeState<'_, Self, C, A, Connectivity<E>>,
	) -> usize {
		*selectable
			.iter()
			.min_by_key(|i| {
				let string = &state.remaining.get(**i).unwrap().string;
				if string.len() == 1 {
					return 0;
				}

				let terminals: Vec<_> = string.enumerate_non_trivial().map(|(i, _)| i).collect();
				let tree = state.device.steiner_tree(&terminals);
				tree.iter_edges().count()
			})
			.unwrap()
	}
}

impl<'a, const ARITY: usize, A>
	Compiler<
		CliffordTableau,
		(Circuit<PauliGadget<CliffordAngle>>, QubitMap),
		SynthesizeState<'a, Self, PauliGadget<CliffordAngle>, A, ()>,
	> for ToEvenArityGadgets<ARITY>
{
	fn compile(
		&self,
		input: CliffordTableau,
		device: &SynthesizeState<'a, Self, PauliGadget<CliffordAngle>, A, ()>,
	) -> (Circuit<PauliGadget<CliffordAngle>>, QubitMap) {
		(self.compile(input, device.device), QubitMap::default())
	}
}

impl<'a, const ARITY: usize, E: Edge + ConstCardinalityEdge<CARDINALITY = Cardinality<ARITY>>, A>
	Compiler<
		CliffordTableau,
		(Circuit<PauliGadget<CliffordAngle>>, QubitMap),
		SynthesizeState<'a, Self, PauliGadget<CliffordAngle>, A, Connectivity<E>>,
	> for ToEvenArityGadgets<ARITY>
{
	fn compile(
		&self,
		input: CliffordTableau,
		device: &SynthesizeState<'a, Self, PauliGadget<CliffordAngle>, A, Connectivity<E>>,
	) -> (Circuit<PauliGadget<CliffordAngle>>, QubitMap) {
		(self.compile(input, device.device), QubitMap::default())
	}
}
