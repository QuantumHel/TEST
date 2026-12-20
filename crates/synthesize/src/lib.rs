mod angle;
mod to_even_arity_gadgets;

use circuit::Circuit;
use clifford_tableau::CliffordTableau;
use core::{Compiler, Invertible, TargetQubits, connectivity::Connectivity};
use graph::Edge;
use pauli::{Clifford, CliffordAngle, PauliGadget, PauliLetter};
use std::{iter::Once, ops::Neg};

pub use angle::{ConvertToGadgets, EightPi, ToGadgets};

pub trait SelectGadget<D> {
	/// Returns the index of the remaining gadget that should be decomposed next.
	///
	/// All valid options (indices) are contained in selectable
	fn select_gadget<A>(
		&self,
		selectable: &[usize],
		remaining: &[PauliGadget<A>],
		device: &D,
	) -> usize;
}

pub trait DecomposeGadget<T: Clifford, D> {
	fn decompose_gadget<A>(
		&self,
		gadget: &PauliGadget<A>,
		remaining: &[PauliGadget<A>],
		device: &D,
	) -> Vec<T>;
}

pub struct Synthesize<Pick, Decompose, Solver> {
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

enum Cliffords<T> {
	Clifford(T),
	Gadget(PauliGadget<CliffordAngle>),
}

impl<
	Pick: SelectGadget<Connectivity<E>>,
	Decompose: DecomposeGadget<T, Connectivity<E>>,
	Solver: Compiler<CliffordTableau, Circuit<T>, Connectivity<E>>,
	E: Edge,
	A,
	T: Clifford + TargetQubits + Invertible<Inverse = T>,
> Compiler<Circuit<PauliGadget<A>>, Circuit<CliffordAndSingle<T, A>>, Connectivity<E>>
	for Synthesize<Pick, Decompose, Solver>
where
	for<'a> &'a A: Neg<Output = A>,
	for<'b> CliffordAngle: TryFrom<&'b A>,
{
	fn compile(
		&self,
		mut input: Circuit<PauliGadget<A>>,
		device: &Connectivity<E>,
	) -> Circuit<CliffordAndSingle<T, A>> {
		let mut circuit: Circuit<CliffordAndSingle<T, A>> = Circuit::default();
		let mut tableau_content: Vec<Cliffords<T>> = Vec::new();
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

			let next = self
				.pick_next
				.select_gadget(&selectable, &input.gates, device);
			if !selectable.contains(&next) {
				panic!("SelectGadget selected gadget that was not in selectable");
			}

			let mut selected = input.gates.remove(next);

			let decompose_gates = self
				.decompose
				.decompose_gadget(&selected, &input.gates, device);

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
		for clifford in tableau_content.into_iter().rev() {
			match clifford {
				Cliffords::Clifford(clifford) => tableau.merge_clifford(&clifford),
				Cliffords::Gadget(gadget) => tableau.merge_clifford(&gadget),
			}
		}

		let tableau_output = self.tableau_solver.compile(tableau.clone(), device);
		let mut tableau_check = CliffordTableau::default();
		for clifford in tableau_output {
			if !device.supports(&clifford) {
				panic!("Tableau solver returned a clifford that is not supported by connectivity");
			}
			tableau_check.merge_clifford(&clifford);
			circuit.push(clifford);
		}
		assert_eq!(tableau_check, tableau);

		circuit
	}
}

impl<
	Pick: SelectGadget<()>,
	Decompose: DecomposeGadget<T, ()>,
	Solver: Compiler<CliffordTableau, Circuit<T>, ()>,
	A,
	T: Clifford + TargetQubits + Invertible<Inverse = T>,
> Compiler<Circuit<PauliGadget<A>>, Circuit<CliffordAndSingle<T, A>>, ()>
	for Synthesize<Pick, Decompose, Solver>
where
	for<'a> &'a A: Neg<Output = A>,
	for<'b> CliffordAngle: TryFrom<&'b A>,
{
	fn compile(
		&self,
		mut input: Circuit<PauliGadget<A>>,
		device: &(),
	) -> Circuit<CliffordAndSingle<T, A>> {
		let mut circuit: Circuit<CliffordAndSingle<T, A>> = Circuit::default();
		let mut tableau_content: Vec<Cliffords<T>> = Vec::new();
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

			let next = self
				.pick_next
				.select_gadget(&selectable, &input.gates, device);
			if !selectable.contains(&next) {
				panic!("SelectGadget selected gadget that was not in selectable");
			}

			let mut selected = input.gates.remove(next);

			let decompose_gates = self
				.decompose
				.decompose_gadget(&selected, &input.gates, device);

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
		for clifford in tableau_content.into_iter().rev() {
			match clifford {
				Cliffords::Clifford(clifford) => tableau.merge_clifford(&clifford),
				Cliffords::Gadget(gadget) => tableau.merge_clifford(&gadget),
			}
		}

		let tableau_output = self.tableau_solver.compile(tableau.clone(), device);
		let mut tableau_check = CliffordTableau::default();
		for clifford in tableau_output {
			tableau_check.merge_clifford(&clifford);
			circuit.push(clifford);
		}
		assert_eq!(tableau_check, tableau);

		circuit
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

	use crate::{CliffordAndSingle, ConvertToGadgets, EightPi, Synthesize};

	#[test]
	fn synthesize_no_panic_toevenaritygadgets() {
		const GATE_SIZE: usize = 4;
		const QUBITS: usize = 10;
		const GATES: usize = QUBITS * 100;
		const ROUNDS: usize = 10;

		let mut rng = ChaCha8Rng::seed_from_u64(67);
		let convert = ConvertToGadgets;

		let synthesize = Synthesize {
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
			decompose: ToEvenArityGadgets::<GATE_SIZE>::new().unwrap(),
			pick_next: ToEvenArityGadgets::<GATE_SIZE>::new().unwrap(),
			tableau_solver: ToEvenArityGadgets::<GATE_SIZE>::new().unwrap(),
		};

		let compiler = convert.chain(synthesize);
		for round in 1..=ROUNDS {
			let input: Circuit<CNotRzXYH> = Circuit::random(GATES, QUBITS, &mut rng);
			let output: Circuit<CliffordAndSingle<PauliGadget<CliffordAngle>, EightPi>> =
				compiler.compile(input, &connectivity);
			for gate in output {
				assert!(connectivity.supports(&gate));
			}
			println!("Did not panic in round {round}");
		}
	}
}
