use super::*;

#[test]
fn explicit_candidates_share_arguments_keep_binders_and_retain_typed_rejections() {
    let (parsed, mut store, packages, defs, index, source) = parse_and_name(
        "class C { def pick[T](x: T, a: Int, b: Boolean, c: Int): T = x; def pick[T](x: T, a: Int, b: Int, c: Int): T = x; def pick[A, B](x: A): A = x; def pick(x: Int): Int = x; def run(): Int = pick[Int](7, 1, true, 2) }",
    );
    let (run, rhs) = method_definition_and_rhs(&parsed, &store, &index, source, "run");
    let TreeKind::Apply(call) = &parsed.ast.get(rhs).kind else {
        panic!()
    };
    let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
    let ctx = typer.expression_context_for(run).unwrap();
    let candidates = typer
        .explicit_type_application_candidates(call.function, ctx)
        .unwrap();
    assert_eq!(candidates.len(), 4);
    assert_eq!(candidates.iter().filter(|c| c.callable.is_ok()).count(), 2);
    assert!(
        candidates
            .iter()
            .any(|c| c.callable == Err(OverloadRejection::NotPolymorphic))
    );
    assert!(candidates.iter().any(|c| c.callable
        == Err(OverloadRejection::TypeArgumentArityMismatch {
            expected: 2,
            actual: 1
        })));
    for candidate in &candidates {
        assert_eq!(&*candidate.arguments, &[defs.int]);
        if let Ok(ty) = candidate.callable {
            assert_ne!(ty, candidate.receiver_type);
            let Type::Method(method) = typer.store().types.get(ty) else {
                panic!()
            };
            assert_eq!(method.params[0].ty, defs.int);
            assert_eq!(method.result, defs.int);
        }
    }
    assert!(
        typer
            .source_typed_index()
            .get(source, call.function)
            .is_none()
    );
    assert!(typer.source_typed_index().get(source, rhs).is_none());
    for &arg in &call.args {
        assert!(typer.source_typed_index().get(source, arg).is_none());
    }
}

#[test]
fn explicit_candidates_check_bounds_independently_and_failures_restore_state() {
    let (parsed, mut store, packages, defs, index, source) = parse_and_name(
        "class C { def pick[T <: Int](x: T): T = x; def pick[T <: Boolean](x: T, y: Int): T = x; def run(): Boolean = pick[Boolean](true, 1); def bad(): Int = pick[Missing](7) }",
    );
    let (run, rhs) = method_definition_and_rhs(&parsed, &store, &index, source, "run");
    let (bad, bad_rhs) = method_definition_and_rhs(&parsed, &store, &index, source, "bad");
    let TreeKind::Apply(call) = &parsed.ast.get(rhs).kind else {
        panic!()
    };
    let TreeKind::Apply(bad_call) = &parsed.ast.get(bad_rhs).kind else {
        panic!()
    };
    let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
    let ctx = typer.expression_context_for(run).unwrap();
    let candidates = typer
        .explicit_type_application_candidates(call.function, ctx)
        .unwrap();
    assert_eq!(candidates.iter().filter(|c| c.callable.is_ok()).count(), 1);
    assert!(candidates.iter().any(|c| matches!(
        c.callable,
        Err(OverloadRejection::TypeArgumentBoundViolation {
            parameter_index: 0,
            side: TypeArgumentBoundSide::Upper
        })
    )));
    let bad_ctx = typer.expression_context_for(bad).unwrap();
    let before = typer.store().checkpoint();
    let mappings = format!("{:?}", typer.source_typed_index());
    assert!(matches!(
        typer.explicit_type_application_candidates(bad_call.function, bad_ctx),
        Err(TyperError::TypeNameNotFound { .. })
    ));
    assert_eq!(typer.store().checkpoint(), before);
    assert_eq!(format!("{:?}", typer.source_typed_index()), mappings);
    assert!(matches!(
        typer.explicit_type_application_candidates(rhs, ctx),
        Err(TyperError::UnsupportedExpression { .. })
    ));
    assert_eq!(typer.store().checkpoint(), before);
}

#[test]
fn explicit_candidates_use_receiver_adapted_poly_without_rewriting_declarations() {
    let (parsed, mut store, packages, defs, index, source) = parse_and_name(
        "class Box[R] { def pick[T](x: R, y: T, z: Boolean): T = y; def pick[T](x: R, y: T, z: Int): T = y }; class Use { def run(b: Box[Int]): Boolean = b.pick[Boolean](7, true, false) }",
    );
    let (run, rhs) = method_definition_and_rhs(&parsed, &store, &index, source, "run");
    let TreeKind::Apply(call) = &parsed.ast.get(rhs).kind else {
        panic!()
    };
    let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
    let ctx = typer.expression_context_for(run).unwrap();
    let candidates = typer
        .explicit_type_application_candidates(call.function, ctx)
        .unwrap();
    assert_eq!(candidates.len(), 2);
    for c in candidates {
        let SymbolInfo::Complete(original) = typer.store().symbols.info(c.method) else {
            panic!()
        };
        assert_ne!(*original, c.receiver_type);
        let Type::Method(method) = typer.store().types.get(c.callable.unwrap()) else {
            panic!()
        };
        assert_eq!(method.params[0].ty, defs.int);
        assert_eq!(method.params[1].ty, defs.boolean);
        assert_eq!(method.result, defs.boolean);
    }
}

