//! Owned projections of semantic types for clients retaining analysis results.
use crate::SourceNamedType;
use crate::core::{SemanticStore, TypeId};

/// An owned view of a type from one semantic session.
/// IDs retain their original meaning only with that session's stores. The
/// structure and copied names remain readable after those stores are released.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceType {
    /// Exact type in the original semantic arena.
    pub ty: TypeId,
    /// Supported structure projected from the semantic type.
    pub kind: SourceTypeKind,
}

/// Structural information retained for a source type.
/// This presentation view performs no type inference, normalization or equality.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceTypeKind {
    /// A class or trait reference with no prefix or a package prefix.
    Named(SourceNamedType),
}

/// Reason a semantic type cannot be projected into an owned source view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceTypeError {
    /// The ID is unavailable or its arena reservation is still unfilled.
    Unavailable(TypeId),
    /// The semantic type or its prefix is outside the supported view.
    Unsupported(TypeId),
    /// Expanding this node would exceed 64 levels or 256 visited nodes.
    LimitExceeded(TypeId),
    /// A structural child refers to a node already being expanded.
    Cycle(TypeId),
}

impl std::fmt::Display for SourceTypeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for SourceTypeError {}

impl SourceType {
    /// Copies the supported type structure and names from the original session.
    /// Currently supports simple class and trait references. Traversal is bounded
    /// to 64 levels and 256 nodes, counting repeated visits to shared children.
    /// The store is borrowed read-only and an error returns no partial view.
    /// The caller must supply an ID from this store. Same-slot foreign IDs cannot
    /// be distinguished. The result remains readable after the store is dropped.
    pub fn capture(store: &SemanticStore, ty: TypeId) -> Result<Self, SourceTypeError> {
        Capture {
            store,
            remaining: 256,
            active: Vec::new(),
        }
        .capture(ty)
    }

    /// The named leaf when this view is a simple class or trait reference.
    pub fn as_named(&self) -> Option<&SourceNamedType> {
        match &self.kind {
            SourceTypeKind::Named(named) => Some(named),
        }
    }
}

struct Capture<'a> {
    store: &'a SemanticStore,
    remaining: usize,
    active: Vec<TypeId>,
}
impl Capture<'_> {
    fn capture(&mut self, ty: TypeId) -> Result<SourceType, SourceTypeError> {
        if self.remaining == 0 || self.active.len() == 64 {
            return Err(SourceTypeError::LimitExceeded(ty));
        }
        if self.active.contains(&ty) {
            return Err(SourceTypeError::Cycle(ty));
        }
        self.remaining -= 1;
        self.store
            .types
            .try_get(ty)
            .ok_or(SourceTypeError::Unavailable(ty))?;
        self.active.push(ty);
        let kind = self.kind(ty);
        self.active.pop();
        Ok(SourceType { ty, kind: kind? })
    }

    fn kind(&mut self, ty: TypeId) -> Result<SourceTypeKind, SourceTypeError> {
        SourceNamedType::capture(self.store, ty)
            .map(SourceTypeKind::Named)
            .ok_or(SourceTypeError::Unsupported(ty))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{Definitions, Type};

    #[test]
    fn named_types_keep_their_ids_and_names_after_the_session_is_released() {
        let (ty, symbol, view) = {
            let mut store = SemanticStore::new();
            let defs = Definitions::bootstrap(&mut store);
            let before = store.checkpoint();
            let view = SourceType::capture(&store, defs.int).unwrap();
            assert_eq!(store.checkpoint(), before);
            (defs.int, view.as_named().unwrap().symbol, view)
        };
        assert_eq!(view.ty, ty);
        let named = view.as_named().unwrap();
        assert_eq!((named.ty, named.symbol, &*named.name), (ty, symbol, "Int"));
    }

    #[test]
    fn unavailable_and_unsupported_types_have_distinct_typed_errors() {
        let mut store = SemanticStore::new();
        let unfilled = store.types.reserve();
        assert_eq!(
            SourceType::capture(&store, unfilled.id()),
            Err(SourceTypeError::Unavailable(unfilled.id()))
        );
        let unsupported = store.types.alloc(Type::NoPrefix);
        assert_eq!(
            SourceType::capture(&store, unsupported),
            Err(SourceTypeError::Unsupported(unsupported))
        );
    }
}
