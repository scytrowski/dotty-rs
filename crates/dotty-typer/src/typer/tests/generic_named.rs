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

#[test]
fn generic_named_overloads_select_by_each_candidates_labels_and_retain_types() {
    for (suffix, origin) in [
        ("[Int]", dotty_core::TypeArgumentOrigin::Explicit),
        ("", dotty_core::TypeArgumentOrigin::Inferred),
    ] {
        let text = format!(
            "class C {{ def pick[T](value: T, left: Int, flag: Boolean, last: Int): T = value; def pick[T](value: T, left: Int, count: Int, last: Int): T = value; def run(): Int = pick{suffix}(last = 2, flag = true, left = 1, value = 7) }}"
        );
        let (parsed, mut store, packages, defs, index, source) = parse_and_name(&text);
        let (run, rhs) = method_definition_and_rhs(&parsed, &store, &index, source, "run");
        let expected = method_symbol(&parsed, &store, &index, source, "pick");
        let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
        let ctx = typer.expression_context_for(run).unwrap();
        let root = typer.type_expression(rhs, ctx).unwrap();
        assert_eq!(typer.typed_ast().get(root).ty, defs.int);
        let binding = typer.source_typed_index().named_call(root).unwrap();
        assert_eq!(&*binding.written_to_formal, &[3, 2, 1, 0]);
        let inst = typer
            .source_typed_index()
            .method_instantiation(binding.function)
            .unwrap();
        assert_eq!(inst.origin, origin);
        assert_eq!(&*inst.arguments, &[defs.int]);
        assert!(
            matches!(typer.store().types.get(typer.typed_ast().get(inst.function).ty),Type::TermRef {target:TermRefTarget::Symbol(method),..} if *method==expected)
        );
    }
}

#[test]
fn named_generic_overload_rejections_keep_written_and_formal_positions() {
    for suffix in ["[Int]", ""] {
        let text = format!(
            "class C {{ def pick[T](value: T, flag: Boolean): T = value; def pick[T](value: T, flag: Int): T = value; def run(): Any = pick{suffix}(flag = (), value = 7) }}"
        );
        let (parsed, mut store, packages, defs, index, source) = parse_and_name(&text);
        let (run, rhs) = method_definition_and_rhs(&parsed, &store, &index, source, "run");
        let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
        let ctx = typer.expression_context_for(run).unwrap();
        let Err(TyperError::OverloadApplicationNoApplicable { candidates, .. }) =
            typer.type_expression(rhs, ctx)
        else {
            panic!()
        };
        assert_eq!(candidates.len(), 2);
        assert!(candidates.iter().all(|(_, r)| matches!(
            r,
            OverloadRejection::ArgumentNonConformance {
                argument_index: 0,
                parameter_index: 1,
                ..
            }
        )));
        assert!(typer.source_typed_index().get(source, rhs).is_none());
    }
}

#[test]
fn a_missing_ordinary_named_operand_does_not_trigger_contextual_inference() {
    let (parsed, mut store, packages, defs, index, source) = parse_and_name(
        "class C { def id[T](first: T, last: Int): T = first; def run(using n: Int): Any = id(last = 4) }",
    );
    let (run, rhs) = method_definition_and_rhs(&parsed, &store, &index, source, "run");
    let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
    let ctx = typer.expression_context_for(run).unwrap();
    assert!(matches!(
        typer.type_expression(rhs, ctx),
        Err(TyperError::ApplicationArityMismatch {
            expected: 2,
            actual: 1,
            ..
        })
    ));
}

#[test]
fn reordered_generic_named_operands_are_lifted_once_in_written_order() {
    for suffix in ["[Int]", ""] {
        let text = format!(
            "class C {{ def next(n: Int): Int = n; def id[T](first: T, last: Int): T = first; def run(): Int = id{suffix}(last = next(4), first = next(9)) }}"
        );
        let (parsed, mut store, packages, defs, index, source) = parse_and_name(&text);
        let (run, rhs) = method_definition_and_rhs(&parsed, &store, &index, source, "run");
        let next = method_symbol(&parsed, &store, &index, source, "next");
        let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
        let ctx = typer.expression_context_for(run).unwrap();
        let root = typer.type_expression(rhs, ctx).unwrap();
        let TreeKind::Block(block) = &typer.typed_ast().get(root).kind else {
            panic!()
        };
        assert_eq!(block.stats.len(), 2);
        for (&stat, expected) in block.stats.iter().zip([4, 9]) {
            let TreeKind::ValDef(value) = &typer.typed_ast().get(stat).kind else {
                panic!()
            };
            let TreeKind::Apply(call) = &typer.typed_ast().get(value.rhs.unwrap()).kind else {
                panic!()
            };
            assert!(
                matches!(typer.store().types.get(typer.typed_ast().get(call.function).ty),Type::TermRef {target:TermRefTarget::Symbol(method),..} if *method==next)
            );
            assert!(
                matches!(typer.typed_ast().get(call.args[0]).kind,TreeKind::Literal(dotty_core::ast::Literal {value:dotty_core::Constant::Int(n)}) if n==expected)
            );
        }
        let TreeKind::Apply(call) = &typer.typed_ast().get(block.expr).kind else {
            panic!()
        };
        assert_eq!(call.args.len(), 2);
        let symbols = block
            .stats
            .iter()
            .map(|&tree| {
                typer
                    .source_typed_index()
                    .synthetic_definition_symbol(tree)
                    .unwrap()
            })
            .collect::<Vec<_>>();
        assert!(
            matches!(typer.store().types.get(typer.typed_ast().get(call.args[0]).ty),Type::TermRef {target:TermRefTarget::Symbol(symbol),..} if *symbol==symbols[1])
        );
        assert!(
            matches!(typer.store().types.get(typer.typed_ast().get(call.args[1]).ty),Type::TermRef {target:TermRefTarget::Symbol(symbol),..} if *symbol==symbols[0])
        );
    }
}
