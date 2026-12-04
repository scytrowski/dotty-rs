//! Owned type evidence and optional short descriptions for diagnostics.
use super::{
    SemanticStore, SourceId, SymbolId, TermRefTarget, Type, TypeId, TypeRefTarget, TyperError,
};

/// Owned type evidence retained at the point of a failed comparison.
/// Each side uses the same bounded [`dotty_core::SourceType`] projection as
/// source queries. A projection error describes unavailable/unsupported evidence,
/// not a different typing failure, and does not erase the other side.
/// Names and literal values remain readable after rollback and arena release.
/// IDs still belong only to the original session; discarded slots may be reused.
/// [`TypeComparisonTypes`] is an outcome-neutral alias for this same type.
/// Inspect the enclosing error: retained evidence alone does not establish a
/// mismatch, and an indecisive relation retains its original typed cause.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeMismatchTypes {
    /// Complete observed type view, or the typed reason it could not be copied.
    pub actual: Result<dotty_core::SourceType, dotty_core::SourceTypeError>,
    /// Complete required type view, or the typed reason it could not be copied.
    pub expected: Result<dotty_core::SourceType, dotty_core::SourceTypeError>,
}

/// Outcome-neutral name for the existing owned actual/expected type evidence.
///
/// This is the same Rust type as [`TypeMismatchTypes`], not a second projection
/// or allocation. The enclosing error ADT determines whether the relation proved
/// a mismatch or could not decide it. Each side independently retains a supported
/// owned view or a typed projection failure; neither proves conformance.
/// Copied data survives rollback and session release, while IDs remain bound to
/// their original session and discarded slots may be reused.
///
/// ```
/// use dotty_core::{Constant, SemanticStore, SourceLiteral, SourceTypeKind, Type};
/// use dotty_typer::{TypeComparisonTypes, TypeMismatchTypes};
/// let mut store = SemanticStore::new();
/// let actual = store.types.alloc(Type::Constant(Constant::Int(2)));
/// let expected = store.types.alloc(Type::Constant(Constant::Int(1)));
/// let evidence = TypeComparisonTypes::capture(&store, actual, expected);
/// let same: &TypeMismatchTypes = &evidence;
/// assert!(std::ptr::eq(same, &evidence));
/// drop(store);
/// assert_eq!(evidence.actual.unwrap().kind, SourceTypeKind::Literal(SourceLiteral::Int(2)));
/// ```
pub type TypeComparisonTypes = TypeMismatchTypes;

impl TypeMismatchTypes {
    /// Captures both types read-only before their enclosing attempt rolls back.
    /// Each side independently uses `SourceType::capture`'s 64-level/256-node
    /// limits. Existing names are copied without symbol resolution or semantic
    /// allocation. There is no type normalization, inference or conformance check.
    /// Supply same-session IDs; same-slot foreign IDs cannot be authenticated.
    ///
    /// The copied values survive reuse of a discarded type slot:
    ///
    /// ```
    /// use dotty_core::{Constant, SemanticStore, SourceLiteral, SourceTypeKind, Type};
    /// use dotty_typer::TypeMismatchTypes;
    ///
    /// let mut store = SemanticStore::new();
    /// let expected = store.types.alloc(Type::Constant(Constant::Int(1)));
    /// let checkpoint = store.checkpoint();
    /// let actual = store.types.alloc(Type::Constant(Constant::Int(2)));
    /// let types = TypeMismatchTypes::capture(&store, actual, expected);
    /// store.rollback_to(checkpoint);
    /// let reused = store.types.alloc(Type::Constant(Constant::Boolean(false)));
    /// assert_eq!(reused, actual); // An old ID cannot recover the observed value.
    /// drop(store);
    /// assert_eq!(types.actual.unwrap().kind, SourceTypeKind::Literal(SourceLiteral::Int(2)));
    /// assert_eq!(types.expected.unwrap().kind, SourceTypeKind::Literal(SourceLiteral::Int(1)));
    /// ```
    pub fn capture(store: &SemanticStore, actual: TypeId, expected: TypeId) -> Self {
        Self {
            actual: dotty_core::SourceType::capture(store, actual),
            expected: dotty_core::SourceType::capture(store, expected),
        }
    }
}

