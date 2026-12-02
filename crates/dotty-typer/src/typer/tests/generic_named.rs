use super::*;

#[test]
fn a_single_explicit_generic_named_call_retains_the_original_callee_and_permutation() {
    let (parsed, mut store, packages, defs, index, source) = parse_and_name(
        "class C { def id[T](first: T, last: Int): T = first; def run(): Int = id[Int](last = 4, first = 9) }",
    );
    let (run, rhs) = method_definition_and_rhs(&parsed, &store, &index, source, "run");
    let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
    let ctx = typer.expression_context_for(run).unwrap();
    let root = typer.type_expression(rhs, ctx).unwrap();
    assert_eq!(typer.typed_ast().get(root).ty, defs.int);
    let binding = typer.source_typed_index().named_call(root).unwrap();
    assert_eq!(&*binding.written_to_formal, &[1, 0]);
    let inst = typer
        .source_typed_index()
        .method_instantiation(binding.function)
        .unwrap();
    assert_eq!(inst.origin, dotty_core::TypeArgumentOrigin::Explicit);
    assert_eq!(&*inst.arguments, &[defs.int]);
    assert!(matches!(
        typer.typed_ast().get(binding.function).kind,
        TreeKind::TypeApply(_)
    ));
}

#[test]
fn explicit_generic_named_errors_remain_typed_and_restore_the_store() {
    for (expression, kind) in [
        ("id[Int](missing = 4, first = 9)", 0),
        ("id[Int](first = 4, first = 9)", 1),
        ("id[Int](last = 4, first = false)", 2),
    ] {
        let text = format!(
            "class C {{ def id[T](first: T, last: Int): T = first; def run(): Int = {expression} }}"
        );
        let (parsed, mut store, packages, defs, index, source) = parse_and_name(&text);
        let (run, rhs) = method_definition_and_rhs(&parsed, &store, &index, source, "run");
        let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
        let ctx = typer.expression_context_for(run).unwrap();
        let method = method_symbol(&parsed, typer.store(), &index, source, "id");
        typer.complete_symbol(method).unwrap();
        let before = typer.store().checkpoint();
        let error = typer.type_expression(rhs, ctx).unwrap_err();
        match kind {
            0 => assert!(matches!(error, TyperError::UnknownNamedArgument { .. })),
            1 => assert!(matches!(error, TyperError::DuplicateNamedArgument { .. })),
            2 => assert!(matches!(
                error,
                TyperError::ApplicationArgumentTypeMismatch {
                    argument_index: 1,
                    ..
                }
            )),
            _ => unreachable!(),
        };
        assert_eq!(typer.store().checkpoint(), before);
        assert!(typer.source_typed_index().get(source, rhs).is_none());
    }
}

#[test]
fn a_single_named_generic_method_infers_from_formal_slots_instead_of_written_order() {
    for (value, expected) in [("true", true), ("9", false)] {
        let text = format!(
            "class C {{ def id[T](first: T, last: Int): T = first; def run(): Any = id(last = 4, first = {value}) }}"
        );
        let (parsed, mut store, packages, defs, index, source) = parse_and_name(&text);
        let (run, rhs) = method_definition_and_rhs(&parsed, &store, &index, source, "run");
        let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
        let ctx = typer.expression_context_for(run).unwrap();
        let root = typer.type_expression(rhs, ctx).unwrap();
        let ty = if expected { defs.boolean } else { defs.int };
        assert_eq!(typer.typed_ast().get(root).ty, ty);
        let binding = typer.source_typed_index().named_call(root).unwrap();
        assert_eq!(&*binding.written_to_formal, &[1, 0]);
        let inst = typer
            .source_typed_index()
            .method_instantiation(binding.function)
            .unwrap();
        assert_eq!(inst.origin, dotty_core::TypeArgumentOrigin::Inferred);
        assert_eq!(&*inst.arguments, &[ty]);
    }
}

#[test]
fn inferred_named_type_arguments_still_enforce_bounds_and_rollback() {
    let (parsed, mut store, packages, defs, index, source) = parse_and_name(
        "class C { def id[T <: Int](first: T, last: Int): T = first; def run(): Any = id(last = 4, first = true) }",
    );
    let (run, rhs) = method_definition_and_rhs(&parsed, &store, &index, source, "run");
    let method = method_symbol(&parsed, &store, &index, source, "id");
    let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
    let ctx = typer.expression_context_for(run).unwrap();
    typer.complete_symbol(method).unwrap();
    let before = typer.store().checkpoint();
    assert!(matches!(
        typer.type_expression(rhs, ctx),
        Err(TyperError::InferredTypeArgumentBoundViolation {
            parameter_index: 0,
            side: TypeArgumentBoundSide::Upper,
            ..
        })
    ));
    assert_eq!(typer.store().checkpoint(), before);
    assert!(typer.source_typed_index().get(source, rhs).is_none());
}
