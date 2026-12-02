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
                _ => false,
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

#[test]
fn type_parameters_keep_canonical_class_and_method_owners_under_shadowing() {
    let text = "class Shadow[T](val original: T) { def id[T](x: T): T = x; def bounded[U <: Item](x: U): U = x }";
    let (index, source, class, method, outer, inner) = {
        let mut store = SemanticStore::new();
        let defs = Definitions::bootstrap(&mut store);
        let mut packages = Packages::new();
        let provider = named(7, "class Item", &mut store, &mut packages);
        let caller = named(2, text, &mut store, &mut packages);
        let sources = NamedClassSources::new([&caller, &provider], &store).unwrap();
        let arena = prepare_bodies(&sources, &mut store, defs, &packages);
        let class = &caller.classes()[0];
        let method = class.methods().next().unwrap();
        let outer = store.source_class_type_parameters(class.symbol).unwrap()[0].symbol;
        let crate::core::SourceDefinition::Canonical { tree, .. } =
            caller.index().definition_of(method.symbol).unwrap()
        else {
            panic!()
        };
        let crate::core::TreeKind::DefDef(def) = &caller.ast().get(tree).kind else {
            panic!()
        };
        let inner = caller
            .index()
            .symbol_at(caller.source(), def.type_params[0])
            .unwrap();
        (
            ResolvedMemberIndex::build(&sources, &Default::default(), &arena, &store),
            caller.source(),
            class.symbol,
            method.symbol,
            outer,
            inner,
        )
    };
    assert_ne!(outer, inner);
    for (i, (at, _)) in text.match_indices('T').enumerate() {
        let parameter = index.type_parameter_at(source, at as u32).unwrap();
        let (symbol, owner) = if i < 2 {
            (outer, class)
        } else {
            (inner, method)
        };
        assert_eq!((parameter.symbol, parameter.owner), (symbol, owner));
        if i == 0 || i == 2 {
            assert_eq!(parameter.target.name.start(), at as u32);
        } else {
            let r = index.type_reference_at(source, at as u32).unwrap();
            assert_eq!((r.symbol, r.owner), (symbol, Some(owner)));
            assert_eq!(r.target, Some(parameter.target));
        }
    }
    let bound = index
        .type_reference_at(source, text.find("Item").unwrap() as u32)
        .unwrap();
    assert!(matches!(bound.role, TypeReferenceRole::UpperBound { .. }));
    assert_eq!(&*bound.ty.as_named().unwrap().name, "Item");
    let parameter = index
        .type_parameter_at(source, text.find("U <:").unwrap() as u32)
        .unwrap();
    assert_eq!(&*parameter.high.as_named().unwrap().name, "Item");
}

#[test]
fn explicit_lower_and_upper_bounds_keep_their_roles_and_builtin_data() {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let provider = named(7, "class Item", &mut store, &mut packages);
    let text = "class Limits[L >: Item <: Any] { def id[T >: Item <: Any](x: T): T = x }";
    let caller = named(2, text, &mut store, &mut packages);
    let sources = NamedClassSources::new([&provider, &caller], &store).unwrap();
    let arena = prepare_bodies(&sources, &mut store, defs, &packages);
    let index = ResolvedMemberIndex::build(&sources, &Default::default(), &arena, &store);
    for (at, _) in text.match_indices("Item") {
        let reference = index.type_reference_at(caller.source(), at as u32).unwrap();
        assert!(matches!(
            reference.role,
            TypeReferenceRole::LowerBound { .. }
        ));
        assert_eq!(reference.symbol, provider.classes()[0].symbol);
    }
    for (at, _) in text.match_indices("Any") {
        let reference = index.type_reference_at(caller.source(), at as u32).unwrap();
        assert!(matches!(
            reference.role,
            TypeReferenceRole::UpperBound { .. }
        ));
        assert!(reference.target.is_none());
    }
}

