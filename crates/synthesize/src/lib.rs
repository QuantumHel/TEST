mod angle;
mod parts;
mod to_even_arity_gadgets;

use circuit::Circuit;
use clifford_tableau::CliffordTableau;
use core::{
	Compiler, Invertible, MapQubits, TargetQubits, connectivity::Connectivity, qubit_map::QubitMap,
};
use graph::{Edge, Graph};
use pauli::{Clifford, CliffordAngle, PauliGadget, PauliLetter};
use std::{iter::Once, ops::Neg};

pub use angle::{ConvertToGadgets, EightPi, ToGadgets};
pub use parts::*;

pub struct Synthesize<Mapper, Pick, Decompose, Solver> {
	pub mapper: Mapper,
	pub pick_next: Pick,
	pub decompose: Decompose,
	pub tableau_solver: Solver,
}

pub enum CliffordAndSingle<T: Clifford, A> {
	Clifford(T),
	Single {
		letter: PauliLetter,
		qubit: usize,
		angle: A,
	},
}

enum CliffordAndSingleTargetQubitsIterator<I: Iterator<Item = usize>> {
	Clifford(I),
	Single(Once<usize>),
}

impl<I: Iterator<Item = usize>> Iterator for CliffordAndSingleTargetQubitsIterator<I> {
	type Item = usize;

	fn next(&mut self) -> Option<Self::Item> {
		match self {
			CliffordAndSingleTargetQubitsIterator::Clifford(iter) => iter.next(),
			CliffordAndSingleTargetQubitsIterator::Single(iter) => iter.next(),
		}
	}
}

impl<T: Clifford + TargetQubits, A> TargetQubits for CliffordAndSingle<T, A> {
	fn target_qubits(&self) -> impl Iterator<Item = usize> {
		match self {
			CliffordAndSingle::Clifford(clifford) => {
				CliffordAndSingleTargetQubitsIterator::Clifford(clifford.target_qubits())
			}
			CliffordAndSingle::Single { qubit, .. } => {
				CliffordAndSingleTargetQubitsIterator::Single(std::iter::once(*qubit))
			}
		}
	}
}

impl<T: Clifford, A> From<T> for CliffordAndSingle<T, A> {
	fn from(value: T) -> Self {
		CliffordAndSingle::Clifford(value)
	}
}

pub enum Cliffords<T> {
	Clifford(T),
	Gadget(PauliGadget<CliffordAngle>),
}

impl<
	Mapper: InitialQubitMapper<A, Connectivity<E>>,
	Pick: SelectGadget<C, A, Connectivity<E>>,
	Decompose: DecomposeGadget<C, A, Connectivity<E>>,
	Solver: DecomposeTableau<C, A, Connectivity<E>>,
	E: Edge,
	A,
	C: Clifford + TargetQubits + Invertible<Inverse = C>,
>
	Compiler<
		Circuit<PauliGadget<A>>,
		(QubitMap, Circuit<CliffordAndSingle<C, A>>, QubitMap),
		Connectivity<E>,
	> for Synthesize<Mapper, Pick, Decompose, Solver>
