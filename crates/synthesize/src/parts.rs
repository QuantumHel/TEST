use core::{Compiler, qubit_map::QubitMap};

use circuit::Circuit;
use clifford_tableau::CliffordTableau;
use pauli::{Clifford, PauliGadget};

use crate::{CliffordAndSingle, Cliffords};

pub trait Statefull {
	type State: Default;
}

pub struct SynthesizeState<'a, T: Statefull + ?Sized, C: Clifford, A, D> {
	pub internal_state: &'a mut T::State,
	/// The current synthesize result,
	pub circuit: &'a Circuit<CliffordAndSingle<C, A>>,
	/// The already collected Cliffords that will be merged into the tableau.
	/// These will be merged in reverse order, and new additions will go at the
	/// end (will be merged before these).
	pub tableau_content: &'a [Cliffords<C>],
	/// The gadgets will be synthesized
	pub remaining: &'a [PauliGadget<A>],
	/// The device that gives constraints. (Usually connectivity constraint.)
	pub device: &'a D,
}

pub trait InitialQubitMapper<A, D> {
	fn initial_mapping(&self, input: &Circuit<PauliGadget<A>>, device: &D) -> QubitMap;
}

/// Maps each qubit i to qubit i
pub struct TrivialMapping;

impl<A, D> InitialQubitMapper<A, D> for TrivialMapping {
	fn initial_mapping(&self, _: &Circuit<PauliGadget<A>>, _: &D) -> QubitMap {
		QubitMap::default()
	}
}

pub trait SelectGadget<C: Clifford, A, D>: Statefull {
	/// Returns the index of the remaining gadget that should be decomposed next.
	///
	/// All valid options (indices) are contained in selectable
	fn select_gadget(
		&self,
		selectable: &[usize],
		state: SynthesizeState<'_, Self, C, A, D>,
	) -> usize;
}

pub trait DecomposeGadget<C: Clifford, A, D>: Statefull {
	fn decompose_gadget(
		&self,
		gadget: &PauliGadget<A>,
		state: SynthesizeState<'_, Self, C, A, D>,
	) -> Vec<C>;
}

pub trait DecomposeTableau<C: Clifford, A, D>: Statefull
where
	for<'a> Self:
		Compiler<CliffordTableau, (Circuit<C>, QubitMap), SynthesizeState<'a, Self, C, A, D>>,
{
}

impl<T: Statefull, C: Clifford, A, D> DecomposeTableau<C, A, D> for T where
	for<'a> T: Compiler<CliffordTableau, (Circuit<C>, QubitMap), SynthesizeState<'a, T, C, A, D>>
{
}