impl TyperError {
    /// Borrows retained evidence for direct argument, expected-expression, or
    /// if/while condition, explicit-return or local-initializer mismatches.
    /// No arena access, formatting or allocation occurs. An overload
    /// failure has no unique comparison: inspect its candidates and call
    /// [`super::OverloadRejection::mismatched_types`] instead. Other variants
    /// return `None`; projection errors inside the pair remain observable.
    pub fn mismatched_types(&self) -> Option<&TypeMismatchTypes> {
        match self {
            Self::ApplicationArgumentTypeMismatch { types, .. }
            | Self::ExpectedExpressionTypeMismatch { types, .. }
            | Self::IfConditionTypeMismatch { types, .. }
            | Self::WhileConditionTypeMismatch { types, .. }
            | Self::ReturnExpressionTypeMismatch { types, .. }
            | Self::LocalValueTypeMismatch { types, .. } => Some(types),
            _ => None,
        }
    }

    /// Borrows retained actual/expected types without classifying the outcome.
    /// Includes every proven mismatch supported by [`Self::mismatched_types`]
    /// and indecisive argument, expected-expression, if/while condition, return
    /// and local-initializer comparisons. Inspect the error variant and its
    /// typed relation cause; an owned
    /// view is not proof of a mismatch or conformance. Other variants return
    /// `None`. No store access, allocation, formatting or retry occurs.
    pub fn compared_types(&self) -> Option<&TypeComparisonTypes> {
        match self {
            Self::ApplicationArgumentConformanceUnsupported { types, .. }
            | Self::ExpectedExpressionConformanceUnsupported { types, .. }
            | Self::IfConditionConformanceUnsupported { types, .. }
            | Self::WhileConditionConformanceUnsupported { types, .. }
            | Self::ReturnExpressionConformanceUnsupported { types, .. }
            | Self::LocalValueConformanceUnsupported { types, .. } => Some(types),
            _ => self.mismatched_types(),
        }
    }

    /// Stable category for supported source diagnostics. Covers unresolved type
    /// and term names, expression/condition/return/local-initializer mismatches
    /// or indecisive argument/expression/condition/return/local-initializer conformance,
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
            Self::IfConditionTypeMismatch { .. } => Some("typer.if_condition_type_mismatch"),
            Self::WhileConditionTypeMismatch { .. } => Some("typer.while_condition_type_mismatch"),
            Self::ReturnExpressionTypeMismatch { .. } => {
                Some("typer.return_expression_type_mismatch")
            }
            Self::LocalValueTypeMismatch { .. } => Some("typer.local_value_type_mismatch"),
            Self::ExpectedExpressionConformanceUnsupported { .. } => {
                Some("typer.expected_expression_conformance_unsupported")
            }
            Self::ApplicationArgumentConformanceUnsupported { .. } => {
                Some("typer.application_argument_conformance_unsupported")
            }
            Self::IfConditionConformanceUnsupported { .. } => {
                Some("typer.if_condition_conformance_unsupported")
            }
            Self::WhileConditionConformanceUnsupported { .. } => {
                Some("typer.while_condition_conformance_unsupported")
            }
            Self::ReturnExpressionConformanceUnsupported { .. } => {
                Some("typer.return_expression_conformance_unsupported")
            }
            Self::LocalValueConformanceUnsupported { .. } => {
                Some("typer.local_value_conformance_unsupported")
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

    pub(super) fn expected_type_mismatch(
        store: &SemanticStore,
        source: SourceId,
        tree_index: u32,
        actual: TypeId,
        expected: TypeId,
    ) -> Self {
        Self::ExpectedExpressionTypeMismatch {
            source,
            tree_index,
            actual,
            expected,
            types: Box::new(TypeMismatchTypes::capture(store, actual, expected)),
        }
    }

    pub(super) fn expected_conformance_unsupported(
        store: &SemanticStore,
        source: SourceId,
        tree_index: u32,
        actual: TypeId,
        expected: TypeId,
        error: super::TypeRelationError,
    ) -> Self {
        Self::ExpectedExpressionConformanceUnsupported {
            source,
            tree_index,
            actual,
            expected,
            error: Box::new(error),
            types: Box::new(TypeComparisonTypes::capture(store, actual, expected)),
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
            types: Box::new(TypeMismatchTypes::capture(store, actual, expected)),
        }
    }
}

impl super::OverloadRejection {
    /// Borrows this candidate's comparison when its argument was proven not to
    /// conform. This shares the existing pair with [`Self::mismatched_types`];
    /// no indecisive relation evidence is invented for unsupported, arity, name
    /// or bounds rejections, which return `None`. No store access or allocation occurs.
    pub fn compared_types(&self) -> Option<&TypeComparisonTypes> {
        self.mismatched_types()
    }

