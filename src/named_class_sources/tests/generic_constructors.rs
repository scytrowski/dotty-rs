use super::*;
use crate::ClassBodyError;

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
