use core::{Invertible, MapQubits, TargetQubits};
use std::ops::Neg;

use crate::{CliffordAngle, clifford::Clifford};

use super::PauliString;

/// An Pauli exponential $e^{i\theta P}$ where $\theta$ is a 'T' and $P$ a [PauliString].
#[derive(Debug, Clone, Default)]
pub struct PauliGadget<T> {
	pub string: PauliString,
	pub angle: T,
}

impl<T> PauliGadget<T> {
	/// The amount of non identity letters in the [PauliString]
	#[allow(clippy::len_without_is_empty)]
	pub fn len(&self) -> usize {
		self.string.len()
	}
}

impl<T> PauliGadget<T>
where
	for<'a> &'a T: Neg<Output = T>,
{
	/// Pushes a [Clifford] trough `self`.
	///
	/// We use the property that for a Pauli exponential $e^A$ and Clifford $U$
	/// it holds that:
	///
	/// $$Ue^A=Ue^AU^\dagger U=e^{UAU^\dagger}U.$$
	///
	/// ([Picturing Quantum Software Chapter 7](https://github.com/zxcalc/book)
	/// contains an explanation)
	pub fn push_cliffor<C: Clifford>(&mut self, clifford: &C) {
		let (sign, string) = clifford.conjugate(&self.string);
		self.string = string;
		if sign {
			self.angle = -&self.angle;
		}
	}
}

impl<T> Invertible for PauliGadget<T>
where
	for<'a> &'a T: Neg<Output = T>,
{
	type Inverse = Self;

	fn inverse(&self) -> Self::Inverse {
		Self {
			angle: -&self.angle,
			string: self.string.clone(),
		}
	}
}

impl<T> TargetQubits for PauliGadget<T> {
	fn target_qubits(&self) -> impl Iterator<Item = usize> {
		self.string.non_trivial_indices().into_iter()
	}
}

impl<T> MapQubits for PauliGadget<T> {
	fn try_map_qubits(
		&mut self,
		map: &core::qubit_map::PartialQubitMap,
	) -> Result<(), core::qubit_map::QubitIsNotMapped> {
		self.string.try_map_qubits(map)
	}
}

impl Clifford for PauliGadget<CliffordAngle> {
	fn conjugate(&self, pauli_string: &PauliString) -> (bool, PauliString) {
		match self.angle {
			CliffordAngle::NegPiOver4 | CliffordAngle::PiOver4 => {
				let new_x = &self.string.x ^ &pauli_string.x;
				let new_z = &self.string.z ^ &pauli_string.z;

				let non_i_self = &pauli_string.x | &pauli_string.z;
				let non_i_other = &self.string.x | &self.string.z;
				let anti_comm = non_i_self & non_i_other & (&new_x | &new_z);
				let n_anti_comm = anti_comm.count_ones();

				// Commutes
				if n_anti_comm.is_multiple_of(2) {
					return (false, pauli_string.clone());
				}

				let neg = matches!(self.angle, CliffordAngle::NegPiOver4);
				// Sign change fron n_changes and extra i
				let mut sign = match (n_anti_comm + 1) % 4 {
					0 => neg,
					2 => !neg,
					_ => unreachable!(),
				};

				// The amount of results -iAB for pauli matrices A and B.
				let minuses = (&self.string.z | &pauli_string.z)
					.and_not(&(&self.string.z ^ &pauli_string.x))
					.and_not(&(&pauli_string.z ^ &new_x));
				if minuses.count_ones() % 2 == 1 {
					sign = !sign;
				}

				let mut pauli_string = pauli_string.clone();
				pauli_string.x = new_x;
				pauli_string.z = new_z;

				(sign, pauli_string)
			}
			CliffordAngle::PiOver2 | CliffordAngle::NegPiOver2 => (
				self.string.anticommutes_with(pauli_string),
				pauli_string.clone(),
			),
			CliffordAngle::Zero => (false, pauli_string.clone()),
		}
	}
}
