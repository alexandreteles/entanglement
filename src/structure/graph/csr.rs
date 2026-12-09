use super::super::model::*;
use rayon::prelude::*;
use std::collections::{HashMap, VecDeque};

pub(super) struct CsrGraph {
    offsets: Vec<usize>,
    neighbors: Vec<usize>,
}

impl CsrGraph {
    pub(super) fn from_edges(
        unit_count: usize,
        edges: &[Relationship],
        indices: &HashMap<&str, usize>,
    ) -> Self {
        let mut adjacency = vec![Vec::<usize>::new(); unit_count];
        for edge in edges {
            if let (Some(&source), Some(&target)) = (
                indices.get(edge.source.as_str()),
                indices.get(edge.target.as_str()),
            ) {
                adjacency[source].push(target);
            }
        }
        let mut offsets = Vec::with_capacity(unit_count + 1);
        let mut neighbors = Vec::new();
        offsets.push(0);
        for targets in &mut adjacency {
            targets.sort_unstable();
            targets.dedup();
            neighbors.extend_from_slice(targets);
            offsets.push(neighbors.len());
        }
        Self { offsets, neighbors }
    }

    #[inline]
    pub(super) fn neighbors(&self, unit: usize) -> &[usize] {
        &self.neighbors[self.offsets[unit]..self.offsets[unit + 1]]
    }
}

pub(super) fn compute_impacts(unit_count: usize, csr: &CsrGraph) -> Vec<Impact> {
    let words = unit_count.div_ceil(64);
    let mut impacts: Vec<Impact> = (0..unit_count)
        .into_par_iter()
        .map_init(
            || {
                (
                    vec![0u64; words],
                    vec![usize::MAX; unit_count],
                    VecDeque::<usize>::new(),
                    Vec::<usize>::new(),
                )
            },
            |(visited, parent, queue, reached), source| {
                bfs_impact(source, csr, visited, parent, queue, reached)
            },
        )
        .collect();
    for source in 0..unit_count {
        let dependencies = std::mem::take(&mut impacts[source].dependencies);
        for &target in &dependencies {
            impacts[target].dependents.push(source);
        }
        impacts[source].dependencies = dependencies;
    }
    impacts
}

fn bfs_impact(
    source: usize,
    csr: &CsrGraph,
    visited: &mut [u64],
    parent: &mut [usize],
    queue: &mut VecDeque<usize>,
    reached: &mut Vec<usize>,
) -> Impact {
    visited[source >> 6] |= 1u64 << (source & 63);
    parent[source] = source;
    queue.push_back(source);
    reached.push(source);

    while let Some(current) = queue.pop_front() {
        for &target in csr.neighbors(current) {
            let word = target >> 6;
            let mask = 1u64 << (target & 63);
            if visited[word] & mask != 0 {
                continue;
            }
            visited[word] |= mask;
            parent[target] = current;
            queue.push_back(target);
            reached.push(target);
        }
    }

    reached.sort_unstable();
    let mut dependencies = Vec::with_capacity(reached.len().saturating_sub(1));
    let mut predecessors = Vec::with_capacity(reached.len());
    for &node in reached.iter() {
        if node != source {
            dependencies.push(node);
        }
        predecessors.push([node, parent[node]]);
        visited[node >> 6] &= !(1u64 << (node & 63));
    }
    reached.clear();
    Impact {
        unit: source,
        dependencies,
        dependents: Vec::new(),
        predecessors,
    }
}

/// Reuse the graph library's iterative SCC traversal over dense integer nodes.
pub(super) fn components(unit_count: usize, csr: &CsrGraph) -> Vec<Vec<usize>> {
    let mut graph =
        petgraph::graph::DiGraph::<(), ()>::with_capacity(unit_count, csr.neighbors.len());
    let nodes: Vec<_> = (0..unit_count).map(|_| graph.add_node(())).collect();
    for (source, &source_node) in nodes.iter().enumerate() {
        for &target in csr.neighbors(source) {
            graph.add_edge(source_node, nodes[target], ());
        }
    }
    let mut components: Vec<Vec<usize>> = petgraph::algo::kosaraju_scc(&graph)
        .into_iter()
        .map(|members| {
            let mut members: Vec<usize> = members.into_iter().map(|node| node.index()).collect();
            members.sort_unstable();
            members
        })
        .collect();
    components.sort();
    components
}
