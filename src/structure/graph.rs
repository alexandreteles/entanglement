#[path = "graph/csr.rs"]
mod csr;

use super::model::*;
use csr::{CsrGraph, components, compute_impacts};
use rayon::prelude::*;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Analyze the two projections with separate module and type universes.
pub fn analyze(snapshot: &StructureSnapshot) -> Vec<GraphAnalysis> {
    let pairs = [
        (UnitKind::Module, Projection::Contract),
        (UnitKind::Module, Projection::Full),
        (UnitKind::Type, Projection::Contract),
        (UnitKind::Type, Projection::Full),
    ];
    pairs
        .into_par_iter()
        .map(|(kind, projection)| analyze_projection(snapshot, kind, projection))
        .collect()
}

/// Calculate exact internal reachability, including each unit itself.
///
/// External and unresolved targets remain in boundary evidence. Self-edges do
/// not establish architectural cycles. Containment is not a dependency.
pub fn analyze_projection(
    snapshot: &StructureSnapshot,
    granularity: UnitKind,
    projection: Projection,
) -> GraphAnalysis {
    let units: Vec<String> = snapshot
        .units
        .iter()
        .filter(|unit| unit.kind == granularity)
        .map(|unit| unit.id.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let indices: HashMap<&str, usize> = units
        .iter()
        .enumerate()
        .map(|(index, unit)| (unit.as_str(), index))
        .collect();
    let (edges, boundary) = project_edges(snapshot, &indices, projection);
    let csr = CsrGraph::from_edges(units.len(), &edges, &indices);
    let components = components(units.len(), &csr);
    let impacts = compute_impacts(units.len(), &csr);
    let numerator = units.len() as u64
        + impacts
            .iter()
            .map(|impact| impact.dependencies.len() as u64)
            .sum::<u64>();
    let denominator = (units.len() as u64).pow(2);
    let mut analysis = GraphAnalysis {
        granularity,
        projection,
        units,
        edges,
        boundary,
        cycles: Vec::new(),
        pc: PropagationCost {
            value: (denominator > 0).then(|| numerator as f64 / denominator as f64),
            numerator,
            denominator,
        },
        impacts,
    };
    analysis.cycles = build_cycles(&analysis, &csr, components);
    analysis
}

fn build_cycles(
    analysis: &GraphAnalysis,
    csr: &CsrGraph,
    components: Vec<Vec<usize>>,
) -> Vec<Cycle> {
    if !components.iter().any(|members| members.len() > 1) {
        return Vec::new();
    }
    let mut edges_by_pair = HashMap::<(&str, &str), Vec<&Relationship>>::new();
    for edge in &analysis.edges {
        edges_by_pair
            .entry((edge.source.as_str(), edge.target.as_str()))
            .or_default()
            .push(edge);
    }
    components
        .into_iter()
        .filter(|members| members.len() > 1)
        .map(|member_indices| {
            let source_index = member_indices[0];
            let target_index = *csr
                .neighbors(source_index)
                .iter()
                .find(|target| member_indices.binary_search(target).is_ok())
                .expect("SCC member has outgoing intra-component edge");
            let source = &analysis.units[source_index];
            let target = &analysis.units[target_index];
            let mut witness =
                witness_from_indices(analysis, target_index, source_index, Some(&edges_by_pair))
                    .unwrap();
            witness.units.insert(0, source.clone());
            if let Some(matched) = edges_by_pair.get(&(source.as_str(), target.as_str())) {
                witness.evidence.extend(
                    matched
                        .iter()
                        .flat_map(|edge| edge.evidence.iter().cloned()),
                );
            }
            witness.evidence.sort();
            witness.evidence.dedup();
            let members = member_indices
                .into_iter()
                .map(|index| analysis.units[index].clone())
                .collect();
            Cycle { members, witness }
        })
        .collect()
}

fn project_edges(
    snapshot: &StructureSnapshot,
    indices: &HashMap<&str, usize>,
    projection: Projection,
) -> (Vec<Relationship>, Vec<Relationship>) {
    let mut grouped: BTreeMap<(&str, &str, RelationshipKind, ResolutionStatus), Relationship> =
        BTreeMap::new();
    for edge in snapshot.relationships.iter().filter(|edge| {
        indices.contains_key(edge.source.as_str())
            && (projection == Projection::Full || edge.contract)
    }) {
        if edge.source == edge.target {
            continue;
        }
        let key = (
            edge.source.as_str(),
            edge.target.as_str(),
            edge.kind,
            edge.resolution,
        );
        let entry = grouped.entry(key).or_insert_with(|| {
            let mut edge = edge.clone();
            edge.evidence.clear();
            edge
        });
        entry.contract |= edge.contract;
        entry.ordered |= edge.ordered;
        entry.evidence.extend(edge.evidence.clone());
    }
    let mut internal = Vec::new();
    let mut boundary = Vec::new();
    for mut edge in grouped.into_values() {
        edge.evidence.sort();
        edge.evidence.dedup();
        if edge.resolution == ResolutionStatus::Resolved
            && indices.contains_key(edge.target.as_str())
        {
            internal.push(edge);
        } else {
            boundary.push(edge);
        }
    }
    (internal, boundary)
}

fn edge_evidence(source: &str, target: &str, edges: &[Relationship]) -> Vec<Evidence> {
    edges
        .iter()
        .filter(|edge| edge.source == source && edge.target == target)
        .flat_map(|edge| edge.evidence.clone())
        .collect()
}

fn witness_from_indices(
    graph: &GraphAnalysis,
    source: usize,
    target: usize,
    edges_by_pair: Option<&HashMap<(&str, &str), Vec<&Relationship>>>,
) -> Option<Witness> {
    let impact = graph
        .impacts
        .get(source)
        .filter(|impact| impact.unit == source)
        .or_else(|| graph.impacts.iter().find(|impact| impact.unit == source))?;
    let mut indices = vec![target];
    while *indices.last()? != source {
        let index = impact
            .predecessors
            .binary_search_by_key(indices.last()?, |pair| pair[0])
            .ok()?;
        indices.push(impact.predecessors[index][1]);
    }
    indices.reverse();
    let units: Vec<_> = indices
        .into_iter()
        .map(|index| graph.units[index].clone())
        .collect();
    let mut evidence: Vec<_> = match edges_by_pair {
        Some(map) => units
            .windows(2)
            .flat_map(|pair| {
                map.get(&(pair[0].as_str(), pair[1].as_str()))
                    .into_iter()
                    .flatten()
                    .flat_map(|edge| edge.evidence.iter().cloned())
            })
            .collect(),
        None => units
            .windows(2)
            .flat_map(|pair| edge_evidence(&pair[0], &pair[1], &graph.edges))
            .collect(),
    };
    evidence.sort();
    evidence.dedup();
    Some(Witness { units, evidence })
}

/// Rebuild a shortest dependency path from its compact predecessor tree.
/// Return no path when either endpoint is absent or unreachable.
pub fn witness(graph: &GraphAnalysis, source: &str, target: &str) -> Option<Witness> {
    let source = graph
        .units
        .binary_search_by(|unit| unit.as_str().cmp(source))
        .ok()?;
    let target = graph
        .units
        .binary_search_by(|unit| unit.as_str().cmp(target))
        .ok()?;
    witness_from_indices(graph, source, target, None)
}
