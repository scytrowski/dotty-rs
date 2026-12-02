//! Owned source type occurrences authenticated against completed signatures.
use std::collections::HashMap;

use crate::core::{
    SemanticStore, SourceSpan, SymbolId, SymbolKind, TreeId, TreeKind, Type, TypeId, TypeRefTarget,
    Untyped,
};
use crate::source_declarations::canonical_symbol;
use crate::{NamedClassSource, SourceMemberTarget, SourceType};

/// The written declaration position containing a type reference. Nested type
/// arguments keep the role of their containing annotation. All IDs belong to
/// the originating semantic session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TypeReferenceRole {
    /// A method parameter's explicit type annotation.
    MethodParameter {
        /// Method owning the annotation.
        method: SymbolId,
        /// Canonical method-owned parameter.
        parameter: SymbolId,
    },
    /// An explicitly written method result annotation.
    MethodResult {
        /// Method owning the annotation.
        method: SymbolId,
    },
    /// A primary constructor parameter's annotation.
    ConstructorParameter {
        /// Canonical primary constructor.
        constructor: SymbolId,
        /// Class-owned source parameter or field.
        parameter: SymbolId,
        /// Constructor-owned executable formal for the same declaration.
        formal: SymbolId,
    },
}

/// A written type-name token paired with its completed semantic type. This is
/// an owned projection, not a second type model or a request to perform typing.
/// Names and structural types survive arena release; IDs and byte spans require
/// the original session and source revision. Missing, rejected or unsupported
/// annotations supply no references.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedTypeReference {
    /// Canonical declaration designated by this token.
    pub symbol: SymbolId,
    /// Semantic owner of that declaration, if it has one.
    pub owner: Option<SymbolId>,
    /// Exact declaration kind; builtins retain their real symbol and kind.
    pub kind: SymbolKind,
    /// Original UTF-8 token range, including backticks.
    pub origin: SourceSpan,
    /// Source declaration within the selected files, when available. Builtins
    /// can have a type without a local navigation target.
    pub target: Option<SourceMemberTarget>,
    /// Position in the declaration containing this occurrence.
    pub role: TypeReferenceRole,
    /// Type denoted by this syntax. For an applied constructor token this is
    /// the complete application, while each argument has its own occurrence.
    pub ty: SourceType,
}

pub(crate) fn signature_references(
    file: &NamedClassSource,
    targets: &HashMap<SymbolId, SourceMemberTarget>,
    store: &SemanticStore,
) -> Vec<ResolvedTypeReference> {
    let mut result = Vec::new();
    for class in file.classes() {
        for declaration in std::iter::once(crate::source_declarations::Declaration {
            symbol: class.constructor,
            tree: match file.index().definition_of(class.constructor) {
                Some(crate::core::SourceDefinition::Canonical { source, tree })
                    if source == file.source() =>
                {
                    tree
                }
                _ => continue,
            },
        })
        .chain(class.methods())
        {
            let Some(signature) = crate::source_signature_types::written_signature(
                file,
                store,
                declaration.symbol,
                declaration.tree,
            ) else {
                continue;
            };
            let constructor = declaration.symbol == class.constructor;
            if constructor
                && (signature.clauses.len() != 1
                    || signature.clauses[0].ty.kind != crate::core::MethodKind::Plain)
            {
                continue;
            }
            for clause in &signature.clauses {
                for (&tree, slot) in clause.parameters.iter().zip(&clause.ty.params) {
                    let Some(TreeKind::ValDef(parameter)) =
                        file.ast().try_get(tree).map(|n| &n.kind)
                    else {
                        continue;
                    };
                    if parameter.name != slot.name {
                        continue;
                    }
                    let Some(symbol) = canonical_symbol(
                        store,
                        file.index(),
                        file.source(),
                        tree,
                        if constructor {
                            class.symbol
                        } else {
                            declaration.symbol
                        },
                    ) else {
                        continue;
                    };
                    let role = if constructor {
                        let Some(formal) =
                            file.index()
                                .derived_symbol_at(class.constructor, file.source(), tree)
                        else {
                            continue;
                        };
                        if !store.symbols.contains(formal)
                            || store.symbols.get(formal).owner != Some(class.constructor)
                            || store.symbols.get(formal).kind != SymbolKind::Parameter
                            || file.index().definition_of(formal)
                                != Some(crate::core::SourceDefinition::Derived {
                                    source: file.source(),
                                    tree,
                                })
                        {
                            continue;
                        }
                        TypeReferenceRole::ConstructorParameter {
                            constructor: class.constructor,
                            parameter: symbol,
                            formal,
                        }
                    } else {
                        TypeReferenceRole::MethodParameter {
                            method: declaration.symbol,
                            parameter: symbol,
                        }
                    };
                    if let Some(reference) =
                        capture(file, targets, store, parameter.tpt, slot.ty, role)
                    {
                        result.push(reference);
                    }
                }
            }
            if !constructor
                && let Some(reference) = capture(
                    file,
                    targets,
                    store,
                    signature.result,
                    signature.result_type,
                    TypeReferenceRole::MethodResult {
                        method: declaration.symbol,
                    },
                )
            {
                result.push(reference);
            }
        }
    }
    result.sort_unstable_by_key(|r| r.origin.span().range().start());
    result
}

fn capture(
    file: &NamedClassSource,
    targets: &HashMap<SymbolId, SourceMemberTarget>,
    store: &SemanticStore,
    tree: TreeId<Untyped>,
    ty: TypeId,
    role: TypeReferenceRole,
) -> Option<ResolvedTypeReference> {
    let node = file.ast().try_get(tree)?;
    let TreeKind::Ident(ident) = &node.kind else {
        return None;
    };
    let Type::TypeRef {
        target: TypeRefTarget::Symbol(symbol),
        ..
    } = store.types.try_get(ty)?
    else {
        return None;
    };
    if !store.symbols.contains(*symbol) {
        return None;
    }
    let entry = store.symbols.get(*symbol);
    if !matches!(entry.kind, SymbolKind::Class | SymbolKind::Trait) || entry.name != ident.name {
        return None;
    }
    Some(ResolvedTypeReference {
        symbol: *symbol,
        owner: entry.owner,
        kind: entry.kind,
        origin: node.position.filter(|p| p.source() == file.source())?,
        target: targets.get(symbol).copied(),
        role,
        ty: SourceType::capture(store, ty).ok()?,
    })
}
