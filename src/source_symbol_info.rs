//! Arena-independent signature data for indexed source symbols.

use crate::core::{
    MethodKind, SemanticStore, SymbolId, SymbolInfo, SymbolKind, Type, TypeId, TypeRefTarget,
};

/// A reference to a class or trait by its canonical identity within one revision.
/// Covers builtins and top-level class types with no prefix or a package prefix.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceNamedType {
    /// Exact semantic type, usable with the original type arena.
    pub ty: TypeId,
    /// Class or trait designated by the type reference in the original session.
    pub symbol: SymbolId,
    /// Simple semantic name, retained for clients that release the arena.
    pub name: Box<str>,
}

impl SourceNamedType {
    pub(crate) fn capture(store: &SemanticStore, ty: TypeId) -> Option<Self> {
        let Type::TypeRef {
            prefix,
            target: TypeRefTarget::Symbol(symbol),
        } = store.types.try_get(ty)?
        else {
            return None;
        };
        match store.types.try_get(*prefix)? {
            Type::NoPrefix => {}
            Type::TypeRef {
                target: TypeRefTarget::Symbol(package),
                ..
            } if store.symbols.contains(*package)
                && store.symbols.get(*package).kind == SymbolKind::Package => {}
            _ => return None,
        }
        if !store.symbols.contains(*symbol) {
            return None;
        }
        let target = store.symbols.get(*symbol);
        matches!(target.kind, SymbolKind::Class | SymbolKind::Trait).then(|| Self {
            ty,
            symbol: *symbol,
            name: store.names.resolve(target.name.text()).into(),
        })
    }
}

/// One formal of a completed value parameter clause, in declaration order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceSignatureParameter {
    /// Getter registered for this formal on this exact declaration, in the original session.
    /// `None` denotes a required parameter.
    pub default_getter: Option<SymbolId>,
    /// Semantic name from the selected method's formal parameter.
    pub name: Box<str>,
    /// Whether this formal accepts a repeated argument sequence. For canonical
    /// source `T*` parameters, `ty` is the element type and this flag is true;
    /// the parameter symbol separately retains `Type::Repeated`. Capturing this
    /// flag does not enable repeated calls or supply a runtime sequence type.
    pub varargs: bool,
    /// Exact completed type in the method binder, including a literal singleton
    /// with its original payload rather than an implicit widened type. A by-name formal retains its
    /// wrapper; a repeated formal retains its element type, paired with `varargs`.
    pub ty: crate::SourceType,
}

/// One completed value parameter clause in a method signature.
/// Names and types are owned. The binder and all referenced IDs belong to the
/// original session. Empty clauses remain observable in declaration order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceSignatureClause {
    /// Exact nested `Type::Method` binder in the semantic arena.
    pub ty: TypeId,
    /// Ordinary, legacy implicit or contextual binding mode from the typer.
    pub kind: MethodKind,
    /// Ordered formals of this clause.
    pub parameters: Box<[SourceSignatureParameter]>,
}

/// Signature information supported by the retained source index, describing
/// either a declaration or one receiver-adapted member use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceSymbolSignature {
    /// An ordinary source class. Its identity is the symbol at the queried site.
    Class,
    /// Completed declared, inferred or receiver-adapted value type.
    Value(crate::SourceType),
    /// A completed method with an optional leading type clause and ordered value clauses.
    Method {
        /// Exact method type described here. `symbol_info_at` retains the
        /// declaration; `member_type_at` retains its receiver-adapted binder.
        ty: TypeId,
        /// Ordered type parameters of a leading polymorphic clause, or an empty slice.
        type_parameters: Box<[crate::SourceTypeParameter]>,
        /// Ordered value clauses, preserving their kinds and empty lists.
        /// An empty slice means a parameterless method. `()()` has two empty clauses.
        /// Capture supports at most 64 clauses and 256 total value parameters.
        clauses: Box<[SourceSignatureClause]>,
        /// Result type of the captured declaration or receiver-adapted signature.
        result: crate::SourceType,
    },
}

/// Spelling and a captured signature. Declaration queries share one value per
/// symbol; receiver-adapted member queries keep a separate value per use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceSymbolInfo {
    /// Semantic name of the declaration, without source quoting.
    pub name: Box<str>,
    /// Captured declaration or receiver-adapted signature in this revision.
    pub signature: SourceSymbolSignature,
}

impl SourceSymbolInfo {
    pub(crate) fn capture(store: &SemanticStore, id: SymbolId) -> Option<Self> {
        Self::capture_info(store, id, store.symbols.get(id).info)
    }

