use super::*;
use crate::{CheckedClassBodies, ResolvedMemberIndex};

fn analyze(files: &[(u32, &str)]) -> ResolvedMemberIndex {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let files: Vec<_> = files
        .iter()
        .map(|&(id, text)| named(id, text, &mut store, &mut packages))
        .collect();
    let sources = NamedClassSources::new(&files, &store).unwrap();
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
    ResolvedMemberIndex::build(&sources, &bodies, &arena, &store)
}

#[test]
fn explicit_generic_calls_navigate_to_the_exact_definition_and_references() {
    let provider = (
        7,
        "class Ops { def id[T](x: T): T = x }; class Other { def id[T](x: T): T = x }",
    );
    let text = "class Use { def a(o: Ops): Int = o.id[Int](42); def b(o: Ops): Int = o.id(7); def c(o: Other): Int = o.id[Int](2) }";
    for files in [[provider, (2, text)], [(2, text), provider]] {
        let index = analyze(&files);
        let source = SourceId::from_index(2);
        let calls: Vec<_> = ["id[Int](42)", "id(7)", "id[Int](2)"]
            .map(|token| {
                *index
                    .call_at(source, text.find(token).unwrap() as u32)
                    .unwrap()
            })
            .into();
        assert_eq!(calls[0].method, calls[1].method);
        assert_ne!(calls[0].method, calls[2].method);
        assert_eq!(calls[0].target.source, SourceId::from_index(7));
        assert_eq!(
            calls[0].target.name.start() as usize,
            provider.1.find("id[T]").unwrap()
        );
        assert_eq!(
            index.references_to(calls[0].method),
            [calls[0].origin, calls[1].origin]
        );
        for call in &calls {
            let (site, _) = index
                .symbol_info_at(source, call.origin.span().range().start())
                .unwrap();
            assert_eq!(site.symbol, call.method);
            assert_eq!(site.target, call.target);
            assert!(
                index
                    .call_at(source, call.origin.span().range().end())
                    .is_none()
            );
        }
    }
}

#[test]
fn each_generic_call_retains_its_own_substitution_and_the_original_declaration() {
    use crate::core::TypeArgumentOrigin;
    use crate::{SourceSymbolSignature, SourceTypeKind};
    let provider = (
        7,
        "class Ops { def id[T](x: T): T = x; def keep[T](a: T)(b: Int): T = a; def contextual[T](x: T)(using n: Int): T = x }",
    );
    let text = "class Use { def a(o: Ops): Int = o.id(42); def b(o: Ops): Boolean = o.id(true); def c(o: Ops): Int = o.id[Int](7); def d(o: Ops): Int = o.keep(8)(2); def e(o: Ops): Int = o.contextual(9)(using 1) }";
    for files in [[provider, (2, text)], [(2, text), provider]] {
        let index = analyze(&files);
        let source = SourceId::from_index(2);
        let mut ids = Vec::new();
        for (token, expected, origin, clauses) in [
            ("id(42)", "Int", TypeArgumentOrigin::Inferred, 1),
            ("id(true)", "Boolean", TypeArgumentOrigin::Inferred, 1),
            ("id[Int](7)", "Int", TypeArgumentOrigin::Explicit, 1),
            ("keep(8)", "Int", TypeArgumentOrigin::Inferred, 2),
            ("contextual(9)", "Int", TypeArgumentOrigin::Inferred, 2),
        ] {
            let offset = text.find(token).unwrap() as u32;
            let view = index
                .call_instantiation_at(source, offset)
                .unwrap_or_else(|| panic!("missing {token}"));
            ids.push(view.call.method);
            assert_eq!(view.origin, origin);
            assert_eq!(view.clauses.len(), clauses);
            assert_eq!(&*view.type_arguments[0].as_named().unwrap().name, expected);
            assert_eq!(
                &*view.clauses[0].parameters[0].ty.as_named().unwrap().name,
                expected
            );
            assert_eq!(&*view.result.as_named().unwrap().name, expected);
            let (_, declaration) = index.symbol_info_at(source, offset).unwrap();
            let SourceSymbolSignature::Method {
                ty,
                type_parameters,
                result,
                ..
            } = &declaration.signature
            else {
                panic!()
            };
            assert_eq!(*ty, view.binder);
            assert_eq!(type_parameters.len(), 1);
            assert!(
                matches!(result.kind,SourceTypeKind::Parameter { binder,index:0,.. } if binder==view.binder)
            );
            assert!(
                index
                    .call_instantiation_at(source, view.call.origin.span().range().end())
                    .is_none()
            );
        }
        assert_eq!(ids[0], ids[1]);
        assert_eq!(ids[0], ids[2]);
    }
}
