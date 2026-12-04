//! Complete one source class header in its declaring unit.

use crate::core::{
    AstArena, Definitions, Packages, SemanticStore, SourceDefinition, SourceSemanticIndex,
    SymbolId, SymbolKind, Typed, Untyped,
};
use crate::core::{ConflictingTypedTree, SourceId, SourceTypedIndex, TreeId};
use crate::source_declarations::named_class_template;
use crate::typer::{SignatureCompletion, SourceTyper, TyperError};

/// Failure while preparing the constructor or header of an indexed source class.
#[derive(Debug)]
pub enum ClassHeaderError {
    /// The requested symbol does not identify a class in the selected named sources.
    InvalidClass(SymbolId),
    /// The typer rejected a selected class. The report preserves the original
    /// failure and any location resolved against this analysis.
    Typing(Box<crate::ReportedTyperError>),
}

impl std::fmt::Display for ClassHeaderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidClass(id) => write!(f, "invalid source class {id:?}"),
            Self::Typing(report) => report.error().fmt(f),
        }
    }
}

impl std::error::Error for ClassHeaderError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::InvalidClass(_) => None,
            Self::Typing(report) => Some(report.error()),
        }
    }
}

/// A constructor or header rejection paired with the requested class's identity.
/// The owner can differ from the site of a recursively encountered typer error.
#[derive(Debug)]
pub struct ClassHeaderFailure {
    /// Operation which rejected the request, including constructor preparation.
    pub phase: crate::SemanticPhase,
    /// Symbol supplied by the caller in this naming session.
    pub class: SymbolId,
    /// Declaring file if the requested symbol is an indexed ordinary class.
    pub source: Option<SourceId>,
    /// Original structural or typing failure, retaining any captured source range.
    pub error: ClassHeaderError,
}

impl ClassHeaderFailure {
    /// Moves the original rejection into a semantic report. The requesting
    /// class and its declaring file are retained independently of the error site.
    pub fn into_semantic_diagnostic(self) -> crate::SemanticDiagnostic {
        crate::SemanticDiagnostic {
            phase: self.phase,
            owner_source: self.source,
            class: Some(self.class),
            issue: match self.error {
                ClassHeaderError::Typing(report) => crate::SemanticIssue::Typing(report),
                ClassHeaderError::InvalidClass(id) => crate::SemanticIssue::InvalidClass(id),
            },
        }
    }
}

impl std::fmt::Display for ClassHeaderFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.error.fmt(f)
    }
}

impl std::error::Error for ClassHeaderFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.error)
    }
}

/// Source-to-typed bindings from successful class-header completions in one session.
#[derive(Debug, Default)]
pub struct ClassHeaderBindings {
    pub(crate) index: SourceTypedIndex,
}

impl ClassHeaderBindings {
    /// Retains all bindings from a successful attempt, including recursively
    /// completed headers. Continue typing into the arena returned by that typer.
    /// On a conflicting mapping, all previously recorded bindings are preserved.
    pub fn record(&mut self, index: SourceTypedIndex) -> Result<(), ConflictingTypedTree> {
        self.index.merge(index)
    }

    /// Looks up the exact typed node recorded for a tree in its source file.
    pub fn get(&self, source: SourceId, tree: TreeId<Untyped>) -> Option<TreeId<Typed>> {
        self.index.get(source, tree)
    }
}

/// Attempts one ordinary named class header, recording all typed parent applications
/// produced by the attempt (including recursively completed classes in this source).
/// Supply one session's arena and bindings throughout header completion and body typing.
/// Complete constructor signatures in their declaring units first. On `BlockedOn`,
/// complete the dependency in its own source, then retry. Both a blocked attempt
/// and an error preserve previous bindings and the arena.
#[allow(clippy::too_many_arguments)]
pub fn try_complete_class_header(
    class: SymbolId,
    ast: &AstArena<Untyped>,
    index: &SourceSemanticIndex,
    store: &mut SemanticStore,
    definitions: Definitions,
    packages: &Packages,
    arena: &mut AstArena<Typed>,
    bindings: &mut ClassHeaderBindings,
    in_batch: impl FnOnce(SymbolId) -> bool,
) -> Result<SignatureCompletion, TyperError> {
    try_complete_class_header_with_control(
        class,
        ast,
        index,
        store,
        definitions,
        packages,
        arena,
        bindings,
        in_batch,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn try_complete_class_header_with_control(
    class: SymbolId,
    ast: &AstArena<Untyped>,
    index: &SourceSemanticIndex,
    store: &mut SemanticStore,
    definitions: Definitions,
    packages: &Packages,
    arena: &mut AstArena<Typed>,
    bindings: &mut ClassHeaderBindings,
    in_batch: impl FnOnce(SymbolId) -> bool,
    control: crate::analysis_control::Control,
) -> Result<SignatureCompletion, TyperError> {
    if !store.symbols.contains(class) {
        return Err(TyperError::UnknownSymbol { symbol: class });
    }
    let Some(SourceDefinition::Canonical { source, tree }) = index.definition_of(class) else {
        return Err(TyperError::SourceProvenanceMissing { symbol: class });
    };
    let kind = store.symbols.get(class).kind;
    if kind != SymbolKind::Class {
        return Err(TyperError::SymbolSourceKindMismatch {
            source,
            tree_index: tree.index(),
            symbol: class,
            kind,
        });
    }
    if named_class_template(class, tree, ast, source, index, store).is_none() {
        return Err(TyperError::MalformedSourceAst {
            source,
            tree_index: tree.index(),
            symbol: class,
            kind,
        });
    }
    let typer = SourceTyper::new_with_typed_ast(
        ast,
        source,
        index,
        store,
        definitions,
        packages,
        std::mem::take(arena),
    );
    let (extended, result) = match control {
        Some(control) => {
            let (arena, result) = typer.controlled(control).try_complete_signature_into(
                class,
                in_batch,
                &mut bindings.index,
            );
            (arena, result.map_err(crate::analysis_control::typer_error))
        }
        None => typer.try_complete_signature_into(class, in_batch, &mut bindings.index),
    };
    *arena = extended;
    result
}
