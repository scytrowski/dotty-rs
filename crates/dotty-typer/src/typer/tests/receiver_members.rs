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
                    matches!(node.kind, TreeKind::TypeDef(_) | TreeKind::DefDef(_) | TreeKind::ValDef(_))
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
