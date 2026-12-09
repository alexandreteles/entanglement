use super::*;

impl Analysis<'_> {
    pub(super) fn declaration_evidence(&self, unit: &str) -> Vec<Evidence> {
        self.declaration_evidence_by_unit
            .get(unit)
            .cloned()
            .unwrap_or_default()
    }

    pub(super) fn evidence(&self, unit: &str) -> Vec<Evidence> {
        let mut evidence = self.declaration_evidence(unit);
        let mut visited = BTreeSet::from([unit.to_owned()]);
        let mut pending = vec![unit.to_owned()];
        while let Some(source) = pending.pop() {
            for edge in self
                .relationships_by_source
                .get(source.as_str())
                .into_iter()
                .flatten()
                .filter(|edge| {
                    edge.kind == RelationshipKind::Type
                        && edge.resolution == ResolutionStatus::Resolved
                })
            {
                if self
                    .declarations
                    .get(&edge.target)
                    .is_some_and(|target| target.record.alias.is_some())
                    && visited.insert(edge.target.clone())
                {
                    evidence.extend(self.declaration_evidence(&edge.target));
                    pending.push(edge.target.clone());
                }
            }
        }
        evidence.sort();
        evidence.dedup();
        evidence
    }
}