where
	for<'a> &'a A: Neg<Output = A>,
	for<'b> CliffordAngle: TryFrom<&'b A>,
{
	fn compile(
		&self,
		mut input: Circuit<PauliGadget<A>>,
		device: &Connectivity<E>,
	) -> (QubitMap, Circuit<CliffordAndSingle<C, A>>, QubitMap) {
		let input_map = self.mapper.initial_mapping(&input, device);
		for (a, b) in input_map.non_trivial_mappings() {
			assert!(
				device.get_node(a).is_some(),
				"Initial qubit mapping maps from qubit that is not in connectivity"
			);
			assert!(
				device.get_node(b).is_some(),
				"Initial qubit mapping maps to qubit that is not in connectivity"
			);
		}
		for gate in input.gates.iter_mut() {
			gate.map_qubits(&input_map);
		}

		let mut pick_state = Pick::State::default();
		let mut decompose_state = Decompose::State::default();

		let mut circuit: Circuit<CliffordAndSingle<C, A>> = Circuit::default();
		let mut tableau_content: Vec<Cliffords<C>> = Vec::new();

		let mut i = 0;
		while i < input.len() {
			if input.gates.get(i).unwrap().len() == 0 {
				let _ = input.gates.remove(i);
				continue;
			}

			let Ok(clifford) =
				TryInto::<CliffordAngle>::try_into(&input.gates.get(i).unwrap().angle)
			else {
				i += 1;
				continue;
			};

			let gadget = input.gates.remove(i);
			let clifford_gadget = PauliGadget {
				angle: clifford,
				string: gadget.string,
			};

			let inverse = clifford_gadget.inverse();
			for after in input.gates.iter_mut().skip(i) {
				after.push_cliffor(&inverse);
			}

			tableau_content.push(Cliffords::Gadget(clifford_gadget));
		}

		while !input.is_empty() {
			let mut selectable = Vec::new();

			'outer: for (i, gadget) in input.iter().enumerate() {
				for before in input.iter().take(i) {
					if !gadget.string.commutes_with(&before.string) {
						continue 'outer;
					}
				}

				selectable.push(i);
			}

			let state = SynthesizeState {
				internal_state: &mut pick_state,
				circuit: &circuit,
				tableau_content: &tableau_content,
				device,
				remaining: &input.gates,
			};
			let next = self.pick_next.select_gadget(&selectable, state);
			if !selectable.contains(&next) {
				panic!("SelectGadget selected gadget that was not in selectable");
			}

			let mut selected = input.gates.remove(next);

			let state = SynthesizeState {
				internal_state: &mut decompose_state,
				circuit: &circuit,
				tableau_content: &tableau_content,
				device,
				remaining: &input.gates,
			};
			let decompose_gates = self.decompose.decompose_gadget(&selected, state);

			for gate in decompose_gates {
				if !device.supports(&gate) {
					panic!(
						"DecomposeGadget returned a Clifford that is not supported by connectivity"
					);
				}
				selected.push_cliffor(&gate);
				for gadget in input.gates.iter_mut() {
					gadget.push_cliffor(&gate);
				}

				tableau_content.push(Cliffords::Clifford(gate.inverse()));
				circuit.push(CliffordAndSingle::Clifford(gate));
			}

			if selected.len() != 1 {
				panic!("DecomposeGadget did not convert the gadget to len 1")
			}

			let (qubit, letter) = selected.string.enumerate_non_trivial().next().unwrap();
			circuit.push(CliffordAndSingle::Single {
				letter,
				qubit,
				angle: selected.angle,
			});
		}

		let mut tableau = CliffordTableau::default();
		for clifford in tableau_content.iter().rev() {
			match clifford {
				Cliffords::Clifford(clifford) => tableau.merge_clifford(clifford),
				Cliffords::Gadget(gadget) => tableau.merge_clifford(gadget),
			}
		}

		let state = SynthesizeState {
			internal_state: &mut Solver::State::default(),
			circuit: &circuit,
			tableau_content: &tableau_content,
			device,
			remaining: &input.gates,
		};
		let (tableau_gates, tableau_map) = self.tableau_solver.compile(tableau.clone(), &state);
		for (a, b) in tableau_map.non_trivial_mappings() {
			assert!(
				device.get_node(a).is_some(),
				"Final qubit map (from tableau solver) maps from qubit that is not in connectivity"
			);
			assert!(
				device.get_node(b).is_some(),
				"Final qubit map (from tableau solver) maps to qubit that is not in connectivity"
			);
		}
		let mut tableau_check = CliffordTableau::default();
		for clifford in tableau_gates {
			if !device.supports(&clifford) {
				panic!("Tableau solver returned a clifford that is not supported by connectivity");
			}
			tableau_check.merge_clifford(&clifford);
			circuit.push(clifford);
		}
		tableau_check.merge_qubit_map(&tableau_map);
		assert_eq!(tableau_check, tableau);

		let final_map = tableau_map.combine(&input_map.clone().as_reversed());
		(input_map, circuit, final_map)
	}
}

