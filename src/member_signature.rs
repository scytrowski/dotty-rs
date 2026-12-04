//! One signature completion attempt for an indexed field or method.

use std::fmt;

use crate::core::{
    AstArena, Definitions, Packages, SemanticStore, SourceDefinition, SourceId,
    SourceSemanticIndex, SymbolId, SymbolKind, TreeKind, Untyped,
};
use crate::source_declarations::canonical_symbol;
use crate::typer::{SignatureCompletion, SourceTyper, TyperError};
use crate::{SourceDeclaration, SourceDeclarationIndex, TypingDiagnostic};

/// Failure to locate or type the requested member.
#[derive(Debug)]
pub enum MemberSignatureError {
    /// The symbol is outside the member batch or disagrees with the supplied naming inputs.
    InvalidMember(SymbolId),
    /// An intact declaration requires inference from an unavailable source body.
    /// Original syntax findings remain in the prepared file's recovery records.
    BodyUnavailable {
        /// Method whose inferred result cannot be completed in this revision.
        member: SymbolId,
        /// Canonical declaration in the original naming session.
        declaration: SourceDeclaration,
    },
    /// The typer rejected the member in its declaring class and source.
    Typing {
        /// Declaration or member rejected by the current completion or typing operation.
        member: SymbolId,
        /// Canonical source declaration associated with the failed member completion.
        declaration: SourceDeclaration,
        /// Underlying typed failure reported by the delegated compiler phase.
        error: TyperError,
    },
}

impl MemberSignatureError {
    /// Captures a direct failure using the original named sources. This is the
    /// same diagnostic produced by moving a failure out of the phase report.
    pub fn into_semantic_diagnostic(
        self,
        sources: &crate::NamedClassSources<'_>,
    ) -> crate::SemanticDiagnostic {
        crate::MemberSignatureFailure::capture(self, sources).into_semantic_diagnostic(sources)
    }

    /// Captures the original typer error, its declaring class and member, and a
    /// validated source span. For an invalid declaration, returns the original
    /// phase failure without consulting the AST. Use files from the naming session.
    pub fn into_reported_error<'a>(
        self,
        ast_for: impl FnMut(SourceId) -> Option<&'a AstArena<Untyped>>,
    ) -> Result<crate::ReportedTyperError, Self> {
        let Self::Typing {
            member,
            declaration,
            error,
        } = self
        else {
            return Err(self);
        };
        Ok(crate::ReportedTyperError::from_class(
            error,
            declaration.class,
            Some(member),
            ast_for,
        ))
    }

    /// Retains an owned call failure with its canonical declaring member. Supply the
    /// original untyped arena for the requested source, or `None` if unavailable.
    /// Returns the original phase error intact for every other failure.
    pub fn into_call_diagnostic<'a>(
        self,
        ast_for: impl FnOnce(SourceId) -> Option<&'a AstArena<Untyped>>,
    ) -> Result<crate::CallDiagnostic, Self> {
        let Self::Typing {
            member,
            declaration,
            error,
        } = self
        else {
            return Err(self);
        };
        crate::CallDiagnostic::from_typer(error, Some(member), ast_for).map_err(|error| {
            Self::Typing {
                member,
                declaration,
                error,
            }
        })
    }

    /// Reports this failure after a signature attempt, using the original untyped arena
    /// for the requested source. Missing locations follow [`crate::typer_error_span_with`].
    /// An invalid member has no source site.
    pub fn diagnostic<'a>(
        &self,
        ast_for: impl FnOnce(SourceId) -> Option<&'a AstArena<Untyped>>,
    ) -> TypingDiagnostic {
        match self {
            Self::InvalidMember(_) | Self::BodyUnavailable { .. } => {
                TypingDiagnostic::error(self.to_string(), None)
            }
            Self::Typing { error, .. } => TypingDiagnostic::from_typer(error, ast_for),
        }
    }
}

impl fmt::Display for MemberSignatureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BodyUnavailable { member, .. } => {
                write!(f, "source body unavailable for {member:?}")
            }
            Self::InvalidMember(id) => write!(f, "invalid source member {id:?}"),
            Self::Typing {
                member,
                declaration,
                error,
            } => {
                write!(
                    f,
                    "completing member {member:?} of {:?}: {error}",
                    declaration.class
                )
            }
        }
    }
}

