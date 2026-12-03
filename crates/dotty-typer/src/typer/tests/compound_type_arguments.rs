use super::*;

#[test]
fn checked_parenthesized_union_arguments_keep_exact_typed_roots_and_instantiation() {
    for argument in ["A | B", "((A | B))", "(A)"] {
        let text = format!(
            "class A; class B; class C {{ def id[T](x: T): T = x; def run(x: {argument}): Int = {{ id[{argument}](x); 7 }} }}"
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
        let a = class_symbol(&parsed, &store, &index, source, "A");
        let b = class_symbol(&parsed, &store, &index, source, "B");
        let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
        typer.type_method_definition(tree).unwrap();
        let typed = typer.source_typed_index().get(source, arg).unwrap();
        let node = typer.typed_ast().get(typed);
        assert!(matches!(node.kind, TreeKind::TypeTree(_)));
        assert_eq!(node.position, parsed.ast.get(arg).position);
        let leaf = |ty| match typer.store().types.get(ty) {
            Type::TypeRef {
                target: TypeRefTarget::Symbol(s),
                ..
            } => *s,
            other => panic!("{other:?}"),
        };
        if argument.contains('|') {
            let Type::Or { left, right } = typer.store().types.get(node.ty) else {
                panic!()
            };
            assert_eq!((leaf(*left), leaf(*right)), (a, b));
        } else {
            assert_eq!(leaf(node.ty), a);
        }
        let callee = typer.source_typed_index().get(source, application).unwrap();
        let evidence = typer
            .source_typed_index()
            .method_instantiation(callee)
            .unwrap();
        assert_eq!(&*evidence.arguments, &[node.ty]);
        assert_eq!(evidence.origin, dotty_core::TypeArgumentOrigin::Explicit);
        assert!(matches!(
            typer.store().types.get(evidence.binder),
            Type::Poly(_)
        ));
    }
}

#[test]
fn later_failure_restores_compound_argument_mappings_and_allows_the_next_method() {
    let (parsed, mut store, packages, defs, index, source) = parse_and_name(
        "class A; class B; class C { def id[T](x: T): T = x; def bad(x: A | B): Boolean = { id[(A | B)](x); 1 }; def good(x: A | B): Int = { id[(A | B)](x); 1 } }",
    );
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
    let state = typer.store().checkpoint();
    let arena = typer.typed_ast().checkpoint();
    let mappings = format!("{:?}", typer.source_typed_index());
    for _ in 0..2 {
        assert!(matches!(
            typer.type_method_definition(tree(bad)),
            Err(TyperError::ExpectedExpressionTypeMismatch { .. })
        ));
        assert_eq!(typer.store().checkpoint(), state);
        assert_eq!(typer.typed_ast().checkpoint(), arena);
        assert_eq!(format!("{:?}", typer.source_typed_index()), mappings);
    }
    typer.type_method_definition(tree(good)).unwrap();
}

#[test]
fn parentheses_cannot_reify_unsupported_syntax_or_a_mismatched_compound_operator() {
    let (parsed, mut store, packages, defs, index, source) = parse_and_name(
        "class C { def unsupported(x: ((Int => Int))): Int = 1; def union(x: (Int | Boolean)): Int = 1 }",
    );
    let roots: Vec<_> = parsed
        .ast
        .iter()
        .filter_map(|(_, n)| match &n.kind {
            TreeKind::ValDef(v)
                if matches!(
                    parsed.ast.get(v.tpt).kind,
                    TreeKind::PhaseSpecific(dotty_core::ast::UntypedNode::Parens(_))
                ) =>
            {
                Some(v.tpt)
            }
            _ => None,
        })
        .collect();
    assert_eq!(roots.len(), 2);
    let mismatch = store.types.alloc(Type::And {
        left: defs.int,
        right: defs.boolean,
    });
    let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
    let before = typer.typed_ast().checkpoint();
    let mut mappings = Vec::new();
    for (tree, ty) in [(roots[0], defs.int), (roots[1], mismatch)] {
        assert!(
            matches!(typer.reify_type_argument(tree, ty, &mut mappings), Err(TyperError::TypeArgumentTreeCannotBeReified { tree_index, .. }) if tree_index == tree.index())
        );
        assert_eq!(typer.typed_ast().checkpoint(), before);
        assert_eq!(typer.source_typed_index().get(source, tree), None);
        assert!(mappings.is_empty());
    }
}
