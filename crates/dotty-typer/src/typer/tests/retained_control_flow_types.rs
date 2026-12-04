use super::*;
use dotty_core::{SourceType, SourceTypeKind};

fn failed_expression(text: &str) -> (TyperError, Definitions) {
    let (parsed, mut store, packages, defs, index, source) = parse_and_name(text);
    let (method, rhs) = method_definition_and_rhs(&parsed, &store, &index, source, "bad");
    let error = {
        let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
        typer.complete_symbol(method).unwrap();
        let context = typer.expression_context_for(method).unwrap();
        let before = typer.store().checkpoint();
        let first = typer.type_expression(rhs, context).unwrap_err();
        assert_eq!(typer.store().checkpoint(), before);
        assert!(typer.typed_ast().iter().next().is_none());
        assert!(typer.source_typed_index().get(source, rhs).is_none());
        let retry = typer.type_expression(rhs, context).unwrap_err();
        assert_eq!(format!("{first:?}"), format!("{retry:?}"));
        assert_eq!(typer.store().checkpoint(), before);
        first
    };
    // Reuse a transient compared type's slot before releasing the entire session.
    if let Some(types) = error.mismatched_types()
        && let Ok(actual) = &types.actual
        && !store.types.contains(actual.ty)
    {
        let mut reused = false;
        for _ in 0..32 {
            let slot = store
                .types
                .alloc(Type::Constant(dotty_core::Constant::Char(0x61)));
            if slot == actual.ty {
                reused = true;
                break;
            }
        }
        assert!(reused, "small expression's discarded slot must be reused");
        assert!(matches!(store.types.get(actual.ty), Type::Constant(_)));
    }
    (error, defs)
}

fn named(ty: &SourceType, expected: TypeId, name: &str) {
    let leaf = ty.as_named().unwrap();
    assert_eq!(leaf.ty, expected);
    assert_eq!(leaf.name.as_ref(), name);
}

#[test]
fn condition_comparisons_survive_specialization_rollback_and_session_release() {
    for (text, is_loop) in [
        ("def bad(): Int = if 1 then 1 else 2", false),
        ("def bad(): Unit = while 1 do ()", true),
    ] {
        let (error, defs) = failed_expression(text);
        assert!(matches!(error, TyperError::IfConditionTypeMismatch { .. }) != is_loop);
        assert!(matches!(error, TyperError::WhileConditionTypeMismatch { .. }) == is_loop);
        let types = error
            .mismatched_types()
            .expect("retained condition comparison");
        named(types.actual.as_ref().unwrap(), defs.int, "Int");
        named(types.expected.as_ref().unwrap(), defs.boolean, "Boolean");
    }
}

#[test]
fn transient_union_condition_keeps_its_original_children_after_type_slot_reuse() {
    for text in [
        "def bad(flag: Boolean): Int = if (if flag then 1 else false) then 1 else 2",
        "def bad(flag: Boolean): Unit = while (if flag then 1 else false) do ()",
    ] {
        let (error, defs) = failed_expression(text);
        let types = error.mismatched_types().expect("retained union comparison");
        let SourceTypeKind::Union { left, right } = &types.actual.as_ref().unwrap().kind else {
            panic!("{types:?}")
        };
        named(left, defs.int, "Int");
        named(right, defs.boolean, "Boolean");
        named(types.expected.as_ref().unwrap(), defs.boolean, "Boolean");
    }
}

#[test]
fn explicit_and_bare_returns_keep_the_compared_values_after_rollback() {
    for (text, actual) in [
        ("def bad(): Int = return false", "Boolean"),
        ("def bad(): Int = return", "Unit"),
    ] {
        let (error, defs) = failed_expression(text);
        assert!(matches!(
            error,
            TyperError::ReturnExpressionTypeMismatch { .. }
        ));
        let types = error
            .mismatched_types()
            .expect("retained return comparison");
        named(
            types.actual.as_ref().unwrap(),
            if actual == "Unit" {
                defs.unit
            } else {
                defs.boolean
            },
            actual,
        );
        named(types.expected.as_ref().unwrap(), defs.int, "Int");
    }
    let (error, _) = failed_expression("def bad(): 1 = return 2");
    let types = error.mismatched_types().unwrap();
    assert_eq!(
        types.actual.as_ref().unwrap().kind,
        SourceTypeKind::Literal(dotty_core::SourceLiteral::Int(2))
    );
    assert_eq!(
        types.expected.as_ref().unwrap().kind,
        SourceTypeKind::Literal(dotty_core::SourceLiteral::Int(1))
    );
}

