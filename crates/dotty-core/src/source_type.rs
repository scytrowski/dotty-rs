//! Owned projections of semantic types for clients retaining analysis results.
use crate::{SemanticStore, SymbolId, SymbolKind, Type, TypeId, TypeRefTarget, Variance};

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
        if !matches!(target.kind, SymbolKind::Class | SymbolKind::Trait) {
            return None;
        }
        Some(Self {
            ty,
            symbol: *symbol,
            name: store.names.try_resolve(target.name.text())?.into(),
        })
    }
}

/// An owned view of a type from one semantic session.
/// IDs retain their original meaning only with that session's stores. The
/// structure and copied names remain readable after those stores are released.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceType {
    /// Exact type in the original semantic arena.
    pub ty: TypeId,
    /// Supported structure projected from the semantic type.
    pub kind: SourceTypeKind,
}

/// Structural information retained for a source type.
/// This presentation view performs no type inference, normalization or equality.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceTypeKind {
    /// A class or trait reference with no prefix or a package prefix.
    Named(SourceNamedType),
    /// An exact supported literal singleton, without a fabricated class symbol
    /// or implicit widening. Its copied payload survives arena/name-table release.
    Literal(crate::SourceLiteral),
    /// A source type parameter referenced by its canonical symbol.
    TypeParameter {
        /// Exact declaration in the original symbol table.
        symbol: SymbolId,
        /// Copied semantic parameter name.
        name: Box<str>,
    },
    /// A type parameter reference inside a polymorphic method binder.
    Parameter {
        /// Exact enclosing `Type::Poly` identity.
        binder: TypeId,
        /// Zero-based ordinal in that binder.
        index: u32,
        /// Copied name of the referenced parameter.
        name: Box<str>,
    },
    /// A type constructor with its semantic arguments in declaration order.
    Applied {
        /// Exact constructor view.
        constructor: Box<SourceType>,
        /// Ordered arguments, preserving nesting and original type IDs.
        arguments: Box<[SourceType]>,
    },
    /// The exact semantic `Type::ByName` wrapper of a parameter. This view
    /// preserves its result type without evaluating it or constructing a thunk.
    ByName {
        /// Expected value type after the by-name parameter is read.
        result: Box<SourceType>,
    },
    /// The exact semantic `Type::Repeated` marker on a source parameter symbol.
    /// A method's formal instead stores its element type and a separate varargs
    /// flag. This view does not manufacture a runtime sequence type.
    Repeated {
        /// Element type retained by the original parameter marker.
        element: Box<SourceType>,
    },
    /// A semantic union with its original operand order and nesting.
    Union {
        /// Left operand in the original type graph.
        left: Box<SourceType>,
        /// Right operand in the original type graph.
        right: Box<SourceType>,
    },
    /// A semantic intersection with its original operand order and nesting.
    Intersection {
        /// Left operand in the original type graph.
        left: Box<SourceType>,
        /// Right operand in the original type graph.
        right: Box<SourceType>,
    },
}

/// Reason a semantic type cannot be projected into an owned source view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceTypeError {
    /// The ID is unavailable or its arena reservation is still unfilled.
    Unavailable(TypeId),
    /// The semantic type or its prefix is outside the supported view.
    Unsupported(TypeId),
    /// Expanding this node would exceed 64 levels or 256 visited nodes.
    LimitExceeded(TypeId),
    /// A structural child refers to a node already being expanded.
    Cycle(TypeId),
    /// A parameter reference has an unavailable, unsupported or out-of-range binder.
    InvalidParameter {
        /// Reported binder identity.
        binder: TypeId,
        /// Reported zero-based ordinal.
        index: u32,
    },
}

/// A type parameter and its bounds from an exact polymorphic method binder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceTypeParameter {
    /// Original `Type::Poly` binder.
    pub binder: TypeId,
    /// Ordinal matching `Type::ParamRef::index`.
    pub index: u32,
    /// Copied semantic name.
    pub name: Box<str>,
    /// Lower bound from the semantic declaration.
    pub low: SourceType,
    /// Upper bound from the semantic declaration.
    pub high: SourceType,
    /// Declaration variance preserved from the original parameter.
    pub declared_variance: Option<Variance>,
}

