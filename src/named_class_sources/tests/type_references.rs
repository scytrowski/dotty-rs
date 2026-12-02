use super::*;
use crate::{ResolvedMemberIndex, TypeReferenceRole};

#[test]
fn simple_type_references_retain_identity_roles_and_builtin_types_after_arena_release() {
    let text = "class Use(seed: Item) { def copy(x: Item, n: Int): Item = x }";
    for reverse in [false, true] {
        let (index, source, item, ctor, method, integer) = {
            let mut store = SemanticStore::new();
            let defs = Definitions::bootstrap(&mut store);
            let mut packages = Packages::new();
            let provider = named(7, "class Item", &mut store, &mut packages);
            let caller = named(2, text, &mut store, &mut packages);
            let sources = NamedClassSources::new(
                if reverse {
                    [&caller, &provider]
                } else {
                    [&provider, &caller]
                },
                &store,
            )
            .unwrap();
            let arena = prepare_bodies(&sources, &mut store, defs, &packages);
            let class = &caller.classes()[0];
            (
                ResolvedMemberIndex::build(&sources, &Default::default(), &arena, &store),
                caller.source(),
                provider.classes()[0].symbol,
                class.constructor,
                class.methods().next().unwrap().symbol,
                defs.int,
            )
        };
        for (i, (at, _)) in text.match_indices("Item").enumerate() {
            let reference = index.type_reference_at(source, at as u32).unwrap();
            assert_eq!(reference.symbol, item);
            assert_eq!(reference.target.unwrap().source, SourceId::from_index(7));
            assert_eq!(&*reference.ty.as_named().unwrap().name, "Item");
            assert_eq!(reference.origin.span().range().end(), at as u32 + 4);
            assert!(index.type_reference_at(source, at as u32 + 4).is_none());
            assert!(match reference.role {
                TypeReferenceRole::ConstructorParameter { constructor, .. } =>
                    i == 0 && constructor == ctor,
                TypeReferenceRole::MethodParameter { method: m, .. } => i == 1 && m == method,
                TypeReferenceRole::MethodResult { method: m } => i == 2 && m == method,
            });
        }
        let builtin = index
            .type_reference_at(source, text.find("Int").unwrap() as u32)
            .unwrap();
        assert_eq!(builtin.ty.ty, integer);
        assert!(builtin.target.is_none());
    }
}

#[test]
fn applied_annotations_keep_each_constructor_and_argument_in_both_source_orders() {
    let text =
        "class Use(val input: Box[Item]) { def nested(x: Box[Box[Item]]): Box[Item] = input }";
    for reverse in [false, true] {
        let mut store = SemanticStore::new();
        let defs = Definitions::bootstrap(&mut store);
        let mut packages = Packages::new();
        let provider = named(
            7,
            "class Item; class Box[T](val value: T)",
            &mut store,
            &mut packages,
        );
        let caller = named(2, text, &mut store, &mut packages);
        let sources = NamedClassSources::new(
            if reverse {
                [&caller, &provider]
            } else {
                [&provider, &caller]
            },
            &store,
        )
        .unwrap();
        let arena = prepare_bodies(&sources, &mut store, defs, &packages);
        let index = ResolvedMemberIndex::build(&sources, &Default::default(), &arena, &store);
        for (token, symbol) in [
            ("Box", provider.classes()[1].symbol),
            ("Item", provider.classes()[0].symbol),
        ] {
            for (at, _) in text.match_indices(token) {
                let reference = index.type_reference_at(caller.source(), at as u32).unwrap();
                assert_eq!(reference.symbol, symbol);
                assert_eq!(reference.target.unwrap().source, provider.source());
                assert_eq!(reference.origin.span().range().start(), at as u32);
                if token == "Box" {
                    assert!(matches!(
                        reference.ty.kind,
                        crate::SourceTypeKind::Applied { .. }
                    ));
                } else {
                    assert_eq!(reference.ty.as_named().unwrap().symbol, symbol);
                }
            }
        }
        let inner = text.find("Box[Item]]").unwrap() as u32;
        let reference = index.method_type_at(caller.source(), inner).unwrap();
        assert_eq!(reference.class, provider.classes()[1].symbol);
        let item = text.find("Item").unwrap() as u32;
        assert_eq!(
            index
                .constructor_type_at(caller.source(), item)
                .unwrap()
                .class,
            provider.classes()[0].symbol
        );
    }
}

#[test]
fn completed_signature_references_survive_a_body_error_and_failed_signatures_publish_none() {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let provider = named(
        7,
        "class Item; class Box[T](val value: T)",
        &mut store,
        &mut packages,
    );
    let text = "class Use { def good(x: Box[Item]): Box[Item] = missing; def bad(x: Box[Item]): Missing = x }";
    let caller = named(2, text, &mut store, &mut packages);
    let sources = NamedClassSources::new([&caller, &provider], &store).unwrap();
    let mut arena = AstArena::new();
    let mut bindings = ClassHeaderBindings::default();
    let mut phase = crate::ClassHeaderPhase::prepare(
        &sources,
        &mut store,
        defs,
        &packages,
        &mut arena,
        &mut bindings,
    );
    phase.complete_all();
    let headers = phase.finish();
    let selection = sources.member_signatures(headers.ready, &store).unwrap();
    let mut phase = crate::MemberSignaturePhase::new(&selection, &mut store, defs, &packages);
    phase.complete_all(NoResolver);
    let (report, work) = phase.finish_with_body_work();
    assert_eq!(report.failures.len(), 1);
    let (body, body_report) = work.check(
        caller.classes()[0].symbol,
        &mut store,
        defs,
        &packages,
        &mut arena,
        NoResolver,
    );
    assert!(
        body_report.errors.iter().any(|e| matches!(
            e,
            crate::ClassBodyError::Member {
                error: crate::typer::TyperError::TermNameNotFound { .. },
                ..
            }
        )),
        "{body_report:?}"
    );
    let mut bodies = crate::CheckedClassBodies::default();
    bodies.record(body).unwrap();
    let index = ResolvedMemberIndex::build(&sources, &bodies, &arena, &store);
    let bad = text.find("def bad").unwrap();
    for (at, _) in text.match_indices("Box").chain(text.match_indices("Item")) {
        assert_eq!(
            index
                .type_reference_at(caller.source(), at as u32)
                .is_some(),
            at < bad
        );
    }
}

#[test]
fn unsupported_nested_syntax_does_not_publish_partial_annotation_references() {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let provider = named(
        7,
        "package model\nclass Item; class Box[T]",
        &mut store,
        &mut packages,
    );
    let text =
        "package model\nclass Use { def qualified(x: Box[model.Item]): Box[model.Item] = x }";
    let caller = named(2, text, &mut store, &mut packages);
    let sources = NamedClassSources::new([&provider, &caller], &store).unwrap();
    let arena = prepare_bodies(&sources, &mut store, defs, &packages);
    let index = ResolvedMemberIndex::build(&sources, &Default::default(), &arena, &store);
    for (at, _) in text.match_indices("Box").chain(text.match_indices("Item")) {
        assert!(
            index
                .type_reference_at(caller.source(), at as u32)
                .is_none()
        );
    }
}
