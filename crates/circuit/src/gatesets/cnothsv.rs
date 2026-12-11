use core::{Invertible, OperatorEq, TargetQubits};
use rand::RngExt;
use std::iter;

use misc::IterEnum2;
use pauli::Clifford;

use crate::{
	RandomGate,
	gates::{CNot, H, S, Sdagger, V, Vdagger},
};

pub enum CNotHSV {
	CNot(CNot),
	H(H),
	S(S),
	V(V),
	Sdagger(Sdagger),
	Vdagger(Vdagger),
}

impl From<CNot> for CNotHSV {
	fn from(value: CNot) -> Self {
		Self::CNot(value)
	}
}

impl From<H> for CNotHSV {
	fn from(value: H) -> Self {
		Self::H(value)
	}
}

impl From<S> for CNotHSV {
	fn from(value: S) -> Self {
		Self::S(value)
	}
}

impl From<V> for CNotHSV {
	fn from(value: V) -> Self {
		Self::V(value)
	}
}

impl From<Sdagger> for CNotHSV {
	fn from(value: Sdagger) -> Self {
		Self::Sdagger(value)
	}
}

impl From<Vdagger> for CNotHSV {
	fn from(value: Vdagger) -> Self {
		Self::Vdagger(value)
	}
}

impl Clifford for CNotHSV {
	fn conjugate(&self, pauli_string: &pauli::PauliString) -> (bool, pauli::PauliString) {
		match self {
			CNotHSV::CNot(cnot) => cnot.conjugate(pauli_string),
			CNotHSV::H(h) => h.conjugate(pauli_string),
			CNotHSV::S(s) => s.conjugate(pauli_string),
			CNotHSV::V(v) => v.conjugate(pauli_string),
			CNotHSV::Sdagger(sdagger) => sdagger.conjugate(pauli_string),
			CNotHSV::Vdagger(vdagger) => vdagger.conjugate(pauli_string),
		}
	}
}

impl TargetQubits for CNotHSV {
	fn target_qubits(&self) -> impl Iterator<Item = usize> {
		match self {
			CNotHSV::CNot(cnot) => IterEnum2::Iter1(cnot.target_qubits()),
			CNotHSV::H(h) => IterEnum2::Iter2(iter::once(h.target)),
			CNotHSV::S(s) => IterEnum2::Iter2(iter::once(s.target)),
			CNotHSV::V(v) => IterEnum2::Iter2(iter::once(v.target)),
			CNotHSV::Sdagger(sdagger) => IterEnum2::Iter2(iter::once(sdagger.target)),
			CNotHSV::Vdagger(vdagger) => IterEnum2::Iter2(iter::once(vdagger.target)),
		}
	}
}

impl Invertible for CNotHSV {
	type Inverse = Self;

	fn inverse(&self) -> Self::Inverse {
		match self {
			CNotHSV::CNot(cnot) => CNotHSV::CNot(*cnot),
			CNotHSV::H(h) => CNotHSV::H(*h),
			CNotHSV::S(s) => CNotHSV::Sdagger(Sdagger { target: s.target }),
			CNotHSV::V(s) => CNotHSV::Vdagger(Vdagger { target: s.target }),
			CNotHSV::Sdagger(sdagger) => CNotHSV::S(S {
				target: sdagger.target,
			}),
			CNotHSV::Vdagger(vdagger) => CNotHSV::V(V {
				target: vdagger.target,
			}),
		}
	}
}

impl OperatorEq for CNotHSV {
	fn operator_eq(&self, other: &Self) -> bool {
		matches!(
			(self, other),
			(Self::CNot(_), Self::CNot(_))
				| (Self::H(_), Self::H(_))
				| (Self::S(_), Self::S(_))
				| (Self::V(_), Self::V(_))
				| (Self::Sdagger(_), Self::Sdagger(_))
				| (Self::Vdagger(_), Self::Vdagger(_))
		)
	}
}

impl RandomGate for CNotHSV {
	fn random<R: rand::prelude::Rng>(n_qubits: usize, rng: &mut R) -> Self {
		match rng.random_range(0..6) {
			0 => Self::CNot(CNot::random(n_qubits, rng)),
			1 => Self::H(H::random(n_qubits, rng)),
			2 => Self::S(S::random(n_qubits, rng)),
			3 => Self::V(V::random(n_qubits, rng)),
			4 => Self::Sdagger(Sdagger::random(n_qubits, rng)),
			_ => Self::Vdagger(Vdagger::random(n_qubits, rng)),
		}
	}
}