impl SourceTypeParameter {
    /// Captures the ordered parameters of a `Type::Poly` in the same session.
    /// Bounds use the same supported subset as [`SourceType::capture`]. Parameter
    /// references keep their binder and ordinal, including in recursive bounds.
    /// A shared budget of 256 nodes and 64 levels bounds the complete list.
    /// An error returns no partial list and leaves the store unchanged.
    pub fn capture_all(
        store: &SemanticStore,
        binder: TypeId,
    ) -> Result<Box<[Self]>, SourceTypeError> {
        let ty = store
            .types
            .try_get(binder)
            .ok_or(SourceTypeError::Unavailable(binder))?;
        let Type::Poly(poly) = ty else {
            return Err(SourceTypeError::Unsupported(binder));
        };
        let mut capture = Capture {
            store,
            remaining: 256,
            active: Vec::new(),
        };
        let mut result = Vec::new();
        for (index, param) in poly.params.iter().enumerate() {
            if capture.remaining == 0 {
                return Err(SourceTypeError::LimitExceeded(binder));
            }
            capture.remaining -= 1;
            let name = store
                .names
                .try_resolve(param.name.as_name().text())
                .ok_or(SourceTypeError::Unsupported(binder))?;
            let bounds = store
                .types
                .try_get(param.bounds)
                .ok_or(SourceTypeError::Unavailable(param.bounds))?;
            let Type::Bounds { low, high } = bounds else {
                return Err(SourceTypeError::Unsupported(param.bounds));
            };
            result.push(Self {
                binder,
                index: index
                    .try_into()
                    .map_err(|_| SourceTypeError::LimitExceeded(binder))?,
                name: name.into(),
                low: capture.capture(*low)?,
                high: capture.capture(*high)?,
                declared_variance: param.declared_variance,
            });
        }
        Ok(result.into_boxed_slice())
    }
}

impl std::fmt::Display for SourceTypeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for SourceTypeError {}

impl SourceType {
    /// Copies the supported type structure and names from the original session.
    /// Supports simple class and trait references, type applications, unions,
    /// intersections, literal singleton types, by-name/repeated parameter wrappers and type parameter
    /// references. Traversal is bounded
    /// to 64 levels and 256 nodes, counting repeated visits to shared children.
    /// The store is borrowed read-only and an error returns no partial view.
    /// The caller must supply an ID from this store. Same-slot foreign IDs cannot
    /// be distinguished. The result remains readable after the store is dropped.
    ///
    /// ```
    /// use dotty_core::{SourceType, SourceTypeKind};
    /// use dotty_core::{Definitions, SemanticStore, Type};
    /// let mut store = SemanticStore::new();
    /// let defs = Definitions::bootstrap(&mut store);
    /// let union = store.types.alloc(Type::Or { left: defs.int, right: defs.boolean });
    /// let view = SourceType::capture(&store, union)?;
    /// drop(store);
    /// let SourceTypeKind::Union { left, right } = &view.kind else { panic!() };
    /// assert_eq!(left.as_named().unwrap().name.as_ref(), "Int");
    /// assert_eq!(right.as_named().unwrap().name.as_ref(), "Boolean");
    /// # Ok::<(), dotty_core::SourceTypeError>(())
    /// ```
    pub fn capture(store: &SemanticStore, ty: TypeId) -> Result<Self, SourceTypeError> {
        Capture {
            store,
            remaining: 256,
            active: Vec::new(),
        }
        .capture(ty)
    }

    /// The named leaf when this view is a simple class or trait reference.
    pub fn as_named(&self) -> Option<&SourceNamedType> {
        match &self.kind {
            SourceTypeKind::Named(named) => Some(named),
            _ => None,
        }
    }
}

