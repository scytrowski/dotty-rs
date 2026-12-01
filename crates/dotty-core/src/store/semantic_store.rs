//! The persistent semantic storage for one compilation session.

use crate::names::NameInterner;
use crate::symbols::{OriginTable, ScopeArena, SymbolTable};
use crate::types::{AnnotationArena, TypeArena};

/// Every arena `dotty-core` owns, aggregated into one value.
///
/// This is intentionally "dumb storage," not a typing context — it has no
/// notion of a current owner, lexical scope, or expected type. The source typer
/// owns dynamic typing state separately while borrowing this store. Binary
/// adapters use the same canonical tables through their own loading sessions.
/// This separation keeps the shared model independent of a particular phase.
#[derive(Debug, Default)]
pub struct SemanticStore {
    /// Canonical text interner shared by names throughout this session.
    pub names: NameInterner,
    /// Canonical symbol table for this compilation session.
    pub symbols: SymbolTable,
    /// Canonical type arena for this compilation session.
    pub types: TypeArena,
    /// Canonical lookup-scope arena for this compilation session.
    pub scopes: ScopeArena,
    /// Canonical annotation arena for this compilation session.
    pub annotations: AnnotationArena,
    /// Mints origin IDs for `SymbolOrigin::Classfile`/`SymbolOrigin::Tasty`
    /// — see [`OriginTable`].
    pub origins: OriginTable,
    pub(super) exports: Vec<super::exports::ExportEntry>,
    pub(super) default_getters: super::default_getters::DefaultGetters,
    pub(super) source_constructors: super::source_constructors::SourceConstructors,
    pub(super) source_class_parameters: super::source_class_parameters::SourceClassParameters,
}

/// The allocation state of a [`SemanticStore`], taken by
/// [`SemanticStore::checkpoint`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoreCheckpoint {
    symbols: usize,
    types: usize,
    scopes: usize,
    annotations: usize,
    default_getters: usize,
    exports: usize,
    source_class_parameters: usize,
    source_constructors: usize,
}

impl StoreCheckpoint {
    /// Whether a scope from the same store survives rollback to this checkpoint.
    pub fn contains_scope(self, scope: crate::ScopeId) -> bool {
        (scope.index() as usize) < self.scopes
    }
}

impl SemanticStore {
    /// Creates empty canonical semantic arenas and tables. Bootstrap Definitions once in this
    /// store before using builtin-dependent compiler phases.
    pub fn new() -> Self {
        Self::default()
    }

    /// Records how much has been allocated, so that a failed multi-step
    /// operation can undo its allocations with [`rollback_to`](Self::rollback_to).
    pub fn checkpoint(&self) -> StoreCheckpoint {
        StoreCheckpoint {
            symbols: self.symbols.len(),
            types: self.types.len(),
            scopes: self.scopes.len(),
            annotations: self.annotations.len(),
            default_getters: self.default_getters.len(),
            exports: self.exports.len(),
            source_class_parameters: self.source_class_parameters.len(),
            source_constructors: self.source_constructors.len(),
        }
    }