    pub(crate) fn capture_type(store: &SemanticStore, id: SymbolId, ty: TypeId) -> Option<Self> {
        Self::capture_info(store, id, SymbolInfo::Complete(ty))
    }

    fn capture_info(store: &SemanticStore, id: SymbolId, info: SymbolInfo) -> Option<Self> {
        let symbol = store.symbols.get(id);
        let signature = match symbol.kind {
            SymbolKind::Class => SourceSymbolSignature::Class,
            SymbolKind::Field | SymbolKind::Parameter | SymbolKind::Local => {
                let SymbolInfo::Complete(ty) = info else {
                    return None;
                };
                SourceSymbolSignature::Value(crate::SourceType::capture(store, ty).ok()?)
            }
            SymbolKind::Method | SymbolKind::Constructor => {
                let SymbolInfo::Complete(ty) = info else {
                    return None;
                };
                let (type_parameters, callable) = match store.types.try_get(ty)? {
                    Type::Poly(poly) => (
                        crate::SourceTypeParameter::capture_all(store, ty).ok()?,
                        poly.result,
                    ),
                    _ => (Box::default(), ty),
                };
                let (clauses, result) = capture_clauses(store, id, callable)?;
                SourceSymbolSignature::Method {
                    ty,
                    type_parameters,
                    clauses,
                    result,
                }
            }
            _ => return None,
        };
        Some(Self {
            name: store.names.resolve(symbol.name.text()).into(),
            signature,
        })
    }
}

// Shared owned projection for declarations and the typer's exact substitutions.
pub(crate) fn capture_clauses(
    store: &SemanticStore,
    id: SymbolId,
    callable: TypeId,
) -> Option<(Box<[SourceSignatureClause]>, crate::SourceType)> {
    let mut clauses: Vec<SourceSignatureClause> = Vec::new();
    let mut next = callable;
    let mut ordinal = 0;
    while let Some(Type::Method(method)) = store.types.try_get(next) {
        if clauses.len() == 64
            || clauses.iter().any(|clause| clause.ty == next)
            || ordinal + method.params.len() > 256
        {
            return None;
        }
        let parameters = method
            .params
            .iter()
            .enumerate()
            .map(|(i, p)| {
                if p.erased
                    || matches!(store.types.try_get(p.ty), Some(Type::Repeated { .. }))
                    || (p.varargs
                        && (i + 1 != method.params.len()
                            || method.kind != MethodKind::Plain
                            || matches!(store.types.try_get(p.ty), Some(Type::ByName { .. }))))
                {
                    return None;
                }
                Some(SourceSignatureParameter {
                    default_getter: store.default_getter(id, ordinal + i),
                    varargs: p.varargs,
                    name: store.names.resolve(p.name.as_name().text()).into(),
                    ty: crate::SourceType::capture(store, p.ty).ok()?,
                })
            })
            .collect::<Option<Box<[_]>>>()?;
        ordinal += method.params.len();
        clauses.push(SourceSignatureClause {
            ty: next,
            kind: method.kind,
            parameters,
        });
        next = method.result;
    }
    Some((
        clauses.into_boxed_slice(),
        crate::SourceType::capture(store, next).ok()?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_repeated_formal_shapes_return_no_partial_signature() {
        use crate::core::{Definitions, MethodParam, MethodType, TermName};
        let mut store = SemanticStore::new();
        let defs = Definitions::bootstrap(&mut store);
        let name = TermName::new(store.names.intern("xs"));
        let repeated = store.types.alloc(Type::Repeated { element: defs.int });
        let by_name = store.types.alloc(Type::ByName { result: defs.int });
        let param = |ty, varargs, erased| MethodParam {
            name,
            ty,
            varargs,
            erased,
        };
        for (parameters, kind) in [
            (
                vec![param(defs.int, true, false), param(defs.int, false, false)],
                MethodKind::Plain,
            ),
            (vec![param(defs.int, true, false)], MethodKind::Contextual),
            (vec![param(by_name, true, false)], MethodKind::Plain),
            (vec![param(repeated, true, false)], MethodKind::Plain),
            (vec![param(repeated, false, false)], MethodKind::Plain),
            (vec![param(defs.int, false, true)], MethodKind::Plain),
        ] {
            let ty = store.types.alloc(Type::Method(MethodType {
                params: parameters,
                result: defs.int,
                kind,
            }));
            let mark = store.checkpoint();
            assert!(capture_clauses(&store, defs.object_class, ty).is_none());
            assert_eq!(store.checkpoint(), mark);
        }
    }
}