impl<
	Mapper: InitialQubitMapper<A, ()>,
	Pick: SelectGadget<C, A, ()>,
	Decompose: DecomposeGadget<C, A, ()>,
	Solver: DecomposeTableau<C, A, ()>,
	A,
	C: Clifford + TargetQubits + Invertible<Inverse = C>,
> Compiler<Circuit<PauliGadget<A>>, (QubitMap, Circuit<CliffordAndSingle<C, A>>, QubitMap), ()>
	for Synthesize<Mapper, Pick, Decompose, Solver>
where
	for<'a> &'a A: Neg<Output = A>,
	for<'b> CliffordAngle: TryFrom<&'b A>,
{
	fn compile(
		&self,
		mut input: Circuit<PauliGadget<A>>,
		device: &(),
	) -> (QubitMap, Circuit<CliffordAndSingle<C, A>>, QubitMap) {
		let input_map = self.mapper.initial_mapping(&input, device);
		for gate in input.gates.iter_mut() {
			gate.map_qubits(&input_map);
		}

		let mut pick_state = Pick::State::default();
		let mut decompose_state = Decompose::State::default();

		let mut circuit: Circuit<CliffordAndSingle<C, A>> = Circuit::default();
		let mut tableau_content: Vec<Cliffords<C>> = Vec::new();
		let mut i = 0;
		while i < input.len() {
			if input.gates.get(i).unwrap().len() == 0 {
				let _ = input.gates.remove(i);
				continue;
			}

			let Ok(clifford) =
				TryInto::<CliffordAngle>::try_into(&input.gates.get(i).unwrap().angle)
			else {
				i += 1;
				continue;
			};

			let gadget = input.gates.remove(i);
			let clifford_gadget = PauliGadget {
				angle: clifford,
				string: gadget.string,
			};

			let inverse = clifford_gadget.inverse();
			for after in input.gates.iter_mut().skip(i) {
				after.push_cliffor(&inverse);
			}

			tableau_content.push(Cliffords::Gadget(clifford_gadget));
		}

		while !input.is_empty() {
			let mut selectable = Vec::new();

			'outer: for (i, gadget) in input.iter().enumerate() {
				for before in input.iter().take(i) {
					if !gadget.string.commutes_with(&before.string) {
						continue 'outer;
					}
				}

				selectable.push(i);
			}

			let state = SynthesizeState {
				internal_state: &mut pick_state,
				circuit: &circuit,
				tableau_content: &tableau_content,
				device,
				remaining: &input.gates,
			};
			let next = self.pick_next.select_gadget(&selectable, state);
			if !selectable.contains(&next) {
				panic!("SelectGadget selected gadget that was not in selectable");
			}

			let mut selected = input.gates.remove(next);

			let state = SynthesizeState {
				internal_state: &mut decompose_state,
				circuit: &circuit,
				tableau_content: &tableau_content,
				device,
				remaining: &input.gates,
			};
			let decompose_gates = self.decompose.decompose_gadget(&selected, state);

			for gate in decompose_gates {
				selected.push_cliffor(&gate);
				for gadget in input.gates.iter_mut() {
					gadget.push_cliffor(&gate);
				}

				tableau_content.push(Cliffords::Clifford(gate.inverse()));
				circuit.push(CliffordAndSingle::Clifford(gate));
			}

			if selected.len() != 1 {
				panic!("DecomposeGadget did not convert the gadget to len 1")
			}

			let (qubit, letter) = selected.string.enumerate_non_trivial().next().unwrap();
			circuit.push(CliffordAndSingle::Single {
				letter,
				qubit,
				angle: selected.angle,
			});
		}

		let mut tableau = CliffordTableau::default();
		for clifford in tableau_content.iter().rev() {
			match clifford {
				Cliffords::Clifford(clifford) => tableau.merge_clifford(clifford),
				Cliffords::Gadget(gadget) => tableau.merge_clifford(gadget),
			}
		}

		let state = SynthesizeState {
			internal_state: &mut Solver::State::default(),
			circuit: &circuit,
			tableau_content: &tableau_content,
			device,
			remaining: &input.gates,
		};
		let (tableau_gates, tableau_map) = self.tableau_solver.compile(tableau.clone(), &state);
		let mut tableau_check = CliffordTableau::default();
		for clifford in tableau_gates {
			tableau_check.merge_clifford(&clifford);
			circuit.push(clifford);
		}
		tableau_check.merge_qubit_map(&tableau_map);
		assert_eq!(tableau_check, tableau);

		let final_map = tableau_map.combine(&input_map.clone().as_reversed());
		(input_map, circuit, final_map)
	}
}

