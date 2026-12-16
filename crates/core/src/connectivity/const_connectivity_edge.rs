use graph::{Cardinality, ConstCardinalityEdge, Edge};

use super::Connectivity;

#[derive(Debug)]
pub struct ConstConnectivityEdge<const ARITY: usize> {
	nodes: [usize; ARITY],
}

impl<const ARITY: usize> Edge for ConstConnectivityEdge<ARITY> {
	fn weight(&self) -> f64 {
		1.
	}

	fn nodes(&self) -> Vec<usize> {
		self.nodes.to_vec()
	}
}

impl<const ARITY: usize> ConstCardinalityEdge for ConstConnectivityEdge<ARITY> {
	type CARDINALITY = Cardinality<ARITY>;
}

impl<const ARITY: usize> ConstConnectivityEdge<ARITY> {
	pub fn new(nodes: [usize; ARITY]) -> Self {
		Self { nodes }
	}

	/// # Create Line
	///
	/// Creates a line connectivity with minimal overlap.
	///
	/// # Panics
	///
	/// if ARITY < 2
	pub fn create_line(min_qubit_count: usize) -> Connectivity<Self> {
		if ARITY < 2 {
			panic!("Connectivity needs to have edges of at least size 2")
		}

		if min_qubit_count == 0 {
			return Connectivity::new();
		}

		// Does not work with min_qubit_count == 0, but does not need as we
		// return already above in that case
		let n_groups = (min_qubit_count.saturating_sub(ARITY)).div_ceil(ARITY - 1) + 1;
		let mut connectivity = Connectivity::new();
		for i in 0..n_groups {
			let start = i * (ARITY - 1);
			let nodes: [usize; ARITY] = std::array::from_fn(|i| start + i);
			connectivity.add_edge(Self::new(nodes));
		}

		connectivity
	}

	/// # Create Square Grid
	///
	/// Creates a square grid connectivity with minimal overlap.
	/// # Panics
	///
	/// if ARITY < 2
	pub fn create_square_grid(min_qubit_count: usize) -> Connectivity<Self> {
		if ARITY < 2 {
			panic!("Connectivity needs to have edges of at least size 2")
		}

		if min_qubit_count == 0 {
			return Connectivity::new();
		}

		let mut layers = 2; // same as rows and columns
		let mut n_qubits = 4 * (ARITY - 1);

		let side_add = ARITY - 1 + ARITY - 2;
		let outer_corner = 2 * (ARITY - 1) + ARITY - 2; // add 2 times
		let inner_corner = 1 + 2 * (ARITY - 2); // add 1 times

		while n_qubits < min_qubit_count {
			n_qubits += 2 * outer_corner;
			n_qubits += inner_corner;
			n_qubits += 2 * (layers - 2) * side_add;
			layers += 1;
		}

		// Layering order
		//  0  1  2  3
		//  4  5  6  7
		//  8  9 10 11
		// 12 13 14 15
		let mut connectivity = Connectivity::new();

		for group in 0..(layers - 1) {
			let offset = group * (ARITY - 1);
			let nodes: [usize; ARITY] = std::array::from_fn(|i| offset + i);
			connectivity.add_edge(Self::new(nodes));
		}

		let qubits_in_row = 1 + (layers - 1) * (ARITY - 1);
		let layer_size_in_qubits = qubits_in_row + layers * (ARITY - 2);

		for row in 1..layers {
			let row_offset = row * layer_size_in_qubits;
			for group in 0..(layers - 1) {
				let offset = row_offset + group * (ARITY - 1);
				let nodes: [usize; ARITY] = std::array::from_fn(|i| offset + i);
				connectivity.add_edge(Self::new(nodes));
			}

			let last_offset = (row - 1) * layer_size_in_qubits;
			for col in 0..layers {
				let end = row_offset + col * (ARITY - 1);
				let start = end - layer_size_in_qubits;
				let between_start = last_offset + qubits_in_row + col * (ARITY - 2);

				let nodes: [usize; ARITY] = std::array::from_fn(|i| match i {
					0 => start,
					last if last == ARITY - 1 => end,
					mid => between_start + mid - 1,
				});
				connectivity.add_edge(Self::new(nodes));
			}
		}

		connectivity
	}
}
