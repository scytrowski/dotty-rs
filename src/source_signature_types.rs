//! Written class names in the completed signatures of ordinary source methods and primary constructors.

use crate::core::{
    MethodType, SemanticStore, SourceDefinition, SourceSpan, SymbolId, SymbolInfo, SymbolKind,
    TreeId, TreeKind, Type, TypeId, Untyped,
};
use crate::{NamedClassSource, SourceMemberTarget};

/// Position of a written class type in an ordinary method signature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MethodTypeRole {
    /// Type of this canonical method-owned value parameter.
    Parameter(SymbolId),
    /// Explicit return type of the method.
    Result,
}

/// A written class-name token in a completed signature, including applied arguments. The symbols and UTF-8
/// ranges belong to the naming and typing revision used to build the index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolvedMethodType {
    /// Canonical method whose completed signature supplies the semantic type.
    pub method: SymbolId,
    /// Parameter or result corresponding to this annotation.
    pub role: MethodTypeRole,
    /// Canonical ordinary source class named by the annotation.
    pub class: SymbolId,
    /// Written class-name token in the method declaration, including any backticks.
    pub origin: SourceSpan,
    /// Declaration and written name of the class in the selected sources.
    pub target: SourceMemberTarget,
}

/// A written parameter type in a completed source primary constructor.
/// All identities and half-open UTF-8 ranges belong to the indexed revision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolvedConstructorType {
    /// Primary constructor whose completed signature supplies the parameter type.
    pub constructor: SymbolId,
    /// Class-owned source parameter, or field for a written `val` or `var`.
    pub parameter: SymbolId,
    /// Constructor-owned formal derived from the same parameter declaration.
    pub formal: SymbolId,
    /// Canonical source class named by the annotation.
    pub class: SymbolId,
    /// Exact written class-name token, including backticks.
    pub origin: SourceSpan,
    /// Definition of the referenced class within the selected sources.
    pub target: SourceMemberTarget,
}

pub(crate) struct WrittenClause<'a> {
    pub(crate) parameters: &'a [TreeId<Untyped>],
    pub(crate) ty: &'a MethodType,
}

pub(crate) struct WrittenSignature<'a> {
    pub(crate) clauses: Vec<WrittenClause<'a>>,
    pub(crate) result: TreeId<Untyped>,
    pub(crate) result_type: TypeId,
}

pub(crate) fn written_signature<'a>(
    file: &'a NamedClassSource,
    store: &'a SemanticStore,
    symbol: SymbolId,
    tree: TreeId<Untyped>,
) -> Option<WrittenSignature<'a>> {
    if !store.symbols.contains(symbol) {
        return None;
    }
    let SymbolInfo::Complete(info) = store.symbols.info(symbol) else {
        return None;
    };
    let TreeKind::DefDef(def) = &file.ast().try_get(tree)?.kind else {
        return None;
    };
    if def.value_param_clauses.len() > 64 {
        return None;
    }
    let mut next = match store.types.try_get(*info)? {
        Type::Poly(poly) if poly.params.len() == def.type_params.len() => poly.result,
        _ if def.type_params.is_empty() => *info,
        _ => return None,
    };
    let mut clauses = Vec::new();
    for parameters in &def.value_param_clauses {
        let Type::Method(ty) = store.types.try_get(next)? else {
            return None;
        };
        if parameters.len() != ty.params.len() {
            return None;
        }
        clauses.push(WrittenClause { parameters, ty });
        next = ty.result;
    }
    Some(WrittenSignature {
        clauses,
        result: def.tpt,
        result_type: next,
    })
}

pub(crate) fn method_types(references: &[crate::ResolvedTypeReference]) -> Vec<ResolvedMethodType> {
    references
        .iter()
        .filter_map(|reference| {
            if reference.kind != SymbolKind::Class {
                return None;
            }
            let (method, role) = match reference.role {
                crate::TypeReferenceRole::MethodParameter { method, parameter } => {
                    (method, MethodTypeRole::Parameter(parameter))
                }
                crate::TypeReferenceRole::MethodResult { method } => {
                    (method, MethodTypeRole::Result)
                }
                _ => return None,
            };
            Some(ResolvedMethodType {
                method,
                role,
                class: reference.symbol,
                origin: reference.origin,
                target: reference.target?,
            })
        })
        .collect()
}

pub(crate) fn constructor_types(
    references: &[crate::ResolvedTypeReference],
) -> Vec<ResolvedConstructorType> {
    references
        .iter()
        .filter_map(|reference| {
            if reference.kind != SymbolKind::Class {
                return None;
            }
            let crate::TypeReferenceRole::ConstructorParameter {
                constructor,
                parameter,
                formal,
            } = reference.role
            else {
                return None;
            };
            Some(ResolvedConstructorType {
                constructor,
                parameter,
                formal,
                class: reference.symbol,
                origin: reference.origin,
                target: reference.target?,
            })
        })
        .collect()
}