#[cfg(test)]
mod tests {
	use core::{Compiler, CompilerExt, connectivity::ConstConnectivityEdge};

	use circuit::Circuit;
	use clifford_tableau::to_even_arity_gadgets::ToEvenArityGadgets;
	use parity_matrix::CNotRzXYH;
	use pauli::{CliffordAngle, PauliGadget};
	use rand::SeedableRng;
	use rand_chacha::ChaCha8Rng;

	use crate::{CliffordAndSingle, ConvertToGadgets, EightPi, Synthesize, TrivialMapping};

	#[test]
	fn synthesize_no_panic_toevenaritygadgets() {
		const GATE_SIZE: usize = 4;
		const QUBITS: usize = 10;
		const GATES: usize = QUBITS * 100;
		const ROUNDS: usize = 10;

		let mut rng = ChaCha8Rng::seed_from_u64(67);
		let convert = ConvertToGadgets;

		let synthesize = Synthesize {
			mapper: TrivialMapping,
			decompose: ToEvenArityGadgets::<GATE_SIZE>::new().unwrap(),
			pick_next: ToEvenArityGadgets::<GATE_SIZE>::new().unwrap(),
			tableau_solver: ToEvenArityGadgets::<GATE_SIZE>::new().unwrap(),
		};

		let compiler = convert.chain(synthesize);
		for round in 1..=ROUNDS {
			let circuit: Circuit<CNotRzXYH> = Circuit::random(GATES, QUBITS, &mut rng);
			let _ = compiler.compile(circuit, &());
			println!("Did not panic in round {round}");
		}
	}

	#[test]
	fn dasynthesize_no_panic_toevenaritygadgets_connectivity() {
		const GATE_SIZE: usize = 4;
		const QUBITS: usize = 10;
		const GATES: usize = QUBITS * 100;
		const ROUNDS: usize = 10;

		let mut rng = ChaCha8Rng::seed_from_u64(67);
		let connectivity = ConstConnectivityEdge::<GATE_SIZE>::create_line(QUBITS);

		let convert = ConvertToGadgets;

		let synthesize = Synthesize {
			mapper: TrivialMapping,
			decompose: ToEvenArityGadgets::<GATE_SIZE>::new().unwrap(),
			pick_next: ToEvenArityGadgets::<GATE_SIZE>::new().unwrap(),
			tableau_solver: ToEvenArityGadgets::<GATE_SIZE>::new().unwrap(),
		};

		let compiler = convert.chain(synthesize);
		for round in 1..=ROUNDS {
			let input: Circuit<CNotRzXYH> = Circuit::random(GATES, QUBITS, &mut rng);
			let (_, output, _): (
				_,
				Circuit<CliffordAndSingle<PauliGadget<CliffordAngle>, EightPi>>,
				_,
			) = compiler.compile(input, &connectivity);
			for gate in output {
				assert!(connectivity.supports(&gate));
			}
			println!("Did not panic in round {round}");
		}
	}
}