    /// Borrows this candidate's retained argument comparison without consulting
    /// arenas. Arity, name, bounds and other rejections have no pair and return
    /// `None`. Candidate identity and written/formal ordinals stay on the rejection.
    pub fn mismatched_types(&self) -> Option<&TypeMismatchTypes> {
        match self {
            Self::ArgumentNonConformance { types, .. } => Some(types),
            _ => None,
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
    fn argument_evidence_survives_rollback_slot_reuse_and_store_release() {
        use dotty_core::{Constant, SourceLiteral, SourceTypeKind};
        let error = {
            let mut store = SemanticStore::new();
            let _defs = Definitions::bootstrap(&mut store);
            let expected = store.types.alloc(Type::Constant(Constant::Int(1)));
            let checkpoint = store.checkpoint();
            let actual = store.types.alloc(Type::Constant(Constant::Int(2)));
            let before = store.checkpoint();
            let error = TyperError::argument_type_mismatch(
                &store,
                SourceId::from_index(7),
                3,
                0,
                actual,
                expected,
            );
            assert_eq!(store.checkpoint(), before);
            store.rollback_to(checkpoint);
            assert_eq!(
                store.types.alloc(Type::Constant(Constant::Boolean(false))),
                actual
            );
            error
        };
        let TyperError::ApplicationArgumentTypeMismatch {
            types,
            argument_index: 0,
            ..
        } = error
        else {
            panic!()
        };
        assert_eq!(
            types.actual.unwrap().kind,
            SourceTypeKind::Literal(SourceLiteral::Int(2))
        );
        assert_eq!(
            types.expected.unwrap().kind,
            SourceTypeKind::Literal(SourceLiteral::Int(1))
        );
    }

    #[test]
    fn evidence_keeps_decoded_strings_and_independent_typed_projection_errors() {
        use dotty_core::{Constant, SourceLiteral, SourceTypeError, SourceTypeKind};
        let (owned, partial, unsupported) = {
            let mut store = SemanticStore::new();
            let defs = Definitions::bootstrap(&mut store);
            let name = store.names.intern("Café\n😀");
            let literal = store.types.alloc(Type::Constant(Constant::String(name)));
            let unsupported = store.types.alloc(Type::JavaArray { element: defs.int });
            (
                super::TypeMismatchTypes::capture(&store, literal, defs.int),
                super::TypeMismatchTypes::capture(&store, unsupported, literal),
                unsupported,
            )
        };
        assert_eq!(
            owned.actual.unwrap().kind,
            SourceTypeKind::Literal(SourceLiteral::String("Café\n😀".into()))
        );
        assert_eq!(
            owned.expected.unwrap().as_named().unwrap().name.as_ref(),
            "Int"
        );
        assert_eq!(
            partial.actual,
            Err(SourceTypeError::Unsupported(unsupported))
        );
        assert!(partial.expected.is_ok());
    }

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
            types: Box::new(TypeComparisonTypes::capture(&store, defs.int, defs.boolean)),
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
