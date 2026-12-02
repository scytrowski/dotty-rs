//! Canonical source type-parameter declarations and binder correspondence.
use crate::core::{
    SemanticStore, SourceDefinition, SymbolId, SymbolInfo, SymbolKind, TreeId, TreeKind, Type,
    TypeId, Untyped, Variance,
};
use crate::{NamedClassSource, SourceMemberTarget, SourceType};
use std::collections::HashMap;

/// An original class- or method-owned type parameter with completed bounds.
/// Names and bounds are owned; IDs and source ranges require the original
/// semantic session and revision. Constructor copies have no second source
/// declaration: their occurrences target this canonical declaration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedTypeParameter {
    /// Canonical source declaration, never an executable constructor copy.
    pub symbol: SymbolId,
    /// Class or method owning this declaration.
    pub owner: SymbolId,
    /// Written semantic name, without backticks or variance.
    pub name: Box<str>,
    /// Declaration range and exact name token from the original parser.
    pub target: SourceMemberTarget,
    /// Completed lower bound in the canonical declaration's context.
    pub low: SourceType,
    /// Completed upper bound in the same context.
    pub high: SourceType,
    /// Variance marker explicitly written on the original declaration.
    pub declared_variance: Option<Variance>,
}

#[derive(Default)]
pub(crate) struct TypeParameters {
    pub targets: HashMap<SymbolId, SourceMemberTarget>,
    pub declarations: HashMap<SymbolId, ResolvedTypeParameter>,
    pub files: HashMap<crate::core::SourceId, Vec<(SymbolId, SourceMemberTarget)>>,
    redirects: HashMap<SymbolId, SymbolId>,
    binders: HashMap<TypeId, Box<[SymbolId]>>,
}
impl TypeParameters {
    pub fn record(&mut self, file: &NamedClassSource, store: &SemanticStore) {
        for class in file.classes() {
            let Some(SourceDefinition::Canonical { source, tree }) =
                file.index().definition_of(class.constructor)
            else {
                continue;
            };
            if source != file.source() {
                continue;
            }
            let Some(TreeKind::DefDef(constructor)) = file.ast().try_get(tree).map(|n| &n.kind)
            else {
                continue;
            };
            let Some(class_parameters) = store.source_class_type_parameters(class.symbol) else {
                continue;
            };
            if constructor.type_params.len() != class_parameters.len() {
                continue;
            }
            let symbols: Vec<_> = class_parameters.iter().map(|p| p.symbol).collect();
            for (&tree, &symbol) in constructor.type_params.iter().zip(&symbols) {
                self.declaration(file, store, tree, symbol, class.symbol);
            }
            if let Some(primary) = store.source_primary_constructor(class.symbol)
                && primary.constructor == class.constructor
                && primary.type_parameters.len() == symbols.len()
            {
                for ((&tree, &derived), &canonical) in constructor
                    .type_params
                    .iter()
                    .zip(&primary.type_parameters)
                    .zip(&symbols)
                {
                    if file
                        .index()
                        .derived_symbol_at(class.constructor, file.source(), tree)
                        == Some(derived)
                    {
                        self.redirects.insert(derived, canonical);
                    }
                }
                self.binder(store, class.constructor, &symbols);
            }
            for method in class.methods() {
                let Some(TreeKind::DefDef(def)) = file.ast().try_get(method.tree).map(|n| &n.kind)
                else {
                    continue;
                };
                let symbols: Option<Vec<_>> = def
                    .type_params
                    .iter()
                    .map(|&tree| {
                        crate::source_declarations::canonical_symbol(
                            store,
                            file.index(),
                            file.source(),
                            tree,
                            method.symbol,
                        )
                    })
                    .collect();
                let Some(symbols) = symbols else { continue };
                for (&tree, &symbol) in def.type_params.iter().zip(&symbols) {
                    self.declaration(file, store, tree, symbol, method.symbol);
                }
                self.binder(store, method.symbol, &symbols);
            }
        }
    }
    fn binder(&mut self, store: &SemanticStore, owner: SymbolId, symbols: &[SymbolId]) {
        let SymbolInfo::Complete(ty) = store.symbols.info(owner) else {
            return;
        };
        if matches!(store.types.try_get(*ty),Some(Type::Poly(poly)) if poly.params.len()==symbols.len() && poly.params.iter().zip(symbols).all(|(p,&s)|store.symbols.get(s).name==*p.name.as_name()))
        {
            self.binders.insert(*ty, symbols.into());
        }
    }
    fn declaration(
        &mut self,
        file: &NamedClassSource,
        store: &SemanticStore,
        tree: TreeId<Untyped>,
        symbol: SymbolId,
        owner: SymbolId,
    ) {
        if crate::source_declarations::canonical_symbol(
            store,
            file.index(),
            file.source(),
            tree,
            owner,
        ) != Some(symbol)
            || store.symbols.get(symbol).kind != SymbolKind::TypeParameter
        {
            return;
        }
        let Some(node) = file.ast().try_get(tree) else {
            return;
        };
        let TreeKind::TypeDef(def) = &node.kind else {
            return;
        };
        if store.symbols.get(symbol).name != *def.name.as_name() {
            return;
        }

        let Some(name) = file.named().syntax().member_names.type_parameter_name(tree) else {
            return;
        };
        let Some(span) = node.position.filter(|p| p.source() == file.source()) else {
            return;
        };
        let declaration = span.span().range();
        if name.start() < declaration.start() || name.end() > declaration.end() {
            return;
        }
        let target = SourceMemberTarget {
            source: file.source(),
            name,
            declaration,
        };
        if self.targets.insert(symbol, target).is_none() {
            self.files
                .entry(file.source())
                .or_default()
                .push((symbol, target));
        }
        let SymbolInfo::Complete(info) = store.symbols.info(symbol) else {
            return;
        };
        let Some(Type::Bounds { low, high }) = store.types.try_get(*info) else {
            return;
        };
        let (Ok(low), Ok(high)) = (
            SourceType::capture(store, *low),
            SourceType::capture(store, *high),
        ) else {
            return;
        };
        self.declarations.insert(
            symbol,
            ResolvedTypeParameter {
                symbol,
                owner,
                name: store.names.resolve(def.name.as_name().text()).into(),
                target,
                low,
                high,
                declared_variance: def.variance,
            },
        );
    }
    pub fn canonical(&self, symbol: SymbolId) -> SymbolId {
        self.redirects.get(&symbol).copied().unwrap_or(symbol)
    }
    pub fn parameter(&self, binder: TypeId, index: u32) -> Option<SymbolId> {
        self.binders.get(&binder)?.get(index as usize).copied()
    }

