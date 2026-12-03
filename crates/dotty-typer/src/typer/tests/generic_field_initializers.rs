use super::*;

#[test]
fn generic_field_initializer_uses_canonical_class_type_parameter() {
    let (parsed, mut store, packages, defs, index, source) =
        parse_and_name("class Box[T](x: T) { val value: T = x }");
    let (field, _, rhs) = val_definition_and_rhs(&parsed, &store, &index, source, "value");
    let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
    let typed = typer.type_field_initializer(field).unwrap();
    assert_eq!(typer.source_typed_index().get(source, rhs), Some(typed));
}

#[test]
fn generic_field_initializers_preserve_executable_identity_and_parameter_order() {
    for parameter in ["x: A", "val x: A", "var x: A"] {
        let text = format!(
            "class Cell[T]; class Box[A, B]({parameter}, y: B, nested: Cell[Cell[A]]) {{ val first: A = x; var second: B = y; val copy: Cell[Cell[A]] = nested; val inferred = x }}"
        );
        let (parsed, mut store, packages, defs, index, source) = parse_and_name(&text);
        let class = class_symbol(&parsed, &store, &index, source, "Box");
        let primary = store.source_primary_constructor(class).unwrap().clone();
        let class_parameters = store.source_class_type_parameters(class).unwrap().to_vec();
        let Some(SourceDefinition::Canonical {
            tree: constructor_tree,
            ..
        }) = index.definition_of(primary.constructor)
        else {
            panic!()
        };
        let TreeKind::DefDef(constructor) = &parsed.ast.get(constructor_tree).kind else {
            panic!()
        };
        let parameter = index
            .derived_symbol_at(
                primary.constructor,
                source,
                constructor.value_param_clauses[0][0],
            )
            .unwrap();
        let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
        for name in ["first", "second", "copy", "inferred"] {
            let (field, _, rhs) =
                val_definition_and_rhs(&parsed, typer.store(), &index, source, name);
            let typed = typer.type_field_initializer(field).unwrap();
            assert_eq!(typer.source_typed_index().get(source, rhs), Some(typed));
            if name == "first" || name == "inferred" {
                assert!(
                    matches!(typer.store().types.get(typer.typed_ast().get(typed).ty),
                    Type::TermRef { target: TermRefTarget::Symbol(symbol), .. } if *symbol == parameter)
                );
            }
            // Reuse is idempotent and keeps the original parameter reference.
            let mark = typer.typed_ast().checkpoint();
            assert_eq!(typer.type_field_initializer(field).unwrap(), typed);
            assert_eq!(typer.typed_ast().checkpoint(), mark);
        }
        assert_ne!(class_parameters[0].symbol, primary.type_parameters[0]);
        assert_ne!(class_parameters[1].symbol, primary.type_parameters[1]);
        assert_eq!(
            typer.store().symbols.get(parameter).owner,
            Some(primary.constructor)
        );
    }
}

#[test]
fn rejected_generic_initializer_rolls_back_without_equating_other_parameters() {
    let (parsed, mut store, packages, defs, index, source) = parse_and_name(
        "class Box[A, B](x: A, y: B) { val good: A = x; val swapped: A = y; def shadow[A](v: A): A = v }",
    );
    let class = class_symbol(&parsed, &store, &index, source, "Box");
    let primary = store.source_primary_constructor(class).unwrap().clone();
    let (good, _, good_rhs) = val_definition_and_rhs(&parsed, &store, &index, source, "good");
    let (bad, _, bad_rhs) = val_definition_and_rhs(&parsed, &store, &index, source, "swapped");
    let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
    typer.complete_symbol(primary.constructor).unwrap();
    let good_root = typer.type_field_initializer(good).unwrap();
    let expected = typer.complete_symbol(bad).unwrap();
    let checkpoint = typer.store().checkpoint();
    let arena = typer.typed_ast().checkpoint();
    let mappings = typer.source_typed_index().len();
    for _ in 0..2 {
        assert!(matches!(typer.type_field_initializer(bad),
            Err(TyperError::ExpectedExpressionConformanceUnsupported { source: site, tree_index, expected: required, error, .. })
                if site == source && tree_index == bad_rhs.index() && required == expected
                    && matches!(*error, crate::TypeRelationError::NonClassLikeSymbol { symbol, kind: SymbolKind::TypeParameter }
                        if symbol == primary.type_parameters[1])));
        assert_eq!(typer.store().checkpoint(), checkpoint);
        assert_eq!(typer.typed_ast().checkpoint(), arena);
        assert_eq!(typer.source_typed_index().len(), mappings);
        assert_eq!(typer.source_typed_index().get(source, bad_rhs), None);
        assert_eq!(
            typer.source_typed_index().get(source, good_rhs),
            Some(good_root)
        );
    }
}

