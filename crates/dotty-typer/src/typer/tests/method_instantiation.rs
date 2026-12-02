use super::*;
use dotty_core::TypeArgumentOrigin;

#[test]
fn completed_method_instantiations_retain_arguments_without_rewriting_inferred_calls() {
    for (call, origin, curried) in [
        ("id(42)", TypeArgumentOrigin::Inferred, false),
        ("id[Int](42)", TypeArgumentOrigin::Explicit, false),
        ("keep(7)(2)", TypeArgumentOrigin::Inferred, true),
        ("keep[Int](7)(2)", TypeArgumentOrigin::Explicit, true),
    ] {
        let text = format!(
            "def id[T](x: T): T = x; def keep[T](a: T)(b: Int): T = a; def run(): Int = {call}"
        );
        let (parsed, mut store, packages, defs, index, source) = parse_and_name(&text);
        let (run, mut rhs) = method_definition_and_rhs(&parsed, &store, &index, source, "run");
        let Some(SourceDefinition::Canonical { tree, .. }) = index.definition_of(run) else {
            panic!()
        };
        let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
        typer.type_method_definition(tree).unwrap();
        let callee = loop {
            let TreeKind::Apply(app) = &parsed.ast.get(rhs).kind else {
                panic!()
            };
            if matches!(parsed.ast.get(app.function).kind, TreeKind::Apply(_)) {
                rhs = app.function;
            } else {
                break typer
                    .source_typed_index()
                    .get(source, app.function)
                    .unwrap();
            }
        };
        let metadata = typer
            .source_typed_index()
            .method_instantiation(callee)
            .unwrap();
        assert_eq!(
            (metadata.origin, &*metadata.arguments),
            (origin, &[defs.int][..])
        );
        assert!(matches!(
            typer.store().types.get(metadata.binder),
            Type::Poly(_)
        ));
        assert_eq!(
            matches!(typer.typed_ast().get(callee).kind, TreeKind::TypeApply(_)),
            origin == TypeArgumentOrigin::Explicit
        );
        let Type::TermRef {
            target: TermRefTarget::Symbol(method),
            ..
        } = typer
            .store()
            .types
            .get(typer.typed_ast().get(metadata.function).ty)
        else {
            panic!()
        };
        assert_eq!(
            typer.store().symbols.info(*method),
            &SymbolInfo::Complete(metadata.binder)
        );
        let Type::Method(first) = typer.store().types.get(metadata.callable) else {
            panic!()
        };
        assert_eq!(first.params[0].ty, defs.int);
        let result = if curried {
            let Type::Method(second) = typer.store().types.get(first.result) else {
                panic!()
            };
            second.result
        } else {
            first.result
        };
        assert_eq!(result, defs.int);
    }
}

#[test]
fn the_selected_generic_overload_retains_its_own_instantiation() {
    let (parsed, mut store, packages, defs, index, source) = parse_and_name(
        "def pick[T](x: T): T = x; def pick(x: Boolean): Int = 0; def run(): Int = pick(42)",
    );
    let (run, rhs) = method_definition_and_rhs(&parsed, &store, &index, source, "run");
    let Some(SourceDefinition::Canonical { tree, .. }) = index.definition_of(run) else {
        panic!()
    };
    let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
    typer.type_method_definition(tree).unwrap();
    let TreeKind::Apply(app) = &parsed.ast.get(rhs).kind else {
        panic!()
    };
    let function = typer
        .source_typed_index()
        .get(source, app.function)
        .unwrap();
    let metadata = typer
        .source_typed_index()
        .method_instantiation(function)
        .unwrap();
    assert_eq!(&*metadata.arguments, &[defs.int]);
    let Type::Method(method) = typer.store().types.get(metadata.callable) else {
        panic!()
    };
    assert_eq!((method.params[0].ty, method.result), (defs.int, defs.int));
}

