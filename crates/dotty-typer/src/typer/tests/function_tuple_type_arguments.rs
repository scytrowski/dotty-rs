use super::*;

const CLASSES: &str = "package scala { class Function0[R]; class Function1[A, R]; class Function4[A, B, C, D, R]; class Tuple2[A, B]; class Tuple4[A, B, C, D] }; package model { class A; class B; class C; class D; class Box[T]; ";

#[test]
fn function_and_tuple_arguments_and_local_annotations_keep_their_checked_roots() {
    for (argument, constructor) in [
        ("(A => B)", "Function1"),
        ("() => A", "Function0"),
        ("(A, B, C, D) => A", "Function4"),
        ("(A, B)", "Tuple2"),
        ("(A, B, C, D)", "Tuple4"),
        ("((A, B), Box[C => D])", "Tuple2"),
    ] {
        let text = format!(
            "{CLASSES} class Use {{ def id[T](x: T): T = x; def id(x: Boolean): Int = 0; def run(x: {argument}): Int = {{ val local: {argument} = x; id[{argument}](local); 7 }} }} }}"
        );
        let (parsed, mut store, packages, defs, index, source) = parse_and_name(&text);
        let run = method_symbol(&parsed, &store, &index, source, "run");
        let SourceDefinition::Canonical { tree, .. } = index.definition_of(run).unwrap() else {
            panic!()
        };
        let (application, arg) = parsed
            .ast
            .iter()
            .find_map(|(id, n)| match &n.kind {
                TreeKind::TypeApply(app) => Some((id, app.args[0])),
                _ => None,
            })
            .unwrap();
        let local = parsed
            .ast
            .iter()
            .find_map(|(_, n)| match &n.kind {
                TreeKind::ValDef(v) if store.names.resolve(v.name.as_name().text()) == "local" => {
                    Some(v.tpt)
                }
                _ => None,
            })
            .unwrap();
        let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
        typer
            .type_method_definition(tree)
            .unwrap_or_else(|e| panic!("{argument}: {e:?}"));
        for original in [arg, local] {
            let typed = typer.source_typed_index().get(source, original).unwrap();
            let node = typer.typed_ast().get(typed);
            assert!(matches!(node.kind, TreeKind::TypeTree(_)));
            assert_eq!(node.position, parsed.ast.get(original).position);
            assert_eq!(
                typer.source_type_index().type_at(source, original),
                Some(node.ty)
            );
            let Type::Applied { tycon, .. } = typer.store().types.get(node.ty) else {
                panic!()
            };
            let Type::TypeRef {
                target: TypeRefTarget::Symbol(class),
                ..
            } = typer.store().types.get(*tycon)
            else {
                panic!()
            };
            assert_eq!(
                typer
                    .store()
                    .names
                    .resolve(typer.store().symbols.get(*class).name.text()),
                constructor
            );
        }
        let callee = typer.source_typed_index().get(source, application).unwrap();
        let evidence = typer
            .source_typed_index()
            .method_instantiation(callee)
            .unwrap();
        let arg = typer.source_typed_index().get(source, arg).unwrap();
        assert_eq!(&*evidence.arguments, &[typer.typed_ast().get(arg).ty]);
        assert_eq!(evidence.origin, dotty_core::TypeArgumentOrigin::Explicit);
    }
}

#[test]
fn reification_requires_the_exact_projected_tree_and_type_and_does_not_infer() {
    let text = format!(
        "{CLASSES} class Use {{ def id[T](x: T): T = x; def run(x: A => B): Int = {{ id[A => B](x); 7 }} }} }}"
    );
    let (parsed, mut store, packages, defs, index, source) = parse_and_name(&text);
    let run = method_symbol(&parsed, &store, &index, source, "run");
    let arg = parsed
        .ast
        .iter()
        .find_map(|(_, n)| match &n.kind {
            TreeKind::TypeApply(app) => Some(app.args[0]),
            _ => None,
        })
        .unwrap();
    let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
    let signature = typer.complete_symbol(run).unwrap();
    let Type::Method(info) = typer.store().types.get(signature) else {
        panic!()
    };
    let equivalent = info.params[0].ty;
    let mark = typer.typed_ast().checkpoint();
    let mut mappings = Vec::new();
    assert!(matches!(
        typer.reify_type_argument(arg, equivalent, &mut mappings),
        Err(TyperError::TypeArgumentTreeCannotBeReified { .. })
    ));
    assert_eq!(typer.source_type_index().type_at(source, arg), None);
    let context = typer.expression_context_for(run).unwrap();
    let projected = typer.type_of_tpt(arg, context.lexical).unwrap();
    assert!(matches!(
        typer.reify_type_argument(arg, defs.int, &mut mappings),
        Err(TyperError::TypeArgumentTreeCannotBeReified { .. })
    ));
    assert_eq!(typer.typed_ast().checkpoint(), mark);
    assert!(mappings.is_empty());
    let typed = typer
        .reify_type_argument(arg, projected, &mut mappings)
        .unwrap();
    assert_eq!(typer.typed_ast().get(typed).ty, projected);
    assert_eq!(mappings, [(source, arg)]);
}