#[test]
fn explicit_call_type_arguments_use_committed_instantiations_and_selected_overloads() {
    let text = "class Use { def id[U](x: U): U = x; def pick[U](x: U): U = x; def pick(x: Boolean): Boolean = x; def make(i: Item): Box[Item] = new Box[Item](i); def call(i: Item): Item = id[Item](i); def over(i: Item): Item = pick(i); def via[V](x: V): V = id[V](x); def number(): Int = id[Int](7); def nested(i: Item): Box[Item] = id[Box[Item]](new Box[Item](i)); def bad(i: Item): Item = id[Item](true); def badOver(i: Item): Item = pick[Item](true) }";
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
        let mut arena = AstArena::new();
        let mut bindings = ClassHeaderBindings::default();
        let mut headers = crate::ClassHeaderPhase::prepare(
            &sources,
            &mut store,
            defs,
            &packages,
            &mut arena,
            &mut bindings,
        );
        headers.complete_all();
        let headers = headers.finish();
        let selection = sources
            .member_signatures(headers.ready.iter().copied(), &store)
            .unwrap();
        let mut phase = crate::MemberSignaturePhase::new(&selection, &mut store, defs, &packages);
        phase.complete_all(NoResolver);
        let (report, work) = phase.finish_with_body_work();
        assert!(report.failures.is_empty());
        let mut bodies = crate::CheckedClassBodies::default();
        let mut failures = 0;
        let mut rejected = 0;
        for class in headers.ready {
            let (body, report) =
                work.check(class, &mut store, defs, &packages, &mut arena, NoResolver);
            if !report.errors.is_empty() {
                eprintln!("{report:?}");
            }
            rejected += report
                .errors
                .iter()
                .filter(|e| {
                    matches!(
                        e,
                        crate::ClassBodyError::Member {
                            error: crate::typer::TyperError::OverloadApplicationNoApplicable { .. },
                            ..
                        }
                    )
                })
                .count();
            failures += report.errors.len();
            bodies.record(body).unwrap();
        }
        assert_eq!(failures, 2);
        assert_eq!(rejected, 1);
        let index = ResolvedMemberIndex::build(&sources, &bodies, &arena, &store);
        let over = (text.find("= pick(i)").unwrap() + 2) as u32;
        let selected = index.call_instantiation_at(caller.source(), over).unwrap();
        assert_eq!(selected.origin, crate::core::TypeArgumentOrigin::Inferred);
        assert_eq!(
            selected.call.method,
            caller.classes()[0].methods().nth(1).unwrap().symbol
        );
        assert!(index.type_reference_at(caller.source(), over + 5).is_none());
        let bad = text.find("def bad").unwrap();
        for token in ["id[Item]", "pick[Item]"] {
            for (at, _) in text.match_indices(token) {
                let selected = index
                    .type_reference_at(caller.source(), (at + token.find('[').unwrap() + 1) as u32);
                assert_eq!(selected.is_some(), at < bad);
                if let Some(reference) = selected {
                    let call = index.call_at(caller.source(), at as u32).unwrap();
                    assert!(
                        matches!(reference.role,TypeReferenceRole::MethodTypeArgument {method,ordinal:0} if method==call.method)
                    );
                    assert_eq!(reference.symbol, provider.classes()[0].symbol);
                }
            }
        }
        let at = text.find("id[V]").unwrap() + 3;
        let reference = index.type_reference_at(caller.source(), at as u32).unwrap();
        let parameter = index.type_parameter_at(caller.source(), at as u32).unwrap();
        assert_eq!(reference.owner, Some(parameter.owner));
        assert_eq!(&*parameter.name, "V");
        let at = text.find("id[Int]").unwrap() + 3;
        assert!(
            index
                .type_reference_at(caller.source(), at as u32)
                .unwrap()
                .target
                .is_none()
        );
        for (at, _) in text.match_indices("new Box[Item]") {
            let class = index
                .type_reference_at(caller.source(), (at + 4) as u32)
                .unwrap();
            assert!(matches!(class.role, TypeReferenceRole::Construction { .. }));
            assert!(matches!(
                class.ty.kind,
                crate::SourceTypeKind::Applied { .. }
            ));
            let arg = index
                .type_reference_at(caller.source(), (at + 8) as u32)
                .unwrap();
            assert!(matches!(
                arg.role,
                TypeReferenceRole::ConstructorTypeArgument { ordinal: 0, .. }
            ));
            assert_eq!(arg.symbol, provider.classes()[0].symbol);
        }
    }
}

