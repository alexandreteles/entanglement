use super::*;

impl Index<'_> {
    pub(super) fn finish_resolution(
        &self,
        file: usize,
        reference: &Reference,
        candidates: Vec<usize>,
    ) -> ReferenceAnalysis {
        let candidates = unique_candidates(candidates);
        let name = reference
            .path
            .last()
            .map(String::as_str)
            .unwrap_or_default();
        match candidates.as_slice() {
            [] if is_kotlin_builtin(name, reference) => {
                analysis(reference, Resolution::External, None)
            }
            [] => analysis(reference, Resolution::Unresolved, None),
            [candidate] => {
                let candidate = &self.candidates[*candidate];
                let accessor_access = matches!(
                    reference.kind,
                    ReferenceKind::Value | ReferenceKind::Qualified
                ) && matches!(
                    reference.access,
                    Some(
                        ReferenceAccess::Read | ReferenceAccess::Write | ReferenceAccess::ReadWrite
                    )
                ) && candidate
                    .declaration
                    .is_some_and(|declaration| declaration.kind == DeclarationKind::Property);
                let dispatch =
                    if matches!(reference.kind, ReferenceKind::Call | ReferenceKind::Method)
                        || accessor_access
                    {
                        Some(call_dispatch(candidate, reference))
                    } else {
                        None
                    };
                let mut result = analysis(
                    reference,
                    Resolution::Exact((*candidate.symbol).clone()),
                    dispatch,
                );
                let ranges = self.execution_ranges_for_reference(file, reference, candidate);
                if dispatch == Some(CallDispatch::Direct) {
                    crate::resolver::outcomes::push_execution_targets(
                        &mut result,
                        reference,
                        candidate.file,
                        candidate.context_id,
                        ranges,
                    );
                }
                result
            }
            _ => analysis(
                reference,
                crate::resolver::outcomes::symbols_to_resolution(
                    candidates
                        .into_iter()
                        .map(|candidate| (*self.candidates[candidate].symbol).clone()),
                ),
                None,
            ),
        }
    }

    pub(super) fn execution_ranges_for_reference(
        &self,
        file: usize,
        reference: &Reference,
        candidate: &Candidate,
    ) -> Vec<SourceRange> {
        let Some(declaration) = candidate.declaration else {
            return Vec::new();
        };
        let Some(execution) = declaration.execution.as_ref() else {
            return Vec::new();
        };
        match (reference.kind, declaration.kind) {
            (ReferenceKind::Call, DeclarationKind::Property) => execution
                .callable_value
                .or(execution.getter)
                .into_iter()
                .collect(),
            (ReferenceKind::Call, _) if is_type_declaration(candidate) => {
                self.constructor_execution_ranges(file, reference, candidate, execution)
            }
            (ReferenceKind::Value | ReferenceKind::Qualified, DeclarationKind::Property) => {
                crate::resolver::outcomes::accessor_execution_ranges(reference.access, execution)
            }
            _ => Vec::new(),
        }
    }
}
