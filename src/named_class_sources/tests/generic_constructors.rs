use super::*;
use crate::ClassBodyError;
use crate::core::TreeKind;

#[test]
fn explicit_generic_allocations_type_across_files_in_both_orders() {
    for reverse in [false, true] {
        let mut store = SemanticStore::new();
        let defs = Definitions::bootstrap(&mut store);
        let mut packages = Packages::new();
        let box_file = named(7, "class Box[T](val value: T)", &mut store, &mut packages);
        let text = "class Use { def number(): Box[Int] = new Box[Int](7); def flag(): Box[Boolean] = new Box[Boolean](true); def read(): Int = new Box[Int](7).value; def bad(): Box[Int] = new Box[Int](false) }";
        let use_file = named(2, text, &mut store, &mut packages);
        let files = if reverse {
            [&use_file, &box_file]
        } else {
            [&box_file, &use_file]
        };
        let sources = NamedClassSources::new(files, &store).unwrap();
        let mut arena = prepare_generic_sources(&sources, &mut store, defs, &packages);
        let (_, report) = sources
            .check_class_body(
                use_file.classes()[0].symbol,
                &mut store,
                defs,
                &packages,
                &mut arena,
                NoResolver,
            )
            .into_parts();
        let [ClassBodyError::Member { error, .. }] = report.errors.as_slice() else {
            panic!("{report:?}")
        };
        assert!(
            matches!(error, TyperError::ApplicationArgumentTypeMismatch { argument_index:0, expected, .. } if *expected == defs.int),
            "{error:?}"
        );
        let span = crate::typer_error_span(error, use_file.ast()).unwrap();
        assert_eq!(span.source(), use_file.source());
        let range = span.span().range();
        assert_eq!(&text[range.start() as usize..range.end() as usize], "false");
    }
}

#[test]
fn foreign_generic_constructor_keeps_bound_and_arity_errors_typed() {
    for reverse in [false, true] {
        let mut store = SemanticStore::new();
        let defs = Definitions::bootstrap(&mut store);
        let mut packages = Packages::new();
        let provider = named(
            7,
            "class Limited[T <: Int](val value: T)",
            &mut store,
            &mut packages,
        );
        let text = "class Use { def bound(): Any = new Limited[Boolean](false); def arity(): Any = new Limited[Int, Boolean](7) }";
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
        let mut arena = prepare_generic_sources(&sources, &mut store, defs, &packages);
        let (_, report) = sources
            .check_class_body(
                caller.classes()[0].symbol,
                &mut store,
                defs,
                &packages,
                &mut arena,
                NoResolver,
            )
            .into_parts();
        let [
            ClassBodyError::Member { error: bound, .. },
            ClassBodyError::Member { error: arity, .. },
        ] = report.errors.as_slice()
        else {
            panic!("{report:?}")
        };
        assert!(
            matches!(bound, TyperError::ConstructorTypeArgumentBoundViolation { constructor, parameter_index:0, argument, bound, .. } if *constructor == provider.classes()[0].constructor && *argument==defs.boolean && *bound==defs.int),
            "{bound:?}"
        );
        let span = crate::typer_error_span(bound, caller.ast()).unwrap();
        let range = span.span().range();
        assert_eq!(
            &text[range.start() as usize..range.end() as usize],
            "Boolean"
        );
        assert!(crate::typer_error_span_with(bound, |_| None).is_none());
        assert!(
            matches!(arity, TyperError::ConstructorTargetGenericArityMismatch { class, expected:1, actual:2 } if *class == provider.classes()[0].symbol),
            "{arity:?}"
        );
    }
}

fn prepare_generic_sources(
    sources: &NamedClassSources<'_>,
    store: &mut SemanticStore,
    defs: Definitions,
    packages: &Packages,
) -> AstArena<Typed> {
    let mut arena = AstArena::new();
    let mut bindings = ClassHeaderBindings::default();
    let mut phase =
        crate::ClassHeaderPhase::prepare(sources, store, defs, packages, &mut arena, &mut bindings);
    phase.complete_all();
    let report = phase.finish();
    assert!(
        report.failures.is_empty() && report.blockages.is_empty(),
        "{report:?}"
    );
    let selection = sources.member_signatures(report.ready, store).unwrap();
    let mut phase = crate::MemberSignaturePhase::new(&selection, store, defs, packages);
    phase.complete_all(NoResolver);
    let report = phase.finish();
    assert!(
        report.failures.is_empty() && report.blockages.is_empty(),
        "{report:?}"
    );
    arena
}

#[test]
fn inferred_construction_evidence_survives_extraction_and_merge_in_both_orders() {
    for reverse in [false, true] {
        let mut store = SemanticStore::new();
        let defs = Definitions::bootstrap(&mut store);
        let mut packages = Packages::new();
        let provider = named(7, "class Box[T](val value: T)", &mut store, &mut packages);
        let text = "class Use { def explicit(): Any = new Box[Int](7); def inferred(): Any = new Box(true); def read(): Int = new Box(7).value; def bad(): Any = new Box[Int](false) }";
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
        let mut arena = prepare_generic_sources(&sources, &mut store, defs, &packages);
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
        assert_eq!(report.errors.len(), 1, "{report:?}");
        let bindings = body.bindings().unwrap();
        let mut merged = crate::core::SourceTypedIndex::new();
        merged.merge(bindings.clone()).unwrap();
        merged.merge(bindings.clone()).unwrap();
        let mut observed = Vec::new();
        for (tree, node) in caller.ast().iter() {
            let TreeKind::Apply(call) = &node.kind else {
                continue;
            };
            let Some(callee) = bindings.get(caller.source(), call.function) else {
                assert!(bindings.get(caller.source(), tree).is_none());
                continue;
            };
            let evidence = bindings.constructor_instantiation(callee).unwrap();
            assert_eq!(merged.constructor_instantiation(callee), Some(evidence));
            assert_eq!(evidence.constructor, provider.classes()[0].constructor);
            let crate::core::Type::Method(method) = store.types.get(evidence.callable) else {
                panic!()
            };
            assert_eq!(method.params[0].ty, evidence.arguments[0]);
            let (
                crate::core::Type::Applied {
                    tycon: left,
                    args: a,
                },
                crate::core::Type::Applied {
                    tycon: right,
                    args: b,
                },
            ) = (
                store.types.get(method.result),
                store.types.get(evidence.instance),
            )
            else {
                panic!()
            };
            assert_eq!(a, b);
            assert_eq!(
                store.types.get(*left).reference_symbol(),
                store.types.get(*right).reference_symbol()
            );
            assert_eq!(arena.get(evidence.allocation).ty, evidence.instance);
            assert_eq!(
                store.symbols.info(evidence.constructor),
                &crate::core::SymbolInfo::Complete(evidence.binder)
            );
            observed.push((evidence.origin, evidence.arguments.to_vec()));
        }
        assert_eq!(
            observed,
            vec![
                (crate::core::TypeArgumentOrigin::Explicit, vec![defs.int]),
                (
                    crate::core::TypeArgumentOrigin::Inferred,
                    vec![defs.boolean]
                ),
                (crate::core::TypeArgumentOrigin::Inferred, vec![defs.int])
            ]
        );
    }
}
