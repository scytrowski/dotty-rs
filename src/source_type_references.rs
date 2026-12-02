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
    /// Explicit lower bound of a class or method type parameter.
    LowerBound {
        /// Canonical parameter declaring the bound.
        parameter: SymbolId,
    },
    /// Explicit upper bound of a class or method type parameter.
    UpperBound {
        /// Canonical parameter declaring the bound.
        parameter: SymbolId,
    },
}

/// A written type-name token paired with its completed semantic type. This is
/// an owned projection, not a second type model or a request to perform typing.
/// Names and structural types survive arena release; IDs and byte spans require
/// the original session and source revision. Missing, rejected or unsupported
/// annotations supply no references.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedTypeReference {
    /// Canonical declaration designated by this token. A constructor-owned
    /// type-parameter copy targets its original class parameter.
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
    /// A constructor annotation can retain its executable parameter binder here
    /// while `symbol` identifies the canonical source declaration.
    pub ty: SourceType,
}

pub(crate) fn signature_references(
    file: &NamedClassSource,
    targets: &HashMap<SymbolId, SourceMemberTarget>,
    store: &SemanticStore,
    parameters: &crate::source_type_parameters::TypeParameters,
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
                    result.extend(
                        capture_annotation(
                            file,
                            targets,
                            store,
                            parameter.tpt,
                            slot.ty,
                            role,
                            parameters,
                        )
                        .unwrap_or_default(),
                    );
                }
            }
            if !constructor {
                result.extend(
                    capture_annotation(
                        file,
                        targets,
                        store,
                        signature.result,
                        signature.result_type,
                        TypeReferenceRole::MethodResult {
                            method: declaration.symbol,
                        },
                        parameters,
                    )
                    .unwrap_or_default(),
                );
            }
        }
    }
    result.sort_unstable_by_key(|r| r.origin.span().range().start());
    result
}

pub(crate) fn capture_annotation(
    file: &NamedClassSource,
    targets: &HashMap<SymbolId, SourceMemberTarget>,
    store: &SemanticStore,
    tree: TreeId<Untyped>,
    ty: TypeId,
    role: TypeReferenceRole,
    parameters: &crate::source_type_parameters::TypeParameters,
) -> Option<Vec<ResolvedTypeReference>> {
    let mut walk = Walk {
        file,
        targets,
        store,
        remaining: 256,
        role,
        parameters,
    };
    let mut result = Vec::new();
    walk.visit(tree, ty, None, 0, &mut result)?;
    Some(result)
}

struct Walk<'a> {
    file: &'a NamedClassSource,
    targets: &'a HashMap<SymbolId, SourceMemberTarget>,
    store: &'a SemanticStore,
    remaining: usize,
    role: TypeReferenceRole,
    parameters: &'a crate::source_type_parameters::TypeParameters,
}
impl Walk<'_> {
    fn visit(
        &mut self,
        tree: TreeId<Untyped>,
        ty: TypeId,
        display: Option<TypeId>,
        depth: usize,
        out: &mut Vec<ResolvedTypeReference>,
    ) -> Option<()> {
        if depth >= 64 || self.remaining == 0 {
            return None;
        }
        self.remaining -= 1;
        let node = self.file.ast().try_get(tree)?;
        if matches!(node.kind, TreeKind::TypeTree(_)) {
            return Some(());
        }
        let origin = node.position.filter(|p| p.source() == self.file.source())?;
        match (&node.kind, self.store.types.try_get(ty)?) {
            (
                TreeKind::Ident(ident),
                Type::TypeRef {
                    target: TypeRefTarget::Symbol(symbol),
                    ..
                },
            ) => {
                if !self.store.symbols.contains(*symbol) {
                    return None;
                }
                let entry = self.store.symbols.get(*symbol);
                if !matches!(
                    entry.kind,
                    SymbolKind::Class | SymbolKind::Trait | SymbolKind::TypeParameter
                ) || entry.name != ident.name
                {
                    return None;
                }
                let symbol = self.parameters.canonical(*symbol);
                let entry = self.store.symbols.get(symbol);
                if entry.name != ident.name {
                    return None;
                }
                out.push(ResolvedTypeReference {
                    symbol,
                    owner: entry.owner,
                    kind: entry.kind,
                    origin,
                    target: self.targets.get(&symbol).copied(),
                    role: self.role,
                    ty: SourceType::capture(self.store, display.unwrap_or(ty)).ok()?,
                });
                Some(())
            }
            (TreeKind::Ident(ident), Type::ParamRef { binder, index }) => {
                let symbol = self.parameters.parameter(*binder, *index)?;
                let entry = self.store.symbols.get(symbol);
                if entry.name != ident.name {
                    return None;
                }
                out.push(ResolvedTypeReference {
                    symbol,
                    owner: entry.owner,
                    kind: entry.kind,
                    origin,
                    target: self.targets.get(&symbol).copied(),
                    role: self.role,
                    ty: SourceType::capture(self.store, display.unwrap_or(ty)).ok()?,
                });
                Some(())
            }
            (TreeKind::AppliedTypeTree(applied), Type::Applied { tycon, args })
                if applied.args.len() == args.len() =>
            {
                // The selected constructor keeps the complete applied view;
                // its children are paired in canonical argument order.
                let tycon = *tycon;
                let args = args.clone();
                self.visit(applied.tpt, tycon, Some(ty), depth + 1, out)?;
                for (&tree, ty) in applied.args.iter().zip(args) {
                    self.visit(tree, ty, None, depth + 1, out)?;
                }
                Some(())
            }
            // Inferred results have no written token.
            (TreeKind::TypeTree(_), _) => Some(()),
            _ => None,
        }
    }
}