#[test]
fn navigation_and_references_cover_every_written_type_once_in_input_file_order() {
    let provider_text = "class Item; class Box[T](val value: T)";
    let text = "class Use { def id[U](x: U): U = x; def plain(i: Item): Item = i; def applied(b: Box[Item]): Box[Item] = b; def make(i: Item): Box[Item] = new Box[Item](i); def invoke(i: Item): Item = id[Item](i) }";
    for reverse in [false, true] {
        let mut store = SemanticStore::new();
        let defs = Definitions::bootstrap(&mut store);
        let mut packages = Packages::new();
        let provider = named(7, provider_text, &mut store, &mut packages);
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
        let mut arena = prepare_bodies(&sources, &mut store, defs, &packages);
        let (body, report) = sources
            .check_class_body(
                caller.classes()[0].symbol,
                &mut store,
                defs,
                &packages,
                &mut arena,
                NoResolver,
            )
            .into_parts();
        assert!(report.errors.is_empty(), "{report:?}");
        let mut bodies = crate::CheckedClassBodies::default();
        bodies.record(body).unwrap();
        let index = ResolvedMemberIndex::build(&sources, &bodies, &arena, &store);
        for (token, symbol) in [
            ("Item", provider.classes()[0].symbol),
            ("Box", provider.classes()[1].symbol),
        ] {
            let expected: Vec<_> = text.match_indices(token).map(|(i, _)| i as u32).collect();
            assert_eq!(
                index
                    .references_to(symbol)
                    .iter()
                    .map(|p| p.span().range().start())
                    .collect::<Vec<_>>(),
                expected
            );
            for at in expected {
                let site = index.symbol_at(caller.source(), at).unwrap();
                assert_eq!(site.symbol, symbol);
                assert_eq!(site.target.source, provider.source());
            }
        }
        assert_eq!(index.references_to(provider.classes()[0].symbol).len(), 10);
        let at = text.find("[U]").unwrap() as u32 + 1;
        let site = index.symbol_at(caller.source(), at).unwrap();
        assert_eq!(site.kind, crate::core::SymbolKind::TypeParameter);
        assert!(site.usage.is_none());
        assert_eq!(index.references_to(site.symbol).len(), 2);
        for span in index.references_to(site.symbol) {
            assert_eq!(
                index
                    .symbol_at(span.source(), span.span().range().start())
                    .unwrap()
                    .target,
                site.target
            );
        }
        let class_parameter = index
            .symbol_at(
                provider.source(),
                provider_text.find("[T]").unwrap() as u32 + 1,
            )
            .unwrap();
        assert_eq!(index.references_to(class_parameter.symbol).len(), 1);
    }
}

#[test]
fn references_preserve_cross_file_order_instead_of_numeric_source_order() {
    for reverse in [false, true] {
        let mut store = SemanticStore::new();
        let defs = Definitions::bootstrap(&mut store);
        let mut packages = Packages::new();
        let a_text = "class Item; class A { def a(x: Item): Item = x }";
        let b_text = "class B { def b(x: Item): Item = x }";
        let a = named(7, a_text, &mut store, &mut packages);
        let b = named(2, b_text, &mut store, &mut packages);
        let files = if reverse { [&b, &a] } else { [&a, &b] };
        let sources = NamedClassSources::new(files, &store).unwrap();
        let arena = prepare_bodies(&sources, &mut store, defs, &packages);
        let index = ResolvedMemberIndex::build(&sources, &Default::default(), &arena, &store);
        let expected: Vec<_> = files
            .into_iter()
            .flat_map(|file| {
                let (text, skip) = if file.source() == a.source() {
                    (a_text, 1)
                } else {
                    (b_text, 0)
                };
                text.match_indices("Item")
                    .skip(skip)
                    .map(move |(at, _)| (file.source(), at as u32))
            })
            .collect();
        assert_eq!(
            index
                .references_to(a.classes()[0].symbol)
                .iter()
                .map(|s| (s.source(), s.span().range().start()))
                .collect::<Vec<_>>(),
            expected
        );
    }
}