struct Capture<'a> {
    store: &'a SemanticStore,
    remaining: usize,
    active: Vec<TypeId>,
}
impl Capture<'_> {
    fn capture(&mut self, ty: TypeId) -> Result<SourceType, SourceTypeError> {
        if self.remaining == 0 || self.active.len() == 64 {
            return Err(SourceTypeError::LimitExceeded(ty));
        }
        if self.active.contains(&ty) {
            return Err(SourceTypeError::Cycle(ty));
        }
        self.remaining -= 1;
        self.store
            .types
            .try_get(ty)
            .ok_or(SourceTypeError::Unavailable(ty))?;
        self.active.push(ty);
        let kind = self.kind(ty);
        self.active.pop();
        Ok(SourceType { ty, kind: kind? })
    }

    fn kind(&mut self, ty: TypeId) -> Result<SourceTypeKind, SourceTypeError> {
        match self.store.types.get(ty) {
            Type::Constant(constant) => crate::SourceLiteral::capture(self.store, constant)
                .map(SourceTypeKind::Literal)
                .ok_or(SourceTypeError::Unsupported(ty)),
            Type::ParamRef { binder, index } => {
                let Some(Type::Poly(poly)) = self.store.types.try_get(*binder) else {
                    return Err(SourceTypeError::InvalidParameter {
                        binder: *binder,
                        index: *index,
                    });
                };
                let param =
                    poly.params
                        .get(*index as usize)
                        .ok_or(SourceTypeError::InvalidParameter {
                            binder: *binder,
                            index: *index,
                        })?;
                let name = self
                    .store
                    .names
                    .try_resolve(param.name.as_name().text())
                    .ok_or(SourceTypeError::Unsupported(ty))?;
                Ok(SourceTypeKind::Parameter {
                    binder: *binder,
                    index: *index,
                    name: name.into(),
                })
            }
            Type::TypeRef {
                prefix,
                target: TypeRefTarget::Symbol(symbol),
            } if self.store.symbols.contains(*symbol)
                && self.store.symbols.get(*symbol).kind == SymbolKind::TypeParameter
                && match self.store.types.try_get(*prefix) {
                    Some(Type::NoPrefix) => true,
                    Some(Type::ThisType { class }) => {
                        self.store.symbols.get(*symbol).owner == Some(*class)
                    }
                    _ => false,
                } =>
            {
                let name = self
                    .store
                    .names
                    .try_resolve(self.store.symbols.get(*symbol).name.text())
                    .ok_or(SourceTypeError::Unsupported(ty))?;
                Ok(SourceTypeKind::TypeParameter {
                    symbol: *symbol,
                    name: name.into(),
                })
            }
            Type::Applied { tycon, args } => Ok(SourceTypeKind::Applied {
                constructor: Box::new(self.capture(*tycon)?),
                arguments: args
                    .iter()
                    .map(|arg| self.capture(*arg))
                    .collect::<Result<Vec<_>, _>>()?
                    .into_boxed_slice(),
            }),
            Type::ByName { result } => Ok(SourceTypeKind::ByName {
                result: Box::new(self.capture(*result)?),
            }),
            Type::Repeated { element } => Ok(SourceTypeKind::Repeated {
                element: Box::new(self.capture(*element)?),
            }),
            Type::Or { left, right } => Ok(SourceTypeKind::Union {
                left: Box::new(self.capture(*left)?),
                right: Box::new(self.capture(*right)?),
            }),
            Type::And { left, right } => Ok(SourceTypeKind::Intersection {
                left: Box::new(self.capture(*left)?),
                right: Box::new(self.capture(*right)?),
            }),
            _ => SourceNamedType::capture(self.store, ty)
                .map(SourceTypeKind::Named)
                .ok_or(SourceTypeError::Unsupported(ty)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn foundational_views_own_literals_and_report_missing_class_names() {
        let mut store = SemanticStore::new();
        let defs = crate::Definitions::bootstrap(&mut store);
        let text = store.names.intern("Café\n😀");
        let literal = store
            .types
            .alloc(Type::Constant(crate::Constant::String(text)));
        let captured = SourceType::capture(&store, literal).unwrap();
        let Type::TypeRef {
            target: TypeRefTarget::Symbol(class),
            ..
        } = *store.types.get(defs.int)
        else {
            panic!()
        };
        store.symbols.get_mut(class).name =
            crate::Name::new(crate::NameId::new(u32::MAX), crate::Namespace::Type);
        let checkpoint = store.checkpoint();
        assert_eq!(
            SourceType::capture(&store, defs.int),
            Err(SourceTypeError::Unsupported(defs.int))
        );
        assert_eq!(store.checkpoint(), checkpoint);
        drop(store);
        assert_eq!(
            captured.kind,
            SourceTypeKind::Literal(crate::SourceLiteral::String("Café\n😀".into()))
        );
    }
}
