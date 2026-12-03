use super::value_annotations::check_values;
use super::*;

#[test]
fn qualified_annotations_and_explicit_arguments_keep_canonical_tokens_types_and_roles() {
    let model = "package model.sub\nclass Item; class Box[T](val value: T)";
    let text = "package model.sub\nclass Use(seed: model.sub.Box[_root_.model.sub.Item]) { val field: _root_.model.sub.Box[model.sub.Item] = seed; def id[T](x: T): T = x; def copy[T <: model.sub.Item](x: model.sub.Box[model.sub.Item]): model.sub.Box[model.sub.Item] = { val local: model.sub.Box[model.sub.Item] = x; local }; def call(x: model.sub.Item): model.sub.Item = id[_root_.model.sub.Item](x); def make(x: model.sub.Item): model.sub.Box[model.sub.Item] = new Box[model.sub.Item](x) }";
    for reverse in [false, true] {
        let (index, errors) = check_values(model, text, reverse);
        assert!(errors.is_empty(), "{errors:?}");
        let source = SourceId::from_index(2);
        let provider = SourceId::from_index(7);
        let item = index
            .symbol_at(provider, model.find("Item").unwrap() as u32)
            .unwrap();
        let boxed = index
            .symbol_at(provider, model.find("Box").unwrap() as u32)
            .unwrap();
        for (name, symbol) in [("Item", item.symbol), ("Box", boxed.symbol)] {
            for (at, _) in text
                .match_indices(name)
                .filter(|(at, _)| *at > text.find("class Use").unwrap())
            {
                let reference = index
                    .type_reference_at(source, at as u32)
                    .expect("missing typed occurrence");
                assert_eq!(reference.symbol, symbol);
                assert_eq!(reference.target.unwrap().source, provider);
                assert_eq!(
                    reference.origin.span().range(),
                    crate::core::TextRange::new(at as u32, at as u32 + name.len() as u32).unwrap()
                );
                assert_eq!(index.symbol_at(source, at as u32).unwrap().symbol, symbol);
                if name == "Box" {
                    assert!(matches!(
                        reference.ty.kind,
                        crate::SourceTypeKind::Applied { .. }
                    ));
                } else {
                    assert_eq!(reference.ty.as_named().unwrap().symbol, symbol);
                }
            }
        }
        for (at, _) in text
            .match_indices("model.")
            .chain(text.match_indices("_root_."))
            .chain(text.match_indices(".sub."))
        {
            assert!(index.type_reference_at(source, at as u32).is_none());
            assert!(index.symbol_at(source, at as u32).is_none());
        }
        for (needle, role) in [
            ("T <: model.sub.Item", "bound"),
            ("id[_root_.model.sub.Item]", "method"),
            ("new Box[model.sub.Item]", "constructor"),
            ("local: model.sub.Box[model.sub.Item]", "local"),
        ] {
            let start = text.find(needle).unwrap();
            let at = start + needle.find("Item").unwrap();
            let reference = index.type_reference_at(source, at as u32).unwrap();
            assert!(match reference.role {
                crate::TypeReferenceRole::UpperBound { .. } => role == "bound",
                crate::TypeReferenceRole::MethodTypeArgument { ordinal: 0, .. } => role == "method",
                crate::TypeReferenceRole::ConstructorTypeArgument { ordinal: 0, .. } =>
                    role == "constructor",
                crate::TypeReferenceRole::Local { .. } => role == "local",
                _ => false,
            });
        }
        let refs = index.references_to(item.symbol);
        assert_eq!(
            refs.iter()
                .filter(|s| s.source() == source)
                .map(|s| s.span().range().start())
                .collect::<Vec<_>>(),
            text.match_indices("Item")
                .map(|(at, _)| at as u32)
                .collect::<Vec<_>>()
        );
        let ctor = text.find("model.sub.Box[_root_").unwrap() as u32 + 10;
        assert_eq!(
            index.constructor_type_at(source, ctor).unwrap().class,
            boxed.symbol
        );
        let method = text.find("x: model.sub.Box").unwrap() as u32 + 13;
        assert_eq!(
            index.method_type_at(source, method).unwrap().class,
            boxed.symbol
        );
    }
}

#[test]
fn qualified_backticked_utf8_type_names_keep_the_whole_written_token() {
    let model = "package model.sub\nclass `Café`";
    let text = "class Use(input: model.sub.`Café`) { /* 😀 */ val value: model.sub.`Café` = input; def copy(x: model.sub.`Café`): model.sub.`Café` = { val local: model.sub.`Café` = x; local } }";
    for reverse in [false, true] {
        let (index, errors) = check_values(model, text, reverse);
        assert!(errors.is_empty(), "{errors:?}");
        for (at, token) in text.match_indices("`Café`") {
            let reference = index
                .type_reference_at(SourceId::from_index(2), at as u32)
                .unwrap();
            assert_eq!(reference.ty.as_named().unwrap().name.as_ref(), "Café");
            assert_eq!(reference.origin.span().range().start(), at as u32);
            assert_eq!(
                reference.origin.span().range().end(),
                (at + token.len()) as u32
            );
            assert!(
                index
                    .type_reference_at(SourceId::from_index(2), (at + token.len()) as u32)
                    .is_none()
            );
        }
    }
}

#[test]
fn unsupported_nested_shapes_discard_the_whole_qualified_annotation() {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let model = named(
        7,
        "package model.sub\nclass Item; class Box[T]",
        &mut store,
        &mut packages,
    );
    let text =
        "class Use { def copy(x: model.sub.Box[model.sub.Item | model.sub.Item]): Unit = () }";
    let caller = named(2, text, &mut store, &mut packages);
    let sources = NamedClassSources::new([&model, &caller], &store).unwrap();
    let arena = prepare_bodies(&sources, &mut store, defs, &packages);
    let index = crate::ResolvedMemberIndex::build(&sources, &Default::default(), &arena, &store);
    for (at, _) in text.match_indices("Box").chain(text.match_indices("Item")) {
        assert!(
            index
                .type_reference_at(caller.source(), at as u32)
                .is_none()
        );
        assert!(index.symbol_at(caller.source(), at as u32).is_none());
    }
    assert!(
        index
            .type_reference_at(caller.source(), text.find("Unit").unwrap() as u32)
            .is_some()
    );
}
