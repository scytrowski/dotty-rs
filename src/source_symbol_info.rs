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
    /// Completed type of this formal.
    pub ty: crate::SourceType,
}

/// One completed value parameter clause in a method declaration.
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

/// Declaration information supported by the retained source index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceSymbolSignature {
    /// An ordinary source class. Its identity is the symbol at the queried site.
    Class,
    /// Completed declared or inferred type of a field, parameter or method local.
    Value(crate::SourceType),
    /// A completed method with an optional leading type clause and ordered value clauses.
    Method {
        /// Original declaration type for clients retaining the semantic store.
        ty: TypeId,
        /// Ordered type parameters of a leading polymorphic clause, or an empty slice.
        type_parameters: Box<[crate::SourceTypeParameter]>,
        /// Ordered value clauses, preserving their kinds and empty lists.
        /// An empty slice means a parameterless method. `()()` has two empty clauses.
        /// Capture supports at most 64 clauses and 256 total value parameters.
        clauses: Box<[SourceSignatureClause]>,
        /// Completed explicit or inferred result type of this declaration.
        result: crate::SourceType,
    },
}

/// Spelling and typed declaration information shared by all sites of one symbol.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceSymbolInfo {
    /// Semantic name of the declaration, without source quoting.
    pub name: Box<str>,
    /// Captured declaration signature in this revision.
    pub signature: SourceSymbolSignature,
}

impl SourceSymbolInfo {
    pub(crate) fn capture(store: &SemanticStore, id: SymbolId) -> Option<Self> {
        let symbol = store.symbols.get(id);
        let signature = match symbol.kind {
            SymbolKind::Class => SourceSymbolSignature::Class,
            SymbolKind::Field | SymbolKind::Parameter | SymbolKind::Local => {
                let SymbolInfo::Complete(ty) = symbol.info else {
                    return None;
                };
                SourceSymbolSignature::Value(crate::SourceType::capture(store, ty).ok()?)
            }
            SymbolKind::Method | SymbolKind::Constructor => {
                let SymbolInfo::Complete(ty) = symbol.info else {
                    return None;
                };
                let (type_parameters, callable) = match store.types.try_get(ty)? {
                    Type::Poly(poly) => (
                        crate::SourceTypeParameter::capture_all(store, ty).ok()?,
                        poly.result,
                    ),
                    _ => (Box::default(), ty),
                };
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
                            if p.erased || p.varargs {
                                return None;
                            }
                            Some(SourceSignatureParameter {
                                default_getter: store.default_getter(id, ordinal + i),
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
                SourceSymbolSignature::Method {
                    ty,
                    type_parameters,
                    clauses: clauses.into_boxed_slice(),
                    result: crate::SourceType::capture(store, next).ok()?,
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
