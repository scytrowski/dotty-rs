//! Owned substitution results of checked source method applications.
use crate::core::{MethodInstantiation, SemanticStore, TypeArgumentOrigin, TypeId};
use crate::{ResolvedSourceCall, SourceSignatureClause, SourceType};

/// The selected source method's signature after its leading type arguments were
/// substituted by the typer, including explicit overloaded value calls. The
/// selected declaration and receiver-adapted binder come from authenticated
/// source-to-typed bindings; this view performs no overload selection.
/// Each written call retains its own view, even when
/// another call selects the same method with different types. Names and types
/// remain readable after the analysis arenas are released. IDs and source ranges
/// belong to the originating session and source revision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedCallInstantiation {
    /// Original overload, written name token and source declaration.
    pub call: ResolvedSourceCall,
    /// Exact receiver-adapted `Type::Poly` binder used by the typer. Its ordered
    /// parameters correspond to `type_arguments`. This may differ from the
    /// declaration binder; `member_type_at` preserves their relationship.
    pub binder: TypeId,
    /// Exact callable type used by the first value application after substitution.
    pub callable: TypeId,
    /// How the typer obtained the completed type arguments.
    pub origin: TypeArgumentOrigin,
    /// Completed type arguments in the original binder's order.
    pub type_arguments: Box<[SourceType]>,
    /// Value clauses after substitution, including their kinds and empty lists.
    pub clauses: Box<[SourceSignatureClause]>,
    /// Final declaration result after type substitution, before value-dependent adaptation.
    pub result: SourceType,
}

impl ResolvedCallInstantiation {
    pub(crate) fn capture(
        call: ResolvedSourceCall,
        evidence: &MethodInstantiation,
        store: &SemanticStore,
    ) -> Option<Self> {
        if evidence.arguments.len() > 256 {
            return None;
        }
        let type_arguments = evidence
            .arguments
            .iter()
            .map(|&ty| SourceType::capture(store, ty).ok())
            .collect::<Option<_>>()?;
        let (clauses, result) =
            crate::source_symbol_info::capture_clauses(store, call.method, evidence.callable)?;
        Some(Self {
            call,
            binder: evidence.binder,
            callable: evidence.callable,
            origin: evidence.origin,
            type_arguments,
            clauses,
            result,
        })
    }
}