#[test]
fn unsupported_polymorphic_return_relation_stays_distinct_from_a_proven_mismatch() {
    let (error, _) = failed_expression("class T; def bad[T](value: T): Int = return value");
    assert!(error.mismatched_types().is_none());
    assert!(
        matches!(
            error,
            TyperError::ReturnExpressionConformanceUnsupported { .. }
        ),
        "{error:?}"
    );
}

#[test]
fn local_val_and_var_keep_literal_initializers_and_annotations_after_both_slots_are_discarded() {
    for keyword in ["val", "var"] {
        let (error, _) =
            failed_expression(&format!("def bad(): Int = {{ {keyword} n: 1 = 2; 7 }}"));
        assert!(matches!(error, TyperError::LocalValueTypeMismatch { .. }));
        let types = error.mismatched_types().expect("retained local comparison");
        assert_eq!(
            types.actual.as_ref().unwrap().kind,
            SourceTypeKind::Literal(dotty_core::SourceLiteral::Int(2))
        );
        assert_eq!(
            types.expected.as_ref().unwrap().kind,
            SourceTypeKind::Literal(dotty_core::SourceLiteral::Int(1))
        );
    }
}

#[test]
fn local_applied_comparison_keeps_both_ordered_literal_arguments_and_one_constructor() {
    let (error, _) = failed_expression(
        "class Box[T]; def bad(value: Box[2]): Int = { val n: Box[1] = value; 7 }",
    );
    let types = error
        .mismatched_types()
        .expect("retained applied local comparison");
    let mut constructors = Vec::new();
    for (view, value) in [(&types.actual, 2), (&types.expected, 1)] {
        let SourceTypeKind::Applied {
            constructor,
            arguments,
        } = &view.as_ref().unwrap().kind
        else {
            panic!("{view:?}")
        };
        let named = constructor.as_named().unwrap();
        assert_eq!(named.name.as_ref(), "Box");
        constructors.push(named.symbol);
        assert_eq!(arguments.len(), 1);
        assert_eq!(
            arguments[0].kind,
            SourceTypeKind::Literal(dotty_core::SourceLiteral::Int(value))
        );
    }
    assert_eq!(constructors[0], constructors[1]);
}

#[test]
fn unsupported_condition_and_local_relations_keep_distinct_codes_and_comparison_evidence() {
    for (text, category) in [
        ("def bad[T](value: T): Int = if value then 1 else 0", "if"),
        ("def bad[T](value: T): Unit = while value do ()", "while"),
        (
            "def bad[T](value: T): Int = { val n: Int = value; 7 }",
            "local",
        ),
    ] {
        let (error, _) = failed_expression(text);
        assert!(error.mismatched_types().is_none());
        let relation = match (&error, category) {
            (TyperError::IfConditionConformanceUnsupported { error, .. }, "if")
            | (TyperError::WhileConditionConformanceUnsupported { error, .. }, "while")
            | (TyperError::LocalValueConformanceUnsupported { error, .. }, "local") => error,
            _ => panic!("{error:?}"),
        };
        assert!(
            matches!(
                **relation,
                TypeRelationError::NonClassLikeSymbol {
                    kind: SymbolKind::TypeParameter,
                    ..
                }
            ),
            "{category}: {error:?}"
        );
        assert!(error.compared_types().is_some());
        let code = match category {
            "if" => "typer.if_condition_conformance_unsupported",
            "while" => "typer.while_condition_conformance_unsupported",
            "local" => "typer.local_value_conformance_unsupported",
            _ => unreachable!(),
        };
        assert_eq!(error.diagnostic_code(), Some(code));
    }
}
