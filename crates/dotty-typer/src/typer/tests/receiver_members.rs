use super::*;

#[test]
fn source_generic_receivers_work_across_files_in_both_naming_orders() {
    let provider_text = "class Box[T](var value: T) { def keep(x: T): T = x; def choose[U](x: T)(y: U): T = x }; class Base[T] { def keep(x: T): T = x }; class Child[A] extends Base[A]";
    let caller_text = "class Use { def number(b: Box[Int]): Int = b.keep(7); def truth(b: Box[Boolean]): Boolean = b.keep(true); def read(b: Box[Int]): Int = b.value; def write(b: Box[Int]): Unit = b.value = 9; def inherited(b: Child[Int]): Int = b.keep(8); def generic(b: Box[Int]): Int = b.choose[Boolean](7)(true); def bad(b: Box[Int]): Int = b.keep(false) }";
    for reverse in [false, true] {
        let mut store = SemanticStore::new();
        let defs = Definitions::bootstrap(&mut store);
        let mut packages = Packages::new();
        let provider_source = SourceId::from_index(7);
        let caller_source = SourceId::from_index(2);
        let inputs = [
            (provider_source, provider_text),
            (caller_source, caller_text),
        ];
        let mut units = Vec::new();
        for (source, text) in if reverse {
            [inputs[1], inputs[0]]
        } else {
            inputs
        } {
            let (parsed, index) = parse_and_name_unit(text, source, &mut store, &mut packages);
            units.push((source, parsed, index));
        }
        // Header/signature scheduling belongs to the facade; this low-level test
        // completes the provider explicitly, independent of naming order.
        for source in [provider_source, caller_source] {
            let (_, parsed, index) = units.iter().find(|u| u.0 == source).unwrap();
            let symbols: Vec<_> = parsed
                .ast
                .iter()
                .filter_map(|(tree, node)| {
                    matches!(
                        node.kind,
                        TreeKind::TypeDef(_) | TreeKind::DefDef(_) | TreeKind::ValDef(_)
                    )
                    .then(|| index.symbol_at(source, tree))
                    .flatten()
                })
                .collect();
            let mut typer =
                SourceTyper::new(&parsed.ast, source, index, &mut store, defs, &packages);
            for symbol in symbols {
                typer.complete_symbol(symbol).unwrap();
            }
        }
        let (_, parsed, index) = units.iter().find(|u| u.0 == caller_source).unwrap();
        let mut typer = SourceTyper::new(
            &parsed.ast,
            caller_source,
            index,
            &mut store,
            defs,
            &packages,
        );
        for (name, expected) in [
            ("number", defs.int),
            ("truth", defs.boolean),
            ("read", defs.int),
            ("write", defs.unit),
            ("inherited", defs.int),
            ("generic", defs.int),
        ] {
            let (method, rhs) =
                method_definition_and_rhs(parsed, typer.store(), index, caller_source, name);
            let SourceDefinition::Canonical { tree, .. } = index.definition_of(method).unwrap()
            else {
                panic!()
            };
            typer.type_method_definition(tree).unwrap();
            let typed = typer.source_typed_index().get(caller_source, rhs).unwrap();
            let actual = typer.typed_ast().get(typed).ty;
            assert_eq!(
                typer.widen_expression_type(actual).unwrap(),
                expected,
                "{name}"
            );
        }
        let bad = method_symbol(parsed, typer.store(), index, caller_source, "bad");
        let SourceDefinition::Canonical { tree, .. } = index.definition_of(bad).unwrap() else {
            panic!()
        };
        let before = format!("{:?}", typer.source_typed_index());
        let checkpoint = typer.store().checkpoint();
        assert!(
            matches!(typer.type_method_definition(tree),Err(TyperError::ApplicationArgumentTypeMismatch {argument_index:0,expected,..}) if expected==defs.int)
        );
        assert_eq!(typer.store().checkpoint(), checkpoint);
        assert_eq!(format!("{:?}", typer.source_typed_index()), before);
    }
}

#[test]
fn exact_receiver_types_survive_output_and_failed_members_leave_no_evidence() {
    let (parsed, mut store, packages, defs, index, source) = parse_and_name(
        "class Box[T](var value: T) { def keep(x: T): T = x; def choose[U](x: T, y: U)(z: Int): T = x }; class Use { def number(b: Box[Int]): Int = b.keep(7); def truth(b: Box[Boolean]): Boolean = b.keep(true); def explicit(b: Box[Int]): Int = b.choose[Boolean](7,true)(1); def inferred(b: Box[Int]): Int = b.choose(7,true)(1); def read(b: Box[Int]): Int = b.value; def write(b: Box[Int]): Unit = b.value = 8; def bad(b: Box[Int]): Int = b.keep(false) }",
    );
    let methods: Vec<_> = [
        "number", "truth", "explicit", "inferred", "read", "write", "bad",
    ]
    .into_iter()
    .map(|name| {
        let symbol = method_symbol(&parsed, &store, &index, source, name);
        let SourceDefinition::Canonical { tree, .. } = index.definition_of(symbol).unwrap() else {
            panic!()
        };
        (name, symbol, tree)
    })
    .collect();
    let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
    for (name, symbol, tree) in &methods {
        typer.complete_symbol(*symbol).unwrap();
        if *name == "bad" {
            let before = format!("{:?}", typer.source_type_index());
            assert!(matches!(
                typer.type_method_definition(*tree),
                Err(TyperError::ApplicationArgumentTypeMismatch { .. })
            ));
            assert_eq!(format!("{:?}", typer.source_type_index()), before);
        } else {
            typer.type_method_definition(*tree).unwrap();
        }
    }
    // Reading a checked reference again must not replace the Poly binder
    // authenticated by its already committed method instantiation.
    for (tree, node) in parsed.ast.iter() {
        if matches!(&node.kind,TreeKind::Select(selection) if typer.store().names.resolve(selection.name.text())=="choose")
        {
            let reference = typer.source_typed_index().get(source, tree).unwrap();
            let reference = typer.typed_ast().get(reference).ty;
            let before = typer.source_type_index().member_type(reference).unwrap().ty;
            assert_eq!(typer.widen_expression_type(reference).unwrap(), before);
        }
    }
    let (typed, bindings) = typer.into_typed_ast_and_index();
    let mut values = Vec::new();
    let mut generic = 0;
    for (tree, node) in parsed.ast.iter() {
        let TreeKind::Select(selection) = &node.kind else {
            continue;
        };
        let Some(reference) = bindings.get(source, tree) else {
            continue;
        };
        let evidence = bindings.member_type(typed.get(reference).ty).unwrap();
        assert_eq!(
            store.symbols.info(evidence.member),
            &SymbolInfo::Complete(evidence.declaration)
        );
        match store.names.resolve(selection.name.text()) {
            "keep" => {
                let Type::Method(method) = store.types.get(evidence.ty) else {
                    panic!()
                };
                assert_eq!(method.params[0].ty, method.result);
                values.push(method.result);
            }
            "choose" => {
                assert_ne!(
                    evidence.declaration, evidence.ty,
                    "owner substitution retains a distinct method binder"
                );
                let Type::Poly(poly) = store.types.get(evidence.ty) else {
                    panic!()
                };
                let Type::Method(first) = store.types.get(poly.result) else {
                    panic!()
                };
                assert_eq!(first.params[0].ty, defs.int);
                generic += 1;
            }
            "value" => assert_eq!(evidence.ty, defs.int),
            _ => panic!(),
        }
    }
    assert_eq!(values, [defs.int, defs.boolean]);
    assert_eq!(generic, 2);
}
