use std::ops::Neg;

use crate::PauliString;

pub trait Clifford {
	/// Given `self` $U$, and `pauli_string` $P$ returns $UPU^\dagger$.
	///
	/// The return value is a tuple containing a [bool] corresponding to a
	/// negative sign, and the resulting [PauliString] (which does not have an
	/// iternal sign).
	fn conjugate(&self, pauli_string: &PauliString) -> (bool, PauliString);
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CliffordAngle {
	NegPiOver2,
	NegPiOver4,
	Zero,
	PiOver4,
	PiOver2,
}

impl Neg for CliffordAngle {
	type Output = CliffordAngle;

	fn neg(self) -> Self {
		match self {
			CliffordAngle::NegPiOver2 => CliffordAngle::PiOver2,
			CliffordAngle::NegPiOver4 => CliffordAngle::PiOver4,
			CliffordAngle::Zero => CliffordAngle::Zero,
			CliffordAngle::PiOver4 => CliffordAngle::NegPiOver4,
			CliffordAngle::PiOver2 => CliffordAngle::NegPiOver2,
		}
	}
}

impl Neg for &'_ CliffordAngle {
	type Output = CliffordAngle;

	fn neg(self) -> CliffordAngle {
		match self {
			CliffordAngle::NegPiOver2 => CliffordAngle::PiOver2,
			CliffordAngle::NegPiOver4 => CliffordAngle::PiOver4,
			CliffordAngle::Zero => CliffordAngle::Zero,
			CliffordAngle::PiOver4 => CliffordAngle::NegPiOver4,
			CliffordAngle::PiOver2 => CliffordAngle::NegPiOver2,
		}
	}
}