#[test]
fn inferred_generic_field_types_specialize_at_the_receiver() {
    let (parsed, mut store, packages, defs, index, source) = parse_and_name(
        "class Cell[T]; class Box[T](x: T, nested: Cell[Cell[T]]) { val value = x; val copy = nested }; class Use(b: Box[Int]) { def read: Int = b.value }",
    );
    let class = class_symbol(&parsed, &store, &index, source, "Box");
    let parameter = store.source_class_type_parameters(class).unwrap()[0].symbol;
    let (field, _, _) = val_definition_and_rhs(&parsed, &store, &index, source, "value");
    let (nested, _, _) = val_definition_and_rhs(&parsed, &store, &index, source, "copy");
    let method = method_symbol(&parsed, &store, &index, source, "read");
    let Some(SourceDefinition::Canonical {
        tree: method_tree, ..
    }) = index.definition_of(method)
    else {
        panic!()
    };
    let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
    let ty = typer.complete_symbol(field).unwrap();
    assert!(
        matches!(typer.store().types.get(ty), Type::TypeRef { target: TypeRefTarget::Symbol(symbol), .. } if *symbol == parameter)
    );
    let ty = typer.complete_symbol(nested).unwrap();
    let Type::Applied { args, .. } = typer.store().types.get(ty) else {
        panic!()
    };
    let Type::Applied { args, .. } = typer.store().types.get(args[0]) else {
        panic!()
    };
    assert!(
        matches!(typer.store().types.get(args[0]), Type::TypeRef { target: TypeRefTarget::Symbol(symbol), .. } if *symbol == parameter)
    );
    typer.type_method_definition(method_tree).unwrap();
}

#[test]
fn primary_parameter_correspondence_never_uses_spelling_or_a_method_binder() {
    let (parsed, mut store, packages, defs, index, source) =
        parse_and_name("class Left[T, U]; class Right[T]; class Use { def id[T](x: T): T = x }");
    let left = class_symbol(&parsed, &store, &index, source, "Left");
    let right = class_symbol(&parsed, &store, &index, source, "Right");
    let primary = store.source_primary_constructor(left).unwrap().clone();
    let canonical = store.source_class_type_parameters(left).unwrap().to_vec();
    let other = store.source_class_type_parameters(right).unwrap()[0].symbol;
    let method = method_symbol(&parsed, &store, &index, source, "id");
    let Some(SourceDefinition::Canonical { tree, .. }) = index.definition_of(method) else {
        panic!()
    };
    let TreeKind::DefDef(definition) = &parsed.ast.get(tree).kind else {
        panic!()
    };
    let method_parameter = index.symbol_at(source, definition.type_params[0]).unwrap();
    let types = [
        primary.type_parameters[0],
        canonical[0].symbol,
        canonical[1].symbol,
        other,
        method_parameter,
    ]
    .map(|symbol| {
        store.types.alloc(Type::TypeRef {
            prefix: defs.no_prefix,
            target: TypeRefTarget::Symbol(symbol),
        })
    });
    let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
    assert!(typer.conforms(types[0], types[1]).unwrap());
    assert!(typer.conforms(types[1], types[0]).unwrap());
    for unrelated in &types[2..] {
        assert!(matches!(typer.conforms(types[0], *unrelated),
            Err(crate::TypeRelationError::NonClassLikeSymbol { symbol, kind: SymbolKind::TypeParameter })
                if symbol == primary.type_parameters[0]));
    }
}