#[test]
fn explicit_candidates_exclude_inaccessible_selected_methods() {
    let (parsed, mut store, packages, defs, index, source) = parse_and_name(
        "class C { private def pick[T](x: T): T = x; def pick[T](x: T, y: Int): T = x }; class Use { def run(c: C): Int = c.pick[Int](7, 1) }",
    );
    let (run, rhs) = method_definition_and_rhs(&parsed, &store, &index, source, "run");
    let TreeKind::Apply(call) = &parsed.ast.get(rhs).kind else {
        panic!()
    };
    let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
    let ctx = typer.expression_context_for(run).unwrap();
    let candidates = typer
        .explicit_type_application_candidates(call.function, ctx)
        .unwrap();
    assert_eq!(candidates.len(), 1);
    let Type::Method(method) = typer
        .store()
        .types
        .get(candidates[0].callable.clone().unwrap())
    else {
        panic!()
    };
    assert_eq!(method.params.len(), 2);
}

#[test]
fn checked_explicit_overloads_retain_the_selected_reference_and_exact_instantiation() {
    for (receiver, call) in [
        ("", "pick[Int](7, 1, true, 2)"),
        ("c: C", "c.pick[Int](7, 1, true, 2)"),
    ] {
        let text = format!(
            "class C {{ def pick[T](x: T, a: Int, b: Boolean, c: Int): T = x; def pick[T](x: T, a: Int, b: Int, c: Int): T = x; def run({receiver}): Int = {call} }}"
        );
        let (parsed, mut store, packages, defs, index, source) = parse_and_name(&text);
        let (run, rhs) = method_definition_and_rhs(&parsed, &store, &index, source, "run");
        let expected = method_symbol(&parsed, &store, &index, source, "pick");
        let TreeKind::Apply(call) = &parsed.ast.get(rhs).kind else {
            panic!()
        };
        let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
        let ctx = typer.expression_context_for(run).unwrap();
        let result = typer.type_expression(rhs, ctx).unwrap();
        assert_eq!(typer.typed_ast().get(result).ty, defs.int);
        let callee = typer
            .source_typed_index()
            .get(source, call.function)
            .unwrap();
        let evidence = typer
            .source_typed_index()
            .method_instantiation(callee)
            .unwrap();
        assert_eq!(evidence.origin, dotty_core::TypeArgumentOrigin::Explicit);
        assert_eq!(&*evidence.arguments, &[defs.int]);
        let Type::TermRef {
            target: TermRefTarget::Symbol(method),
            ..
        } = typer
            .store()
            .types
            .get(typer.typed_ast().get(evidence.function).ty)
        else {
            panic!()
        };
        assert_eq!(*method, expected);
        let TreeKind::TypeApply(app) = &typer.typed_ast().get(callee).kind else {
            panic!()
        };
        assert_eq!(app.function, evidence.function);
        assert_eq!(typer.typed_ast().get(callee).ty, evidence.callable);
    }
}

#[test]
fn rejected_and_injected_failed_explicit_overloads_restore_then_retry() {
    let (parsed, mut store, packages, defs, index, source) = parse_and_name(
        "class C { def pick[T](x: T, y: Boolean): T = x; def pick[T](x: T, y: Int): T = x; def bad(): Int = pick[Int](7, new C()); def good(): Int = pick[Int](7, true) }",
    );
    let (bad, bad_rhs) = method_definition_and_rhs(&parsed, &store, &index, source, "bad");
    let (good, good_rhs) = method_definition_and_rhs(&parsed, &store, &index, source, "good");
    let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
    let bad_ctx = typer.expression_context_for(bad).unwrap();
    // Complete candidates before measuring the failed expression transaction.
    let TreeKind::Apply(call) = &parsed.ast.get(bad_rhs).kind else {
        panic!()
    };
    typer
        .explicit_type_application_candidates(call.function, bad_ctx)
        .unwrap();
    let before = typer.store().checkpoint();
    let mappings = format!("{:?}", typer.source_typed_index());
    assert!(
        matches!(typer.type_expression(bad_rhs,bad_ctx),Err(TyperError::OverloadApplicationNoApplicable {candidates,..}) if candidates.len()==2 && candidates.iter().all(|(_,r)|matches!(r,OverloadRejection::ArgumentNonConformance {argument_index:1,..})))
    );
    assert_eq!(typer.store().checkpoint(), before);
    assert_eq!(format!("{:?}", typer.source_typed_index()), mappings);
    let good_ctx = typer.expression_context_for(good).unwrap();
    let before = typer.store().checkpoint();
    typer.inject_failure_after_outermost_success = true;
    assert!(typer.type_expression(good_rhs, good_ctx).is_err());
    assert_eq!(typer.store().checkpoint(), before);
    assert!(typer.source_typed_index().get(source, good_rhs).is_none());
    let result = typer.type_expression(good_rhs, good_ctx).unwrap();
    assert_eq!(typer.typed_ast().get(result).ty, defs.int);
}