    pub fn bounds(
        &self,
        file: &NamedClassSource,
        targets: &HashMap<SymbolId, SourceMemberTarget>,
        store: &SemanticStore,
    ) -> Vec<crate::ResolvedTypeReference> {
        let mut result = Vec::new();
        for &(symbol, _) in self.files.get(&file.source()).into_iter().flatten() {
            let Some(parameter) = self.declarations.get(&symbol) else {
                continue;
            };
            let Some(SourceDefinition::Canonical { tree, .. }) =
                file.index().definition_of(parameter.symbol)
            else {
                continue;
            };
            let Some(TreeKind::TypeDef(def)) = file.ast().try_get(tree).map(|n| &n.kind) else {
                continue;
            };
            let Some(TreeKind::TypeBoundsTree(bounds)) =
                file.ast().try_get(def.rhs).map(|n| &n.kind)
            else {
                continue;
            };
            if bounds.alias.is_some() {
                continue;
            }
            for (tree, ty, role) in [
                (
                    bounds.low,
                    parameter.low.ty,
                    crate::TypeReferenceRole::LowerBound {
                        parameter: parameter.symbol,
                    },
                ),
                (
                    bounds.high,
                    parameter.high.ty,
                    crate::TypeReferenceRole::UpperBound {
                        parameter: parameter.symbol,
                    },
                ),
            ] {
                if let Some(tree) = tree {
                    result.extend(
                        crate::source_type_references::capture_annotation(
                            file, targets, store, tree, ty, role, self,
                        )
                        .unwrap_or_default(),
                    );
                }
            }
        }
        result.sort_unstable_by_key(|r| r.origin.span().range().start());
        result
    }
}
