use super::*;
use crate::{CheckedClassBodies, ResolvedMemberIndex, SourceSymbolSignature, SourceTypeKind};

#[test]
fn retained_types_follow_the_exact_overload_in_both_file_orders() {
    let provider_text = "class Box[T]; class Ops(seed: Box[Int]) { def keep(x: Int): Box[Int] = seed; def keep(x: Boolean): Int = 0; def echo(x: Box[Int]): Box[Int] = x; def generic[T](x: T): T = x; def choose(flag: Boolean): Int | Boolean = if flag then 1 else false; def meet(x: Box[Int] & Ops): Int = 0 }";
    let caller_text = "class Use { def run(o: Ops, b: Box[Int]): Box[Int] = { val local = b; o.echo(local); o.keep(1) }; def number(o: Ops): Int = o.keep(true) }";
    for reverse in [false, true] {
        let (index, caller_id, provider_id, box_class, keep, generic) = {
            let mut store = SemanticStore::new();
            let defs = Definitions::bootstrap(&mut store);
            let mut packages = Packages::new();
            let provider = named(2, provider_text, &mut store, &mut packages);
            let caller = named(7, caller_text, &mut store, &mut packages);
            let files = if reverse {
                [&caller, &provider]
            } else {
                [&provider, &caller]
            };
            let sources = NamedClassSources::new(files, &store).unwrap();
            let mut arena = prepare_bodies(&sources, &mut store, defs, &packages);
            let mut bodies = CheckedClassBodies::default();
            for (_, class) in sources.classes() {
                let (body, report) = sources
                    .check_class_body(
                        class.symbol,
                        &mut store,
                        defs,
                        &packages,
                        &mut arena,
                        NoResolver,
                    )
                    .into_parts();
                assert!(report.errors.is_empty(), "{:?}", report.errors);
                bodies.record(body).unwrap();
            }
            let methods: Vec<_> = provider.classes()[1].methods().map(|m| m.symbol).collect();
            let index = ResolvedMemberIndex::build(&sources, &bodies, &arena, &store);
            (
                index,
                caller.source(),
                provider.source(),
                provider.classes()[0].symbol,
                methods[0],
                methods[3],
            )
        };
        let position = caller_text.find("keep(1)").unwrap() as u32;
        let (site, info) = index.symbol_info_at(caller_id, position).unwrap();
        assert_eq!(site.symbol, keep);
        let SourceSymbolSignature::Method {
            clauses,
            result,
            type_parameters,
            ..
        } = &info.signature
        else {
            panic!()
        };
        let params = &clauses[0].parameters;
        assert!(type_parameters.is_empty());
        assert_eq!(&*params[0].ty.as_named().unwrap().name, "Int");
        let SourceTypeKind::Applied {
            constructor,
            arguments,
        } = &result.kind
        else {
            panic!("{result:?}")
        };
        assert_eq!(constructor.as_named().unwrap().symbol, box_class);
        assert_eq!(&*arguments[0].as_named().unwrap().name, "Int");
        let help = index.call_signature_at(caller_id, position + 5).unwrap();
        assert_eq!(help.call.method, keep);
        assert!(std::ptr::eq(help.result, result));
        let (_, other) = index
            .symbol_info_at(caller_id, caller_text.find("keep(true)").unwrap() as u32)
            .unwrap();
        assert_ne!(info, other);
        let (_, echo) = index
            .symbol_info_at(caller_id, caller_text.find("echo(local)").unwrap() as u32)
            .unwrap();
        let SourceSymbolSignature::Method { clauses, .. } = &echo.signature else {
            panic!()
        };
        let parameters = &clauses[0].parameters;
        assert!(matches!(
            parameters[0].ty.kind,
            SourceTypeKind::Applied { .. }
        ));
        let (_, poly) = index
            .symbol_info_at(provider_id, provider_text.find("generic").unwrap() as u32)
            .unwrap();
        let SourceSymbolSignature::Method {
            ty,
            type_parameters,
            clauses,
            result,
        } = &poly.signature
        else {
            panic!()
        };
        let params = &clauses[0].parameters;
        assert_eq!(type_parameters.len(), 1);
        assert_eq!(
            (type_parameters[0].binder, type_parameters[0].index),
            (*ty, 0)
        );
        assert_eq!(&*type_parameters[0].low.as_named().unwrap().name, "Nothing");
        for t in [&params[0].ty, result] {
            assert!(
                matches!(t.kind, SourceTypeKind::Parameter { binder, index: 0, .. } if binder == *ty)
            );
        }
        assert_eq!(
            index
                .symbol_at(provider_id, provider_text.find("generic").unwrap() as u32)
                .unwrap()
                .symbol,
            generic
        );
        for (name, union) in [("choose", true), ("meet", false)] {
            let (_, info) = index
                .symbol_info_at(provider_id, provider_text.find(name).unwrap() as u32)
                .unwrap();
            let SourceSymbolSignature::Method {
                result, clauses, ..
            } = &info.signature
            else {
                panic!()
            };
            let parameters = &clauses[0].parameters;
            let kind = if union {
                &result.kind
            } else {
                &parameters[0].ty.kind
            };
            assert_eq!(matches!(kind, SourceTypeKind::Union { .. }), union);
            assert_eq!(matches!(kind, SourceTypeKind::Intersection { .. }), !union);
        }
        let (_, local) = index
            .symbol_info_at(caller_id, caller_text.find("local =").unwrap() as u32)
            .unwrap();
        assert!(
            matches!(&local.signature, SourceSymbolSignature::Value(t) if matches!(t.kind, SourceTypeKind::Applied { .. }))
        );
    }
}

#[test]
fn provisional_signatures_share_structural_views_without_instantiating_generic_methods() {
    for call in ["o.pick(", "o.identity(", "new Holder("] {
        let mut store = SemanticStore::new();
        let defs = Definitions::bootstrap(&mut store);
        let mut packages = Packages::new();
        let provider = named(
            2,
            "class Box[T]; class Holder(x: Box[Int]); class Ops(seed: Box[Int]) { def pick(x: Int): Box[Int] = seed; def identity[T](x: T): T = x }",
            &mut store,
            &mut packages,
        );
        let sources = NamedClassSources::new([&provider], &store).unwrap();
        prepare_bodies(&sources, &mut store, defs, &packages);
        let source = SourceId::from_index(7);
        let text = format!("class Use {{ def run(o: Ops): Any = {call}");
        let parsed = crate::parse_source(source, &text, Default::default())
            .unwrap()
            .bind(&mut store.names);
        let index = crate::IncompleteCallIndex::build(
            &sources,
            [("Use.scala", parsed)],
            store,
            defs,
            packages,
        );
        let cursor = text.len() as u32;
        match call {
            "o.pick(" => {
                let help = index.at(source, cursor).unwrap();
                assert!(matches!(
                    help.candidates[0].result.kind,
                    SourceTypeKind::Applied { .. }
                ));
            }
            "o.identity(" => assert!(index.at(source, cursor).is_none()),
            _ => {
                let help = index.primary_constructor_at(source, cursor).unwrap();
                assert!(matches!(
                    help.parameters[0].ty.kind,
                    SourceTypeKind::Applied { .. }
                ));
            }
        }
    }
}