#[test]
fn explicit_overload_no_applicable_retains_type_arity_and_bound_rejections() {
    let (parsed, mut store, packages, defs, index, source) = parse_and_name(
        "class C { def pick[T <: Boolean](x: T): T = x; def pick[A, B](x: A): A = x; def pick(x: Int): Int = x; def run(): Int = pick[Int](7) }",
    );
    let (run, rhs) = method_definition_and_rhs(&parsed, &store, &index, source, "run");
    let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
    let ctx = typer.expression_context_for(run).unwrap();
    let Err(TyperError::OverloadApplicationNoApplicable { candidates, .. }) =
        typer.type_expression(rhs, ctx)
    else {
        panic!()
    };
    assert_eq!(candidates.len(), 3);
    assert!(candidates.iter().any(|(_, r)| matches!(
        r,
        OverloadRejection::TypeArgumentBoundViolation {
            parameter_index: 0,
            side: TypeArgumentBoundSide::Upper
        }
    )));
    assert!(candidates.iter().any(|(_, r)| *r
        == OverloadRejection::TypeArgumentArityMismatch {
            expected: 2,
            actual: 1
        }));
    assert!(
        candidates
            .iter()
            .any(|(_, r)| *r == OverloadRejection::NotPolymorphic)
    );
}

#[test]
fn explicit_overload_ambiguity_has_no_chosen_callee_and_type_arity_precedes_values() {
    for (definitions, expression, ambiguous) in [
        (
            "def pick[T](x: T, y: Int): T = x; def pick[T](x: Int, y: T): T = y",
            "pick[Int](7,1)",
            true,
        ),
        (
            "def pick[T](x: T, y: Int): T = x; def pick[T](x: T, y: Boolean): T = x",
            "pick[Int,Boolean](missing,1)",
            false,
        ),
    ] {
        let text = format!("class C {{ {definitions}; def run(): Int = {expression} }}");
        let (parsed, mut store, packages, defs, index, source) = parse_and_name(&text);
        let (run, rhs) = method_definition_and_rhs(&parsed, &store, &index, source, "run");
        let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
        let ctx = typer.expression_context_for(run).unwrap();
        let error = typer.type_expression(rhs, ctx).unwrap_err();
        if ambiguous {
            assert!(
                matches!(error,TyperError::AmbiguousOverloadApplication {candidates,..} if candidates.len()==2)
            );
        } else {
            assert!(
                matches!(error,TyperError::OverloadApplicationNoApplicable {candidates,..} if candidates.len()==2 && candidates.iter().all(|(_,r)|matches!(r,OverloadRejection::TypeArgumentArityMismatch {expected:1,actual:2})))
            );
        }
        assert!(typer.source_typed_index().get(source, rhs).is_none());
    }
}

#[test]
fn an_inapplicable_child_cannot_remove_the_explicit_generic_base() {
    let (parsed, mut store, packages, defs, index, source) = parse_and_name(
        "class Base { def pick[T](x: T): T = x }; class Child extends Base { def pick(x: Int): Int = x }; class Use { def run(c: Child): Int = c.pick[Int](7) }",
    );
    let (run, rhs) = method_definition_and_rhs(&parsed, &store, &index, source, "run");
    let expected = method_symbol(&parsed, &store, &index, source, "pick");
    let TreeKind::Apply(call) = &parsed.ast.get(rhs).kind else {
        panic!()
    };
    let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
    let ctx = typer.expression_context_for(run).unwrap();
    typer.type_expression(rhs, ctx).unwrap();
    let callee = typer
        .source_typed_index()
        .get(source, call.function)
        .unwrap();
    let evidence = typer
        .source_typed_index()
        .method_instantiation(callee)
        .unwrap();
    assert!(
        matches!(typer.store().types.get(typer.typed_ast().get(evidence.function).ty),Type::TermRef {target:TermRefTarget::Symbol(method),..} if *method==expected)
    );
}
