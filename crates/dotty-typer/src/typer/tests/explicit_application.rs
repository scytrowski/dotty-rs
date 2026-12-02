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