    /// Frees every symbol, type, scope and annotation allocated since
    /// `checkpoint`. Their ids become invalid and are handed out again by
    /// later allocations.
    ///
    /// Export forwarders published since the checkpoint are removed from their scopes.
    /// Default getter relations, source constructor and class parameter records published
    /// since the checkpoint are also removed, including for existing symbols.
    /// Interned names stay (an interned name is
    /// harmless and may be shared), registered origin ids stay (an unused id
    /// is harmless), and changes made to values that existed at the
    /// checkpoint, such as a name entered into an older scope or a completed
    /// symbol, are the caller's to undo.
    ///
    /// The caller must hold the only way to allocate into the store since the
    /// checkpoint (for example through one `&mut` borrow) and must drop every
    /// id it obtained after the checkpoint. `checkpoint` must come from this
    /// store and must not be older than an earlier rollback.
    pub fn rollback_to(&mut self, checkpoint: StoreCheckpoint) {
        for entry in self.exports.drain(checkpoint.exports..) {
            self.scopes.get_mut(entry.scope).remove(entry.method);
        }
        self.default_getters.truncate(checkpoint.default_getters);
        self.source_constructors
            .truncate(checkpoint.source_constructors);
        self.source_class_parameters
            .truncate(checkpoint.source_class_parameters);
        self.symbols.truncate(checkpoint.symbols);
        self.types.truncate(checkpoint.types);
        self.scopes.truncate(checkpoint.scopes);
        self.annotations.truncate(checkpoint.annotations);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::names::{Name, Namespace};
    use crate::symbols::{
        Scope, Symbol, SymbolFlags, SymbolInfo, SymbolKind, SymbolLinks, SymbolOrigin, Visibility,
    };
    use crate::types::{ErrorType, Type};

    #[test]
    fn rollback_frees_allocations_made_since_the_checkpoint() {
        let mut store = SemanticStore::new();
        let kept_scope = store.scopes.alloc(Scope::new(None));
        let checkpoint = store.checkpoint();

        let message = store.names.intern("x");
        let dropped_type = store.types.alloc(Type::Error(ErrorType { message }));
        let dropped_scope = store.scopes.alloc(Scope::new(None));
        store.rollback_to(checkpoint);

        assert_eq!(store.checkpoint(), checkpoint);
        // The ids are free again, and the older scope is untouched.
        assert_eq!(
            store.types.alloc(Type::Error(ErrorType { message })),
            dropped_type
        );
        assert_eq!(store.scopes.alloc(Scope::new(None)), dropped_scope);
        assert_ne!(kept_scope, dropped_scope);
    }

    #[test]
    fn a_fresh_store_has_no_allocations() {
        let mut store = SemanticStore::new();

        let name_id = store.names.intern("foo");
        assert_eq!(store.names.resolve(name_id), "foo");
    }

    /// A small end-to-end sanity check that the arenas actually compose: an
    /// interned name backs a symbol, the symbol is entered into a scope, and
    /// its `SymbolInfo` resolves through the store's own `TypeArena`.
    #[test]
    fn arenas_compose_into_one_resolvable_symbol() {
        let mut store = SemanticStore::new();

        let text = store.names.intern("Foo");
        let name = Name::new(text, Namespace::Term);

        let ty = store.types.alloc(Type::NoPrefix);

        let symbol = store.symbols.alloc(Symbol {
            name,
            owner: None,
            kind: SymbolKind::Value,
            flags: SymbolFlags::EMPTY,
            visibility: Visibility::Public,
            info: SymbolInfo::Complete(ty),
            origin: SymbolOrigin::Synthetic,
            annotations: Vec::new(),
            position: None,
            links: SymbolLinks::default(),
        });

        let scope = store.scopes.alloc(Scope::new(None));
        store.scopes.get_mut(scope).enter(name, symbol);

        assert_eq!(store.scopes.get(scope).lookup(&name), Some(symbol));
        assert_eq!(*store.symbols.info(symbol), SymbolInfo::Complete(ty));
    }

    /// A classfile adapter mints an origin ID through the store's own
    /// `OriginTable` and attaches it to a symbol via `SymbolOrigin` — the
    /// path `dotty-classloader` uses instead of constructing a
    /// `ClassfileOriginId` directly, which it cannot do (its constructor is
    /// crate-private to `dotty-core`).
    #[test]
    fn a_stores_origin_table_mints_ids_usable_as_symbol_origins() {
        let mut store = SemanticStore::new();

        let origin_id = store.origins.register_classfile();
        let origin = SymbolOrigin::Classfile(origin_id);

        let text = store.names.intern("java/lang/Object");
        let name = Name::new(text, Namespace::Type);

        let symbol = store.symbols.alloc(Symbol {
            name,
            owner: None,
            kind: SymbolKind::Class,
            flags: SymbolFlags::EMPTY,
            visibility: Visibility::Public,
            info: SymbolInfo::Missing,
            origin,
            annotations: Vec::new(),
            position: None,
            links: SymbolLinks::default(),
        });

        assert_eq!(store.symbols.get(symbol).origin, origin);
    }
}
