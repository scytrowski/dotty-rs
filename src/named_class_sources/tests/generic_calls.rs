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

#[test]
fn generic_argument_bindings_and_signature_help_use_the_actual_clause_types() {
    let provider = (
        7,
        "class Ops { def id[T](x: T): T = x; def keep[T](a: T)(b: Int, c: Int)(using d: Int): T = a; def choose[T <: Int](x: T): T = x; def choose(x: Boolean): Int = 0 }",
    );
    let text = "class Use { def a(o: Ops): Int = o.id(42); def b(o: Ops): Boolean = o.id[Boolean](true); def c(o: Ops): Int = o.keep(7)(2,3)(using 4); def d(o: Ops): Int = o.keep[Int](8)(5,6)(using 9); def e(o: Ops): Int = o.choose(10); def f(o: Ops): Int = o.choose(true); def nested(o: Ops): Int = o.id(o.id(11)) }";
    for files in [[provider, (2, text)], [(2, text), provider]] {
        let index = analyze(&files);
        let source = SourceId::from_index(2);
        for (token, clause, ordinal, expected, generic) in [
            ("42)", 0, 0, "Int", true),
            ("Boolean](true", 0, 0, "Boolean", true),
            ("7)", 0, 0, "Int", true),
            ("2,", 1, 0, "Int", true),
            ("3)", 1, 1, "Int", true),
            ("4)", 2, 0, "Int", true),
            ("8)", 0, 0, "Int", true),
            ("5,", 1, 0, "Int", true),
            ("6)", 1, 1, "Int", true),
            ("9)", 2, 0, "Int", true),
            ("10)", 0, 0, "Int", true),
            ("choose(true", 0, 0, "Boolean", false),
            ("11)", 0, 0, "Int", true),
        ] {
            let start = text.find(token).unwrap();
            let cursor = start
                + if token.contains("true") {
                    token.find("true").unwrap()
                } else {
                    0
                };
            let help = index
                .call_signature_at(source, cursor as u32)
                .unwrap_or_else(|| panic!("missing {token}"));
            assert_eq!(
                (help.active_clause, help.active_parameter),
                (clause, Some(ordinal))
            );
            assert_eq!(
                &*help.parameters[ordinal].ty.as_named().unwrap().name,
                expected
            );
            assert_eq!(help.instantiation.is_some(), generic);
            if let Some(view) = help.instantiation {
                assert_eq!(help.ty, view.callable);
                assert_ne!(help.ty, view.binder);
                assert!(std::ptr::eq(help.clauses, &*view.clauses));
                assert!(std::ptr::eq(help.result, &view.result));
            }
            let args = index
                .call_clause_arguments_at(source, cursor as u32)
                .unwrap();
            assert_eq!(args.call.method, help.call.method);
            let formal = args.written[ordinal].parameter;
            assert_eq!(
                (formal.method, formal.clause, formal.ordinal),
                (help.call.method, clause, ordinal)
            );
            assert_eq!(formal.target.source, SourceId::from_index(7));
            assert_eq!(
                index.parameter_at(formal.target.source, formal.target.name.start()),
                Some(formal)
            );
        }
    }
}

#[test]
fn a_generic_call_rejects_another_uses_evidence_and_missing_evidence() {
    use crate::core::{SourceTypedIndex, TreeKind};
    for (first, second) in [("id(42)", "id(7)"), ("id[Int](42)", "id[Int](7)")] {
        let text = format!(
            "class C {{ def id[T](x: T): T = x; def a(): Int = {first}; def b(): Int = {second} }}"
        );
        let mut store = SemanticStore::new();
        let defs = Definitions::bootstrap(&mut store);
        let mut packages = Packages::new();
        let file = named(7, &text, &mut store, &mut packages);
        let sources = NamedClassSources::new([&file], &store).unwrap();
        let mut arena = prepare_bodies(&sources, &mut store, defs, &packages);
        let (body, report) = sources
            .check_class_body(
                file.classes()[0].symbol,
                &mut store,
                defs,
                &packages,
                &mut arena,
                NoResolver,
            )
            .into_parts();
        assert!(report.errors.is_empty());
        let mut bodies = CheckedClassBodies::default();
        bodies.record(body).unwrap();
        let bindings = bodies.bindings(file.classes()[0].symbol).unwrap();
        let calls: Vec<_> = [&first, &second]
            .into_iter()
            .map(|token| {
                file.named()
                    .syntax()
                    .call_names
                    .call_at(text.find(*token).unwrap() as u32)
                    .unwrap()
            })
            .collect();
        let function = |tree| {
            let TreeKind::Apply(call) = &file.ast().get(tree).kind else {
                panic!()
            };
            bindings.get(file.source(), call.function).unwrap()
        };
        let other = bindings
            .method_instantiation(function(calls[1]))
            .unwrap()
            .clone();
        let original = bindings.method_instantiation(function(calls[0])).unwrap();
        assert_eq!(
            (original.binder, &original.arguments),
            (other.binder, &other.arguments)
        );
        assert_ne!(original.function, other.function);
        let check = |bindings| {
            crate::source_call_bindings::checked_application(
                calls[0],
                file.source(),
                file.ast(),
                &arena,
                bindings,
                &store,
            )
            .is_some()
        };
        assert!(check(bindings));
        let mut forged = bindings.clone();
        forged.record_method_instantiation(function(calls[0]), other);
        assert!(!check(&forged));
        let mut missing = SourceTypedIndex::new();
        for (tree, _) in file.ast().iter() {
            if let Some(typed) = bindings.get(file.source(), tree) {
                missing.insert(file.source(), tree, typed).unwrap();
            }
        }
        assert!(!check(&missing));
        assert!(check(bindings));
    }
}
