//! Declaration-ordered source class binders, shared across source units.

use std::collections::{HashMap, HashSet};
use std::fmt;

use crate::{ClassTypeParameter, SemanticStore, SymbolId, SymbolKind, SymbolOrigin};

/// A producer attempted to register inconsistent source class parameters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceClassParametersError {
    /// The class or a parameter is absent, has the wrong kind, owner or source,
    /// a parameter is repeated, or its declared variance is unavailable.
    InvalidDeclaration,
    /// This class already has a different ordered parameter list.
    ConflictingDeclaration,
}

impl fmt::Display for SourceClassParametersError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

impl std::error::Error for SourceClassParametersError {}

#[derive(Debug, Default)]
pub(super) struct SourceClassParameters {
    records: Vec<(SymbolId, Box<[ClassTypeParameter]>)>,
    classes: HashMap<SymbolId, usize>,
}

impl SourceClassParameters {
    pub(super) fn len(&self) -> usize {
        self.records.len()
    }

    pub(super) fn truncate(&mut self, mark: usize) {
        for (class, _) in self.records.drain(mark..) {
            self.classes.remove(&class);
        }
    }
}

impl SemanticStore {
    /// Borrows the canonical parameters of a named source class or trait, in
    /// source declaration order. `Some(&[])` proves a parameterless declaration;
    /// `None` means no source producer has registered its metadata.
    /// The returned symbols and variance need no source AST, but their IDs
    /// still belong exclusively to this semantic session. Bounds and signatures
    /// must be completed separately before semantic use.
    pub fn source_class_type_parameters(&self, class: SymbolId) -> Option<&[ClassTypeParameter]> {
        let index = *self.source_class_parameters.classes.get(&class)?;
        Some(&self.source_class_parameters.records[index].1)
    }

    /// Publishes a complete ordered list proven by a canonical source declaration.
    /// All IDs must belong to this session. The caller authenticates the original
    /// AST and exact order; scope iteration and spelling cannot establish order.
    /// This checks kinds, source origins, owners, uniqueness and known variance,
    /// without completing bounds. Repeating an identical registration is harmless;
    /// errors leave the store unchanged. Store rollback removes registrations
    /// made after its checkpoint, including records for pre-existing symbols.
    pub fn record_source_class_type_parameters(
        &mut self,
        class: SymbolId,
        parameters: Box<[ClassTypeParameter]>,
    ) -> Result<(), SourceClassParametersError> {
        use SourceClassParametersError::{ConflictingDeclaration, InvalidDeclaration};
        if !self.symbols.contains(class) {
            return Err(InvalidDeclaration);
        }
        let declaration = self.symbols.get(class);
        if !matches!(declaration.kind, SymbolKind::Class | SymbolKind::Trait)
            || !matches!(declaration.origin, SymbolOrigin::Source(_))
        {
            return Err(InvalidDeclaration);
        }
        let mut seen = HashSet::with_capacity(parameters.len());
        for parameter in &parameters {
            if parameter.variance.is_none()
                || !seen.insert(parameter.symbol)
                || !self.symbols.contains(parameter.symbol)
            {
                return Err(InvalidDeclaration);
            }
            let symbol = self.symbols.get(parameter.symbol);
            if symbol.kind != SymbolKind::TypeParameter
                || symbol.owner != Some(class)
                || symbol.origin != declaration.origin
            {
                return Err(InvalidDeclaration);
            }
        }
        if let Some(existing) = self.source_class_type_parameters(class) {
            return if existing == &*parameters {
                Ok(())
            } else {
                Err(ConflictingDeclaration)
            };
        }
        let records = &mut self.source_class_parameters;
        records.classes.insert(class, records.records.len());
        records.records.push((class, parameters));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Name, Namespace, SourceId, Symbol, SymbolFlags, SymbolInfo, SymbolLinks, Variance,
        Visibility,
    };

    fn symbol(store: &mut SemanticStore, kind: SymbolKind, owner: Option<SymbolId>) -> SymbolId {
        let name = Name::new(store.names.intern("same"), Namespace::Type);
        store.symbols.alloc(Symbol {
            name,
            kind,
            owner,
            flags: SymbolFlags::EMPTY,
            visibility: Visibility::Public,
            info: SymbolInfo::Missing,
            origin: SymbolOrigin::Source(SourceId::from_index(7)),
            annotations: vec![],
            position: None,
            links: SymbolLinks::default(),
        })
    }

    #[test]
    fn ordered_source_metadata_is_atomic_idempotent_and_rolled_back() {
        let mut store = SemanticStore::new();
        let class = symbol(&mut store, SymbolKind::Class, None);
        let first = symbol(&mut store, SymbolKind::TypeParameter, Some(class));
        let second = symbol(&mut store, SymbolKind::TypeParameter, Some(class));
        let other = symbol(&mut store, SymbolKind::Trait, None);
        let foreign = symbol(&mut store, SymbolKind::TypeParameter, Some(other));
        let parameter = |symbol| ClassTypeParameter {
            symbol,
            variance: Some(Variance::Covariant),
        };
        let before = store.checkpoint();
        for invalid in [
            vec![parameter(first), parameter(first)],
            vec![parameter(foreign)],
            vec![parameter(class)],
            vec![ClassTypeParameter {
                symbol: first,
                variance: None,
            }],
        ] {
            assert_eq!(
                store.record_source_class_type_parameters(class, invalid.into()),
                Err(SourceClassParametersError::InvalidDeclaration)
            );
            assert_eq!(store.checkpoint(), before);
        }
        let parameters = vec![parameter(second), parameter(first)].into_boxed_slice();
        store
            .record_source_class_type_parameters(class, parameters.clone())
            .unwrap();
        let recorded = store.checkpoint();
        store
            .record_source_class_type_parameters(class, parameters.clone())
            .unwrap();
        assert_eq!(store.checkpoint(), recorded);
        assert_eq!(
            store.source_class_type_parameters(class),
            Some(&*parameters)
        );
        assert_eq!(
            store.record_source_class_type_parameters(
                class,
                vec![parameter(first), parameter(second)].into()
            ),
            Err(SourceClassParametersError::ConflictingDeclaration)
        );
        assert_eq!(
            store.source_class_type_parameters(class),
            Some(&*parameters)
        );
        store
            .record_source_class_type_parameters(other, Box::default())
            .unwrap();
        assert_eq!(store.source_class_type_parameters(other), Some(&[][..]));
        store.rollback_to(before);
        assert_eq!(store.source_class_type_parameters(class), None);
        assert_eq!(store.source_class_type_parameters(other), None);
        assert!(store.symbols.contains(second));
    }
}