#[test]
fn a_failed_outer_application_rolls_back_nested_instantiation_metadata() {
    let (parsed, mut store, packages, defs, index, source) = parse_and_name(
        "def id[T](x: T): T = x; def take(x: Int, y: Int): Int = x; def good(): Int = id(7); def bad(): Int = take(id(42), false)",
    );
    let good = method_symbol(&parsed, &store, &index, source, "good");
    let bad = method_symbol(&parsed, &store, &index, source, "bad");
    let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
    let tree = |symbol| match index.definition_of(symbol).unwrap() {
        SourceDefinition::Canonical { tree, .. } => tree,
        _ => panic!(),
    };
    typer.type_method_definition(tree(good)).unwrap();
    // Complete the failing method's signature outside its body transaction.
    typer.complete_symbol(bad).unwrap();
    let before = format!("{:?}", typer.source_typed_index());
    assert!(matches!(
        typer.type_method_definition(tree(bad)),
        Err(TyperError::ApplicationArgumentTypeMismatch {
            argument_index: 1,
            ..
        })
    ));
    assert_eq!(format!("{:?}", typer.source_typed_index()), before);
}

#[test]
fn generic_primary_constructors_keep_exact_explicit_and_inferred_substitutions() {
    for (call, origin, argument) in [
        ("new Box(7)", TypeArgumentOrigin::Inferred, false),
        ("new Box[Int](7)", TypeArgumentOrigin::Explicit, false),
        ("new Box(true)", TypeArgumentOrigin::Inferred, true),
    ] {
        let text = format!("class Box[T](val value: T); def run(): Any = {call}");
        let (parsed, mut store, packages, defs, index, source) = parse_and_name(&text);
        let (run, rhs) = method_definition_and_rhs(&parsed, &store, &index, source, "run");
        let Some(SourceDefinition::Canonical { tree, .. }) = index.definition_of(run) else {
            panic!()
        };
        let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
        typer.type_method_definition(tree).unwrap();
        let TreeKind::Apply(app) = &parsed.ast.get(rhs).kind else {
            panic!()
        };
        let callee = typer
            .source_typed_index()
            .get(source, app.function)
            .unwrap();
        let evidence = typer
            .source_typed_index()
            .constructor_instantiation(callee)
            .unwrap();
        assert_eq!(evidence.origin, origin);
        assert_eq!(
            &*evidence.arguments,
            &[if argument { defs.boolean } else { defs.int }]
        );
        assert_eq!(
            typer.store().symbols.info(evidence.constructor),
            &SymbolInfo::Complete(evidence.binder)
        );
        let TreeKind::Select(select) = &typer.typed_ast().get(callee).kind else {
            panic!()
        };
        assert_eq!(select.qualifier, evidence.allocation);
        assert!(matches!(
            typer.typed_ast().get(evidence.allocation).kind,
            TreeKind::New(_)
        ));
        assert_eq!(
            typer.typed_ast().get(evidence.allocation).ty,
            evidence.instance
        );
        let Type::Method(method) = typer.store().types.get(evidence.callable) else {
            panic!()
        };
        assert_eq!(method.params[0].ty, evidence.arguments[0]);
        let (
            Type::Applied {
                tycon: left,
                args: a,
            },
            Type::Applied {
                tycon: right,
                args: b,
            },
        ) = (
            typer.store().types.get(method.result),
            typer.store().types.get(evidence.instance),
        )
        else {
            panic!()
        };
        assert_eq!(a, b);
        assert_eq!(
            typer.store().types.get(*left).reference_symbol(),
            typer.store().types.get(*right).reference_symbol()
        );
    }
}

#[test]
fn failed_constructor_operands_restore_nested_substitution_evidence() {
    let (parsed, mut store, packages, defs, index, source) = parse_and_name(
        "class Box[T](val value: T); def take(x: Box[Int], n: Int): Int = n; def good(): Any = new Box(7); def bad(): Int = take(new Box(8), false)",
    );
    let (good, _) = method_definition_and_rhs(&parsed, &store, &index, source, "good");
    let (bad, _) = method_definition_and_rhs(&parsed, &store, &index, source, "bad");
    let tree = |symbol| match index.definition_of(symbol).unwrap() {
        SourceDefinition::Canonical { tree, .. } => tree,
        _ => panic!(),
    };
    let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
    typer.type_method_definition(tree(good)).unwrap();
    typer.complete_symbol(bad).unwrap();
    let before = format!("{:?}", typer.source_typed_index());
    assert!(matches!(
        typer.type_method_definition(tree(bad)),
        Err(TyperError::ApplicationArgumentTypeMismatch {
            argument_index: 1,
            ..
        })
    ));
    assert_eq!(format!("{:?}", typer.source_typed_index()), before);
}