impl std::error::Error for MemberSignatureError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Typing { error, .. } => Some(error),
            Self::InvalidMember(_) | Self::BodyUnavailable { .. } => None,
        }
    }
}

/// Attempts one indexed field or method after header completion. Use the AST and
/// naming index from its declaring unit, including when its signature is cached.
/// All inputs belong to the same session. On `BlockedOn`, the caller can complete
/// the dependency in its own unit and retry. An unsuccessful attempt rolls back.
pub fn try_complete_member_signature(
    member: SymbolId,
    declarations: &SourceDeclarationIndex,
    ast: &AstArena<Untyped>,
    index: &SourceSemanticIndex,
    store: &mut SemanticStore,
    definitions: Definitions,
    packages: &Packages,
) -> Result<SignatureCompletion, MemberSignatureError> {
    try_complete_selected_member(
        member,
        |symbol| declarations.member(symbol),
        ast,
        index,
        store,
        definitions,
        packages,
        crate::core::NoResolver,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn try_complete_selected_member(
    member: SymbolId,
    declaration_for: impl Fn(SymbolId) -> Option<SourceDeclaration>,
    ast: &AstArena<Untyped>,
    index: &SourceSemanticIndex,
    store: &mut SemanticStore,
    definitions: Definitions,
    packages: &Packages,
    resolver: impl crate::core::SymbolResolver,
) -> Result<SignatureCompletion, MemberSignatureError> {
    try_complete_selected_member_with_control(
        member,
        declaration_for,
        ast,
        index,
        store,
        definitions,
        packages,
        resolver,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn try_complete_selected_member_with_control(
    member: SymbolId,
    declaration_for: impl Fn(SymbolId) -> Option<SourceDeclaration>,
    ast: &AstArena<Untyped>,
    index: &SourceSemanticIndex,
    store: &mut SemanticStore,
    definitions: Definitions,
    packages: &Packages,
    resolver: impl crate::core::SymbolResolver,
    control: crate::analysis_control::Control,
) -> Result<SignatureCompletion, MemberSignatureError> {
    let invalid = || MemberSignatureError::InvalidMember(member);
    let declaration = declaration_for(member).ok_or_else(invalid)?;
    let Some(SourceDefinition::Canonical { source, tree }) = index.definition_of(member) else {
        return Err(invalid());
    };
    if source != declaration.source
        || canonical_symbol(store, index, source, tree, declaration.class) != Some(member)
    {
        return Err(invalid());
    }
    let node = ast.try_get(tree).ok_or_else(invalid)?;
    let name = match (&node.kind, declaration.kind) {
        (TreeKind::ValDef(field), SymbolKind::Field) => field.name,
        (TreeKind::DefDef(method), SymbolKind::Method) => method.name,
        _ => return Err(invalid()),
    };
    let symbol = store.symbols.get(member);
    if symbol.kind != declaration.kind
        || symbol.name != *name.as_name()
        || symbol.position != node.position
        || node.position.is_some_and(|pos| pos.source() != source)
    {
        return Err(invalid());
    }

    if index.body_is_unavailable(member)
        && matches!(&node.kind, TreeKind::DefDef(def) if matches!(ast.try_get(def.tpt).map(|n| &n.kind), Some(TreeKind::TypeTree(_))))
    {
        return Err(MemberSignatureError::BodyUnavailable {
            member,
            declaration,
        });
    }

    let mut typer = SourceTyper::new(ast, source, index, store, definitions, packages)
        .with_resolver(Box::new(resolver));
    let result = match control {
        Some(control) => typer
            .controlled(control)
            .try_complete_signature(member, |dep| declaration_for(dep).is_some())
            .map_err(crate::analysis_control::typer_error),
        None => typer.try_complete_signature(member, |dep| declaration_for(dep).is_some()),
    };
    result.map_err(|error| MemberSignatureError::Typing {
        member,
        declaration,
        error,
    })
}
