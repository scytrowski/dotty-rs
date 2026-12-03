//! Short, owned type descriptions for argument diagnostics.
use super::{
    SemanticStore, SourceId, SymbolId, TermRefTarget, Type, TypeId, TypeRefTarget, TyperError,
};

impl TyperError {
    /// Stable category for supported source diagnostics. Covers unresolved type
    /// and term names, expected expression mismatches or unsupported conformance,
    /// ordinary call failures, and unsupported method/constructor type-argument
    /// bound checks, repeated parameter reads/calls and unsupported polymorphic
    /// application shapes. Unsupported checks remain distinct from bound violations.
    /// Other variants retain their typed payload without a diagnostic code.
    pub fn diagnostic_code(&self) -> Option<&'static str> {
        match self {
            Self::TypeNameNotFound { .. } => Some("typer.type_name_not_found"),
            Self::TermNameNotFound { .. } => Some("typer.term_name_not_found"),
            Self::ExpectedExpressionTypeMismatch { .. } => {
                Some("typer.expected_expression_type_mismatch")
            }
            Self::ExpectedExpressionConformanceUnsupported { .. } => {
                Some("typer.expected_expression_conformance_unsupported")
            }
            Self::ExplicitTypeArgumentBoundCheckUnsupported { .. } => {
                Some("typer.explicit_type_argument_bound_check_unsupported")
            }
            Self::ConstructorTypeArgumentBoundCheckUnsupported { .. } => {
                Some("typer.constructor_type_argument_bound_check_unsupported")
            }
            Self::VarargsApplicationParameterDeferred { .. } => {
                Some("typer.varargs_application_parameter_deferred")
            }
            Self::VarargsParameterReferenceDeferred { .. } => {
                Some("typer.varargs_parameter_reference_deferred")
            }
            Self::UnsupportedPolymorphicApplicationShape { .. } => {
                Some("typer.unsupported_polymorphic_application_shape")
            }
            Self::OverloadApplicationNoApplicable { .. } => Some("typer.no_applicable_overload"),
            Self::AmbiguousOverloadApplication { .. } => Some("typer.ambiguous_overload"),
            other => other.call_error_code(),
        }
    }

    /// Stable diagnostic code for arity, argument-type and named argument binding failures.
    /// Other failures, including explicit type-argument errors, return `None`.
    pub fn call_error_code(&self) -> Option<&'static str> {
        match self {
            Self::MissingRequiredArgument { .. } => Some("typer.missing_required_argument"),
            Self::UnknownNamedArgument { .. } => Some("typer.unknown_named_argument"),
            Self::DuplicateNamedArgument { .. } => Some("typer.duplicate_named_argument"),
            Self::PositionalAfterNamedArgument { .. } => {
                Some("typer.positional_after_named_argument")
            }
            Self::ApplicationArityMismatch { .. } => Some("typer.application_arity_mismatch"),
            Self::ApplicationArgumentTypeMismatch { .. } => {
                Some("typer.application_argument_type_mismatch")
            }
            _ => None,
        }
    }

    pub(super) fn argument_type_mismatch(
        store: &SemanticStore,
        source: SourceId,
        tree_index: u32,
        argument_index: usize,
        actual: TypeId,
        expected: TypeId,
    ) -> Self {
        Self::ApplicationArgumentTypeMismatch {
            source,
            tree_index,
            argument_index,
            actual,
            expected,
            actual_description: type_description(store, actual),
            expected_description: type_description(store, expected),
        }
    }
}

pub(super) fn type_description(store: &SemanticStore, ty: TypeId) -> Box<str> {
    describe(store, ty, &mut 32).into_boxed_str()
}

