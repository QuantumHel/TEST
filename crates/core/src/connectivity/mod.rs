mod const_connectivity_edge;
mod two_qubit_edge;
use std::collections::{HashSet, VecDeque};

pub use const_connectivity_edge::ConstConnectivityEdge;
use graph::prelude::*;
pub use two_qubit_edge::TwoQubitEdge;

use crate::TargetQubits;

#[derive(Debug, Default)]
pub struct ConnectivityNode {
	pub edges: Vec<usize>,
}

impl Node for ConnectivityNode {
	fn edges(&self) -> Vec<usize> {
		self.edges.clone()
	}
}

/// This is still missing many checks, for example edges that have same elements
/// with each other are accepted, but break things. This means that the user
/// needs to manage this case for now. Later this will give an error.
///
/// I think that I solution could be that edges contain the qubits that they act
/// on and a list of the specific gates for said qubit.
#[derive(Debug)]
pub struct Connectivity<T: Edge> {
	edges: Vec<T>,
	nodes: Vec<ConnectivityNode>,
}

impl<T: Edge> Default for Connectivity<T> {
	fn default() -> Self {
		Self {
			edges: Vec::new(),
			nodes: Vec::new(),
		}
	}
}

impl<T: Edge> Connectivity<T> {
	/// Need to make later a Connectivitybuilder, so that we can assume all
	/// connectivity graphs to be valid in that all qubits are connected
	/// somehow.
	pub fn new() -> Self {
		Self::default()
	}

	pub fn add_edge(&mut self, edge: T) {
		let edge_index = self.edges.len();

		for qubit in edge.nodes() {
			if self.nodes.len() <= qubit {
				self.nodes.resize_with(qubit + 1, ConnectivityNode::default);
			}
			self.nodes.get_mut(qubit).unwrap().edges.push(edge_index);
		}

		self.edges.push(edge);
	}

	pub fn edges(&self) -> &[T] {
		&self.edges
	}

	pub fn nodes(&self) -> &[ConnectivityNode] {
		&self.nodes
	}

	pub fn neighbors(&self, qubit: usize) -> Vec<usize> {
		self.nodes[qubit]
			.edges
			.iter()
			.flat_map(|e| {
				let edge = self.edges.get(*e).unwrap();
				edge.nodes().into_iter()
			})
			.filter(|i| qubit != *i)
			.collect()
	}

	pub fn supports<U: TargetQubits>(&self, operation: &U) -> bool {
		let targets: Vec<usize> = operation.target_qubits().collect();
		if targets.len() <= 1 {
			return true;
		}

		let Some(node) = self.get_node(*targets.first().unwrap()) else {
			return false;
		};

		'outer: for edge_index in node.edges() {
			let Some(edge) = self.get_edge(edge_index) else {
				continue;
			};
			let edge_nodes = edge.nodes();

			for target in targets.iter() {
				if !edge_nodes.contains(target) {
					continue 'outer;
				}
			}

			return true;
		}

		false
	}

	pub fn is_fully_connected(&self) -> bool {
		let mut visited: HashSet<usize> = HashSet::new();
		let mut used_edges: HashSet<usize> = HashSet::new();
		let mut to_visit: VecDeque<usize> = VecDeque::new();

		match self.nodes.first() {
			Some(_) => {
				to_visit.push_front(0);
				visited.insert(0);
			}
			None => {
				return true;
			}
		};

		while let Some(node) = to_visit.pop_back() {
			for edge in self.nodes[node].edges.iter() {
				if used_edges.contains(edge) {
					continue;
				}

				for neighbor in self.edges[*edge].nodes().iter() {
					if *neighbor == node {
						continue;
					}

					if !visited.contains(neighbor) {
						visited.insert(*neighbor);
						to_visit.push_front(*neighbor);
					}
				}

				used_edges.insert(*edge);
			}
		}

		visited.len() == self.nodes.len()
	}

	pub fn no_duplicates(&self) -> bool {
		let mut edges: HashSet<Vec<usize>> = HashSet::new();

		for edge in self.edges.iter() {
			let mut nodes = edge.nodes();
			nodes.sort();
			if !edges.insert(nodes) {
				return false;
			}
		}

		true
	}
}

impl<E: Edge> Graph<ConnectivityNode, E> for Connectivity<E> {
	fn node_storage_size(&self) -> usize {
		self.nodes.len()
	}

	fn edge_storage_size(&self) -> usize {
		self.edges.len()
	}

	fn get_node(&self, index: usize) -> Option<&ConnectivityNode> {
		self.nodes.get(index)
	}

	fn get_edge(&self, index: usize) -> Option<&E> {
		self.edges.get(index)
	}

	fn enumerate_edges<'a>(&'a self) -> impl Iterator<Item = (usize, &'a E)>
	where
		E: 'a,
	{
		self.edges.iter().enumerate()
	}

	fn enumerate_nodes<'a>(&'a self) -> impl Iterator<Item = (usize, &'a ConnectivityNode)>
	where
		ConnectivityNode: 'a,
	{
		self.nodes.iter().enumerate()
	}

	fn iter_edges<'a>(&'a self) -> impl Iterator<Item = &'a E>
	where
		E: 'a,
	{
		self.edges.iter()
	}

	fn iter_nodes<'a>(&'a self) -> impl Iterator<Item = &'a ConnectivityNode>
	where
		ConnectivityNode: 'a,
	{
		self.nodes.iter()
	}
}
