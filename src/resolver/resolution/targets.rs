use crate::model::{DefinitionKind, Resolution, SymbolId};

use super::super::{Index, ModuleKey, Target};

impl Index {
    pub(in crate::resolver) fn to_resolution(&self, targets: Vec<Target>) -> Resolution {
        crate::resolver::outcomes::agree_resolutions(targets.into_iter().map(|target| {
            match target {
                Target::Symbol(symbol) => Resolution::Exact(symbol),
                Target::Module(module) => self
                    .module_symbol(&module)
                    .map_or(Resolution::Unresolved, Resolution::Exact),
                Target::External => Resolution::External,
                Target::Ambiguous(symbols) => Resolution::Ambiguous(symbols),
                Target::Unresolved => Resolution::Unresolved,
            }
        }))
    }

    fn module_symbol(&self, module: &ModuleKey) -> Option<SymbolId> {
        let name = module.path.last()?;
        let parent = ModuleKey {
            crate_root: module.crate_root.clone(),
            path: module.path[..module.path.len() - 1].to_vec(),
        };
        let symbols = self
            .symbols
            .get(&parent)?
            .get(name)?
            .iter()
            .filter(|symbol| symbol.id.kind == DefinitionKind::Module)
            .map(|symbol| symbol.id.clone())
            .collect::<Vec<_>>();
        match unique_symbols(symbols).as_slice() {
            [symbol] => Some(symbol.clone()),
            _ => None,
        }
    }
}

pub(super) fn unique_targets(mut targets: Vec<Target>) -> Vec<Target> {
    targets.sort();
    targets.dedup();
    targets
}

pub(super) fn unique_symbols(mut symbols: Vec<SymbolId>) -> Vec<SymbolId> {
    symbols.sort();
    symbols.dedup();
    symbols
}
