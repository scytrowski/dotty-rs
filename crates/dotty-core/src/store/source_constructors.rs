//! Canonical source primary constructors, independent of a provider's AST.
use std::collections::{HashMap, HashSet};
use std::fmt;

use crate::{SemanticStore, SymbolId, SymbolKind, SymbolOrigin};

/// A named class's primary constructor and its own ordered type parameters.
/// Class parameters and constructor parameters have different owners. The
/// ordinal correspondence is established by naming, never by name lookup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourcePrimaryConstructor {
    /// Canonical source constructor owned by the registered class.
    pub constructor: SymbolId,
    /// Constructor-owned parameters corresponding to `source_class_type_parameters`.
    pub type_parameters: Box<[SymbolId]>,
}

/// Invalid or conflicting canonical source constructor metadata.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceConstructorError {
    /// An ID, kind, owner, source, uniqueness constraint or parameter count is invalid.
    InvalidDeclaration,
    /// The class already has a different primary constructor registration.
    ConflictingDeclaration,
}

impl fmt::Display for SourceConstructorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}
impl std::error::Error for SourceConstructorError {}

#[derive(Debug, Default)]
pub(super) struct SourceConstructors {
    records: Vec<(SymbolId, SourcePrimaryConstructor)>,
    classes: HashMap<SymbolId, usize>,
}
impl SourceConstructors {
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
    /// Borrows the primary constructor proven by a source producer. All IDs
    /// belong to this session. Missing metadata is distinct from an empty
    /// parameter list. This does not complete signatures or establish visibility,
    /// instantiability, supported argument shapes or binary constructor semantics.
    pub fn source_primary_constructor(&self, class: SymbolId) -> Option<&SourcePrimaryConstructor> {
        let index = *self.source_constructors.classes.get(&class)?;
        Some(&self.source_constructors.records[index].1)
    }

    /// Registers the primary constructor from an authenticated source template.
    /// Register class type parameters first. The caller proves primary identity
    /// and exact parameter order from that same declaration; this validates
    /// kinds, owners, source origins, counts and uniqueness without reading ASTs
    /// or completing signatures. Repeating identical data is idempotent. Errors
    /// leave the store unchanged; rollback removes registrations made since its
    /// checkpoint, including registrations for pre-existing symbols.
    pub fn record_source_primary_constructor(
        &mut self,
        class: SymbolId,
        declaration: SourcePrimaryConstructor,
    ) -> Result<(), SourceConstructorError> {
        use SourceConstructorError::{ConflictingDeclaration, InvalidDeclaration};
        let parameters = self
            .source_class_type_parameters(class)
            .ok_or(InvalidDeclaration)?;
        if parameters.len() != declaration.type_parameters.len()
            || !self.symbols.contains(declaration.constructor)
        {
            return Err(InvalidDeclaration);
        }
        let owner = self.symbols.get(class);
        let ctor = self.symbols.get(declaration.constructor);
        if ctor.kind != SymbolKind::Constructor
            || ctor.owner != Some(class)
            || ctor.origin != owner.origin
            || !matches!(ctor.origin, SymbolOrigin::Source(_))
        {
            return Err(InvalidDeclaration);
        }
        let mut seen = HashSet::new();
        for &parameter in &declaration.type_parameters {
            if !self.symbols.contains(parameter) || !seen.insert(parameter) {
                return Err(InvalidDeclaration);
            }
            let symbol = self.symbols.get(parameter);
            if symbol.kind != SymbolKind::TypeParameter
                || symbol.owner != Some(declaration.constructor)
                || symbol.origin != owner.origin
            {
                return Err(InvalidDeclaration);
            }
        }
        if let Some(existing) = self.source_primary_constructor(class) {
            return if existing == &declaration {
                Ok(())
            } else {
                Err(ConflictingDeclaration)
            };
        }
        let records = &mut self.source_constructors;
        records.classes.insert(class, records.records.len());
        records.records.push((class, declaration));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ClassTypeParameter, Name, Namespace, SourceId, Symbol, SymbolFlags, SymbolInfo,
        SymbolLinks, Variance, Visibility,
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
    fn primary_constructor_metadata_validates_order_ownership_conflicts_and_rollback() {
        let mut store = SemanticStore::new();
        let class = symbol(&mut store, SymbolKind::Class, None);
        let a = symbol(&mut store, SymbolKind::TypeParameter, Some(class));
        let b = symbol(&mut store, SymbolKind::TypeParameter, Some(class));
        store
            .record_source_class_type_parameters(
                class,
                [a, b]
                    .map(|symbol| ClassTypeParameter {
                        symbol,
                        variance: Some(Variance::Invariant),
                    })
                    .into(),
            )
            .unwrap();
        let ctor = symbol(&mut store, SymbolKind::Constructor, Some(class));
        let x = symbol(&mut store, SymbolKind::TypeParameter, Some(ctor));
        let y = symbol(&mut store, SymbolKind::TypeParameter, Some(ctor));
        let before = store.checkpoint();
        for bad in [vec![x], vec![x, x], vec![a, b], vec![class, ctor]] {
            assert_eq!(
                store.record_source_primary_constructor(
                    class,
                    SourcePrimaryConstructor {
                        constructor: ctor,
                        type_parameters: bad.into()
                    }
                ),
                Err(SourceConstructorError::InvalidDeclaration)
            );
            assert_eq!(store.checkpoint(), before);
        }
        let declaration = SourcePrimaryConstructor {
            constructor: ctor,
            type_parameters: vec![y, x].into(),
        };
        store
            .record_source_primary_constructor(class, declaration.clone())
            .unwrap();
        store
            .record_source_primary_constructor(class, declaration.clone())
            .unwrap();
        assert_eq!(store.source_primary_constructor(class), Some(&declaration));
        assert_eq!(
            store.record_source_primary_constructor(
                class,
                SourcePrimaryConstructor {
                    constructor: ctor,
                    type_parameters: vec![x, y].into()
                }
            ),
            Err(SourceConstructorError::ConflictingDeclaration)
        );
        assert_eq!(store.source_primary_constructor(class), Some(&declaration));
        store.rollback_to(before);
        assert!(store.source_primary_constructor(class).is_none());
        assert!(store.symbols.contains(ctor));
    }
}