#[test]
fn failed_function_local_and_call_restore_all_evidence_before_a_good_method() {
    let text = format!(
        "{CLASSES} class Use {{ def id[T](x: T): T = x; def bad(x: A => B): Boolean = {{ val local: A => B = x; id[A => B](local); 1 }}; def good(x: A => B): Int = {{ val local: A => B = x; id[A => B](local); 1 }} }} }}"
    );
    let (parsed, mut store, packages, defs, index, source) = parse_and_name(&text);
    let bad = method_symbol(&parsed, &store, &index, source, "bad");
    let good = method_symbol(&parsed, &store, &index, source, "good");
    let id = method_symbol(&parsed, &store, &index, source, "id");
    let tree = |symbol| match index.definition_of(symbol).unwrap() {
        SourceDefinition::Canonical { tree, .. } => tree,
        _ => panic!(),
    };
    let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
    for symbol in [id, bad, good] {
        typer.complete_symbol(symbol).unwrap();
    }
    let store = typer.store().checkpoint();
    let arena = typer.typed_ast().checkpoint();
    let bindings = format!("{:?}", typer.source_typed_index());
    let types = format!("{:?}", typer.source_type_index());
    for _ in 0..2 {
        assert!(matches!(
            typer.type_method_definition(tree(bad)),
            Err(TyperError::ExpectedExpressionTypeMismatch { .. })
        ));
        assert_eq!(typer.store().checkpoint(), store);
        assert_eq!(typer.typed_ast().checkpoint(), arena);
        assert_eq!(format!("{:?}", typer.source_typed_index()), bindings);
        assert_eq!(format!("{:?}", typer.source_type_index()), types);
    }
    typer.type_method_definition(tree(good)).unwrap();
}

#[test]
fn a_checked_contextual_type_argument_is_retained_without_evaluating_a_contextual_value() {
    let text = format!(
        "{CLASSES} class Use {{ def ignore[T](): Int = 1; def run(): Int = ignore[A ?=> B]() }} }}"
    );
    let (parsed, mut store, packages, defs, index, source) = parse_and_name(&text);
    let run = method_symbol(&parsed, &store, &index, source, "run");
    let SourceDefinition::Canonical { tree, .. } = index.definition_of(run).unwrap() else {
        panic!()
    };
    let argument = parsed
        .ast
        .iter()
        .find_map(|(_, n)| match &n.kind {
            TreeKind::TypeApply(app) => Some(app.args[0]),
            _ => None,
        })
        .unwrap();
    let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
    typer.type_method_definition(tree).unwrap();
    let typed = typer.source_typed_index().get(source, argument).unwrap();
    let node = typer.typed_ast().get(typed);
    assert!(matches!(node.kind, TreeKind::TypeTree(_)));
    assert_eq!(node.position, parsed.ast.get(argument).position);
    assert_eq!(
        typer.source_type_index().type_at(source, argument),
        Some(node.ty)
    );
    let Type::Applied { tycon, args } = typer.store().types.get(node.ty) else {
        panic!()
    };
    assert_eq!(args.len(), 2);
    let Type::TypeRef {
        target: TypeRefTarget::Symbol(class),
        ..
    } = typer.store().types.get(*tycon)
    else {
        panic!()
    };
    assert_eq!(
        typer
            .store()
            .names
            .resolve(typer.store().symbols.get(*class).name.text()),
        "ContextFunction1"
    );
}

#[test]
fn contextual_value_evaluation_keeps_the_existing_missing_argument_error_and_rolls_back() {
    let text = format!(
        "{CLASSES} class Use {{ def run(x: A ?=> B): Int = {{ val local: A ?=> B = x; 1 }} }} }}"
    );
    let (parsed, mut store, packages, defs, index, source) = parse_and_name(&text);
    let run = method_symbol(&parsed, &store, &index, source, "run");
    let SourceDefinition::Canonical { tree, .. } = index.definition_of(run).unwrap() else {
        panic!()
    };
    let (local, value) = parsed
        .ast
        .iter()
        .find_map(|(id, n)| match &n.kind {
            TreeKind::ValDef(v) if store.names.resolve(v.name.as_name().text()) == "local" => {
                Some((id, v.rhs.unwrap()))
            }
            _ => None,
        })
        .unwrap();
    let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
    typer.complete_symbol(run).unwrap();
    let mark = typer.store().checkpoint();
    let bindings = format!("{:?}", typer.source_typed_index());
    assert!(
        matches!(typer.type_method_definition(tree), Err(TyperError::MissingContextualArgument { source: site, tree_index, .. }) if site == source && tree_index == value.index())
    );
    assert_eq!(typer.store().checkpoint(), mark);
    assert_eq!(format!("{:?}", typer.source_typed_index()), bindings);
    assert_eq!(typer.source_typed_index().get(source, local), None);
}
