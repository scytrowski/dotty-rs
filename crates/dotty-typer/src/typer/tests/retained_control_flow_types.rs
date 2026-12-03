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
