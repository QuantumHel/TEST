//! This module contains tools for working with Pauli exponentials.
//! FIXME: move me to another crate

mod clifford;
mod pauli_exp;
mod pauli_string;

use std::fmt;

pub use clifford::{Clifford, CliffordAngle};
pub use pauli_exp::PauliGadget;
pub use pauli_string::PauliString;

/// An enum with variants that correspond to the $X$, $Y$, and $Z$ Pauli matrices and $I$.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PauliLetter {
	I,
	X,
	Y,
	Z,
}

impl PauliLetter {
	pub fn commutes_with(&self, other: &Self) -> bool {
		(self == &PauliLetter::I) || (other == &PauliLetter::I) || (self == other)
	}

	pub fn anticommutes_with(&self, other: &Self) -> bool {
		!self.commutes_with(other)
	}

	/// This gives the next pauli matrix according to the (looping) order
	///
	/// X -> Y -> Z -> X ->
	///
	/// As a special case the next matrix after I is X.
	pub fn next(self) -> Self {
		match self {
			PauliLetter::I => PauliLetter::X,
			PauliLetter::X => PauliLetter::Y,
			PauliLetter::Y => PauliLetter::Z,
			PauliLetter::Z => PauliLetter::X,
		}
	}
}

impl fmt::Display for PauliLetter {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		let letter = match self {
			PauliLetter::I => 'I',
			PauliLetter::X => 'X',
			PauliLetter::Y => 'Y',
			PauliLetter::Z => 'Z',
		};

		write!(f, "{letter}")
	}
}
