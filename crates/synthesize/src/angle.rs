use core::Compiler;
use std::ops::Neg;

use circuit::Circuit;
use parity_matrix::CNotRzXYH;
use pauli::{PauliGadget, PauliLetter, PauliString};

pub struct EightPi {
	pub eights: i32,
}

impl Neg for &'_ EightPi {
	type Output = EightPi;

	fn neg(self) -> Self::Output {
		EightPi {
			eights: -self.eights,
		}
	}
}

/// Ignores device at it just maps gates to gadgets.
pub struct ConvertToGadgets;

impl<I: ToGadgets<A>, A, D> Compiler<Circuit<I>, Circuit<PauliGadget<A>>, D> for ConvertToGadgets {
	fn compile(&self, input: Circuit<I>, _: &D) -> Circuit<PauliGadget<A>> {
		let gadgets: Vec<_> = input
			.gates
			.into_iter()
			.flat_map(|g| g.to_gadgets())
			.collect();

		Circuit { gates: gadgets }
	}
}

pub trait ToGadgets<T> {
	fn to_gadgets(&self) -> Vec<PauliGadget<T>>;
}

impl ToGadgets<EightPi> for CNotRzXYH {
	fn to_gadgets(&self) -> Vec<PauliGadget<EightPi>> {
		match self {
			CNotRzXYH::CNot(cnot) => {
				let mut string = PauliString::z(*cnot.control());
				string.set(*cnot.target(), PauliLetter::X);

				vec![
					PauliGadget {
						angle: EightPi { eights: 2 },
						string: PauliString::z(*cnot.control()),
					},
					PauliGadget {
						angle: EightPi { eights: 2 },
						string: PauliString::x(*cnot.target()),
					},
					PauliGadget {
						angle: EightPi { eights: -2 },
						string,
					},
				]
			}
			CNotRzXYH::Rz(rz) => vec![PauliGadget {
				angle: EightPi {
					eights: rz.angle.0 as i32,
				},
				string: PauliString::z(rz.target),
			}],
			CNotRzXYH::X(x) => vec![PauliGadget {
				angle: EightPi { eights: 4 },
				string: PauliString::x(x.target),
			}],
			CNotRzXYH::Y(y) => vec![PauliGadget {
				angle: EightPi { eights: 4 },
				string: PauliString::y(y.target),
			}],
			CNotRzXYH::H(h) => vec![
				PauliGadget {
					angle: EightPi { eights: 2 },
					string: PauliString::z(h.target),
				},
				PauliGadget {
					angle: EightPi { eights: 2 },
					string: PauliString::x(h.target),
				},
				PauliGadget {
					angle: EightPi { eights: 2 },
					string: PauliString::z(h.target),
				},
			],
		}
	}
}