// A single node budget bounds both nested and wide types, including cyclic arena graphs.
fn describe(store: &SemanticStore, ty: TypeId, remaining: &mut usize) -> String {
    if *remaining == 0 {
        return "…".into();
    }
    *remaining -= 1;
    let symbol_name = |id: SymbolId| {
        if store.symbols.contains(id) {
            store.names.try_resolve(store.symbols.get(id).name.text())
        } else {
            None
        }
        .unwrap_or("<unknown symbol>")
    };
    let Some(ty) = store.types.try_get(ty) else {
        return "<unknown type>".into();
    };
    match ty {
        Type::TypeRef {
            target: TypeRefTarget::Symbol(id),
            ..
        } => symbol_name(*id).into(),
        Type::TypeRef {
            target: TypeRefTarget::Name(name),
            ..
        } => store
            .names
            .try_resolve(name.as_name().text())
            .unwrap_or("<unknown type>")
            .into(),
        Type::TermRef { target, .. } => {
            let name = match target {
                TermRefTarget::Symbol(id) => symbol_name(*id),
                TermRefTarget::Name(name) => store
                    .names
                    .try_resolve(name.as_name().text())
                    .unwrap_or("<unknown term>"),
            };
            format!("{name}.type")
        }
        Type::ThisType { class } => format!("{}.this.type", symbol_name(*class)),
        Type::Applied { tycon, args } => {
            let mut label = describe(store, *tycon, remaining);
            label.push('[');
            for (i, arg) in args.iter().enumerate() {
                if i != 0 {
                    label.push_str(", ");
                }
                if *remaining == 0 {
                    label.push('…');
                    break;
                }
                label.push_str(&describe(store, *arg, remaining));
            }
            label.push(']');
            label
        }
        Type::And { left, right } | Type::Or { left, right } => {
            let operator = if matches!(ty, Type::And { .. }) {
                "&"
            } else {
                "|"
            };
            format!(
                "({} {operator} {})",
                describe(store, *left, remaining),
                describe(store, *right, remaining)
            )
        }
        Type::JavaArray { element } => format!("Array[{}]", describe(store, *element, remaining)),
        Type::ByName { result } => format!("=> {}", describe(store, *result, remaining)),
        Type::Repeated { element } => format!("{}*", describe(store, *element, remaining)),
        Type::ClassInfo(info) => symbol_name(info.class).into(),
        Type::Constant(_) => "<literal type>".into(),
        Type::Method(_) => "<method type>".into(),
        Type::Poly(_) => "<polymorphic type>".into(),
        Type::TypeLambda(_) => "<type lambda>".into(),
        Type::ParamRef { .. } => "<parameter reference>".into(),
        Type::Refined { .. } => "<refined type>".into(),
        Type::Match(_) | Type::MatchCase { .. } => "<match type>".into(),
        Type::Recursive { .. } | Type::RecThis { .. } => "<recursive type>".into(),
        Type::Bounds { .. } => "<type bounds>".into(),
        Type::Flexible { .. } => "<flexible type>".into(),
        Type::Annotated { .. } => "<annotated type>".into(),
        Type::AliasingBounds { .. } => "<type alias>".into(),
        Type::Wildcard { .. } => "?".into(),
        Type::SuperType { .. } => "<super type>".into(),
        Type::NoType | Type::NoPrefix | Type::Error(_) => "<unknown type>".into(),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn parameter_mode_deferrals_keep_distinct_codes_outside_call_error_identity() {
        let mut store = SemanticStore::new();
        let defs = Definitions::bootstrap(&mut store);
        let source = SourceId::from_index(7);
        for (error, code) in [
            (
                TyperError::VarargsApplicationParameterDeferred {
                    source,
                    tree_index: 1,
                    parameter_index: 0,
                },
                "typer.varargs_application_parameter_deferred",
            ),
            (
                TyperError::VarargsParameterReferenceDeferred {
                    source,
                    tree_index: 2,
                    symbol: defs.object_class,
                },
                "typer.varargs_parameter_reference_deferred",
            ),
            (
                TyperError::UnsupportedPolymorphicApplicationShape {
                    source,
                    tree_index: 3,
                    binder: defs.int,
                },
                "typer.unsupported_polymorphic_application_shape",
            ),
        ] {
            assert_eq!(error.diagnostic_code(), Some(code));
            assert_eq!(error.call_error_code(), None);
        }
    }

    #[test]
    fn unsupported_type_argument_bounds_have_distinct_codes_and_preserve_the_cause() {
        let mut store = dotty_core::SemanticStore::new();
        let defs = dotty_core::Definitions::bootstrap(&mut store);
        let cause = || {
            Box::new(crate::TypeRelationError::UnsupportedType {
                found: defs.int,
                expected: defs.boolean,
            })
        };
        let explicit = super::TyperError::ExplicitTypeArgumentBoundCheckUnsupported {
            source: dotty_core::SourceId::from_index(7),
            tree_index: 2,
            parameter_index: 0,
            argument: defs.int,
            bound: defs.boolean,
            error: cause(),
        };
        let constructor = super::TyperError::ConstructorTypeArgumentBoundCheckUnsupported {
            source: dotty_core::SourceId::from_index(7),
            tree_index: 3,
            parameter_index: 0,
            constructor: defs.object_class,
            argument: defs.int,
            bound: defs.boolean,
            error: cause(),
        };
        assert_eq!(
            explicit.diagnostic_code(),
            Some("typer.explicit_type_argument_bound_check_unsupported")
        );
        assert_eq!(
            constructor.diagnostic_code(),
            Some("typer.constructor_type_argument_bound_check_unsupported")
        );
        assert_eq!(explicit.call_error_code(), None);
        assert_eq!(constructor.call_error_code(), None);
    }

    #[test]
    fn unsupported_conformance_has_its_own_code_without_becoming_a_mismatch() {
        let mut store = dotty_core::SemanticStore::new();
        let defs = dotty_core::Definitions::bootstrap(&mut store);
        let error = super::TyperError::ExpectedExpressionConformanceUnsupported {
            source: dotty_core::SourceId::from_index(7),
            tree_index: 0,
            actual: defs.int,
            expected: defs.boolean,
            error: Box::new(crate::TypeRelationError::UnsupportedType {
                found: defs.int,
                expected: defs.boolean,
            }),
        };
        assert_eq!(
            error.diagnostic_code(),
            Some("typer.expected_expression_conformance_unsupported")
        );
        assert_eq!(error.call_error_code(), None);
    }

    use super::*;
    use dotty_core::Definitions;

    #[test]
    fn call_error_codes_identify_categories_independently_of_payload() {
        let mut store = SemanticStore::new();
        let defs = Definitions::bootstrap(&mut store);
        for index in [0, 3] {
            let source = SourceId::from_index(index);
            let arity = TyperError::ApplicationArityMismatch {
                source,
                tree_index: index,
                expected: index as usize,
                actual: 1,
            };
            let mismatch = TyperError::argument_type_mismatch(
                &store,
                source,
                index,
                index as usize,
                defs.boolean,
                defs.int,
            );
            assert_eq!(
                arity.call_error_code(),
                Some("typer.application_arity_mismatch")
            );
            assert_eq!(
                mismatch.call_error_code(),
                Some("typer.application_argument_type_mismatch")
            );
            assert_eq!(
                TyperError::UsingApplicationDeferred {
                    source,
                    tree_index: index
                }
                .call_error_code(),
                None
            );
        }
    }

    #[test]
    fn descriptions_abbreviate_wide_applications_at_the_node_limit() {
        let mut store = SemanticStore::new();
        let defs = Definitions::bootstrap(&mut store);
        let args = store.types.alloc(Type::Applied {
            tycon: defs.object_type,
            args: vec![defs.int, defs.boolean, defs.char],
        });
        assert_eq!(describe(&store, args, &mut 3), "Object[Int, …]");
    }

    #[test]
    fn both_descriptions_survive_reuse_of_rolled_back_type_slots() {
        let mut store = SemanticStore::new();
        let defs = Definitions::bootstrap(&mut store);
        let before = store.checkpoint();
        let actual = store.types.alloc(Type::JavaArray { element: defs.int });
        let expected = store.types.alloc(Type::JavaArray {
            element: defs.boolean,
        });
        let error = TyperError::argument_type_mismatch(
            &store,
            SourceId::from_index(0),
            3,
            0,
            actual,
            expected,
        );
        store.rollback_to(before);
        assert_eq!(store.types.alloc(Type::NoType), actual);
        assert_eq!(store.types.alloc(Type::NoPrefix), expected);
        drop(store);
        let TyperError::ApplicationArgumentTypeMismatch {
            actual_description,
            expected_description,
            ..
        } = error
        else {
            unreachable!()
        };
        assert_eq!(&*actual_description, "Array[Int]");
        assert_eq!(&*expected_description, "Array[Boolean]");
    }
}
