//! Function and tuple type occurrences through the sole public dotty dependency.
use dotty::core::{AstArena, Definitions, NoResolver, Packages, SemanticStore, SourceId};
use dotty::{
    CheckedClassBodies, ClassHeaderBindings, ClassHeaderPhase, MemberSignaturePhase,
    NamedClassSources, ResolvedMemberIndex, SemanticDiagnostic, parse_source,
};

const OPS: SourceId = SourceId::from_index(7);
const USE: SourceId = SourceId::from_index(2);
type Analysis = (
    ResolvedMemberIndex,
    Vec<SemanticDiagnostic>,
    Vec<dotty::PreparationDiagnostic>,
    dotty::core::SymbolId,
);
fn analyze(provider: &str, caller: &str, reverse: bool) -> Analysis {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let mut files = [
        (SourceId::from_index(9), "ScalaShapes.scala", SCALA),
        (
            SourceId::from_index(11),
            "Decoy.scala",
            "package other\nclass A; class B; class C; class D; class Box[T]",
        ),
        (OPS, "Model.scala", provider),
        (USE, "Use.scala", caller),
    ];
    if reverse {
        files.reverse();
    }
    let mut units = Vec::new();
    let mut preparation = Vec::new();
    for (source, filename, text) in files {
        let parsed = parse_source(source, text, Default::default())
            .unwrap()
            .bind(&mut store.names);
        let (file, diagnostics) = parsed
            .prepare_classes_recovering_calls(filename, &mut store, &mut packages)
            .into_parts();
        preparation.extend(diagnostics);
        units.push(file.unwrap());
    }
    let provider = units.iter().find(|f| f.source() == OPS).unwrap();
    let package = provider
        .index()
        .symbol_at(OPS, provider.named().syntax().root)
        .unwrap();
    let sources = NamedClassSources::new(&units, &store).unwrap();
    let mut arena = AstArena::new();
    let mut bindings = ClassHeaderBindings::default();
    let mut headers = ClassHeaderPhase::prepare(
        &sources,
        &mut store,
        defs,
        &packages,
        &mut arena,
        &mut bindings,
    );
    headers.complete_all();
    let headers = headers.finish();
    assert!(headers.failures.is_empty() && headers.blockages.is_empty());
    let selection = sources
        .member_signatures(headers.ready.iter().copied(), &store)
        .unwrap();
    let mut signatures = MemberSignaturePhase::new(&selection, &mut store, defs, &packages);
    signatures.complete_all(NoResolver);
    let (signatures, work) = signatures.finish_with_body_work();
    assert!(signatures.blockages.is_empty());
    let mut bodies = CheckedClassBodies::default();
    let mut diagnostics: Vec<_> = signatures
        .failures
        .into_iter()
        .map(|f| f.into_semantic_diagnostic(&sources))
        .collect();
    for class in headers.ready {
        let (body, report) = work.check(class, &mut store, defs, &packages, &mut arena, NoResolver);
        diagnostics.extend(report.into_semantic_diagnostics(&sources));
        bodies.record(body).unwrap();
    }
    let checked =
        ResolvedMemberIndex::build_with_headers(&sources, &bodies, &bindings, &arena, &store);
    (checked, diagnostics, preparation, package)
}

const SCALA: &str = "package scala\nclass Function0[R]; class Function1[A, R]; class Function2[A, B, R]; class Function4[A, B, C, D, R]; class Tuple2[A, B]; class Tuple4[A, B, C, D]";
const MODEL: &str = "package model\nclass A; class B; class C; class D; class Box[T]";
const CALLER: &str = "package model\nclass Use(input: model.A => model.B, pair: (model.A, model.B)) { val field: model.A => model.B = input; val tuple: (model.A, model.B) = pair; def id[T](x: T): T = x; def id(x: Boolean): Int = 0; def only[T](x: T): T = x; def copy(x: model.A => model.B): model.A => model.B = { /* 😀 */ var local: model.A => model.B = x; only[model.A => model.B](local) }; def pairCopy(x: (model.A, model.B)): (model.A, model.B) = { val saved: (model.A, model.B) = x; id[(model.A, model.B)](saved) }; def four(f: (model.A, model.B, model.C, model.D) => model.A): Int = 1; def context(f: (model.A, model.B) ?=> model.C): Int = 1; def nested(f: Box[((model.A, model.B), model.C => model.D)]): Int = 1; def make(): Int = { new Box[model.A => model.B](); new Box[(model.A, model.B)](); 7 } }";

#[test]
fn written_function_and_tuple_components_keep_canonical_symbols_owned_types_and_roles() {
    for reverse in [false, true] {
        let (index, errors, preparation, package) = analyze(MODEL, CALLER, reverse);
        assert!(errors.is_empty() && preparation.is_empty(), "{errors:?}");
        for name in ["A", "B", "C", "D"] {
            let canonical = index
                .symbol_at(
                    OPS,
                    MODEL.find(&format!("class {name}")).unwrap() as u32 + 6,
                )
                .unwrap();
            let expected: Vec<_> = CALLER
                .match_indices(&format!("model.{name}"))
                .map(|(at, _)| at as u32 + 6)
                .collect();
            for &at in &expected {
                let r = index
                    .type_reference_at(USE, at)
                    .unwrap_or_else(|| panic!("missing {name} at {at}"));
                assert_eq!(r.symbol, canonical.symbol);
                assert_eq!(r.owner, Some(package));
                assert_eq!(r.target.unwrap().source, OPS);
                assert_eq!(r.ty.as_named().unwrap().symbol, canonical.symbol);
                assert_eq!(index.symbol_at(USE, at).unwrap().symbol, canonical.symbol);
                assert_eq!(
                    r.origin.span().range(),
                    dotty::core::TextRange::new(at, at + 1).unwrap()
                );
            }
            assert_eq!(
                index
                    .references_to(canonical.symbol)
                    .iter()
                    .filter(|s| s.source() == USE)
                    .map(|s| s.span().range().start())
                    .collect::<Vec<_>>(),
                expected
            );
        }
        for (needle, role) in [
            ("input:", "constructor"),
            ("field:", "field"),
            ("local:", "local"),
            ("only[model.", "method"),
            ("new Box[", "allocation"),
        ] {
            let start = CALLER.find(needle).unwrap();
            let at = start + CALLER[start..].find("model.A").unwrap() + 6;
            assert!(
                match index.type_reference_at(USE, at as u32).unwrap().role {
                    dotty::TypeReferenceRole::ConstructorParameter { .. } => role == "constructor",
                    dotty::TypeReferenceRole::Field { .. } => role == "field",
                    dotty::TypeReferenceRole::Local { .. } => role == "local",
                    dotty::TypeReferenceRole::MethodTypeArgument { ordinal: 0, .. } =>
                        role == "method",
                    dotty::TypeReferenceRole::ConstructorTypeArgument { ordinal: 0, .. } =>
                        role == "allocation",
                    _ => false,
                }
            );
        }
        let nested = CALLER.find("Box[((").unwrap() as u32;
        let dotty::SourceTypeKind::Applied { arguments, .. } =
            &index.type_reference_at(USE, nested).unwrap().ty.kind
        else {
            panic!()
        };
        let dotty::SourceTypeKind::Applied {
            constructor,
            arguments,
        } = &arguments[0].kind
        else {
            panic!()
        };
        assert_eq!(constructor.as_named().unwrap().name.as_ref(), "Tuple2");
        for (ty, name) in arguments.iter().zip(["Tuple2", "Function1"]) {
            let dotty::SourceTypeKind::Applied {
                constructor,
                arguments,
            } = &ty.kind
            else {
                panic!()
            };
            assert_eq!(constructor.as_named().unwrap().name.as_ref(), name);
            assert_eq!(arguments.len(), 2);
        }
        for (at, _) in CALLER
            .char_indices()
            .filter(|(_, c)| matches!(c, '(' | ')' | ',' | '?' | '=' | '>'))
        {
            assert!(index.type_reference_at(USE, at as u32).is_none());
        }
        for name in [
            "Function0",
            "Function1",
            "Function2",
            "Function4",
            "Tuple2",
            "Tuple4",
        ] {
            let symbol = index
                .symbol_at(SourceId::from_index(9), SCALA.find(name).unwrap() as u32)
                .unwrap()
                .symbol;
            assert!(index.references_to(symbol).is_empty());
        }
        let at = CALLER.find("id[(model.A,").unwrap() as u32;
        let call = index.call_instantiation_at(USE, at).unwrap();
        let dotty::SourceTypeKind::Applied {
            constructor,
            arguments,
        } = &call.type_arguments[0].kind
        else {
            panic!()
        };
        assert_eq!(constructor.as_named().unwrap().name.as_ref(), "Tuple2");
        assert_eq!(arguments.len(), 2);
    }
}

#[test]
fn function_and_tuple_views_rebuild_after_failures_repair_and_package_or_shape_edits() {
    for reverse in [false, true] {
        let (old, errors, _, _) = analyze(MODEL, CALLER, reverse);
        assert!(errors.is_empty(), "{errors:?}");
        let local = CALLER.find("local:").unwrap();
        let at = (local + CALLER[local..].find("model.B").unwrap() + 6) as u32;
        let snapshot = old.type_reference_at(USE, at).unwrap().clone();
        let broken = CALLER.replace(
            "local: model.A => model.B",
            "local: model.A => model.Missing",
        );
        let (failed, errors, preparation, _) = analyze(MODEL, &broken, reverse);
        assert!(preparation.is_empty());
        let [diagnostic] = errors.as_slice() else {
            panic!("{errors:?}")
        };
        let dotty::SemanticIssue::Typing(report) = &diagnostic.issue else {
            panic!()
        };
        assert!(matches!(
            report.error(),
            dotty::typer::TyperError::TypeNameNotFound { .. }
        ));
        let span = report.location().unwrap().span().range();
        assert_eq!(
            &broken[span.start() as usize..span.end() as usize],
            "model.Missing"
        );
        assert!(failed.type_reference_at(USE, at).is_none());
        assert!(
            failed
                .type_reference_at(USE, CALLER.find("model.B").unwrap() as u32 + 6)
                .is_some()
        );
        let wrong = CALLER.replace("](local)", "](true)");
        let (failed, errors, _, _) = analyze(MODEL, &wrong, reverse);
        let [diagnostic] = errors.as_slice() else {
            panic!("{errors:?}")
        };
        let dotty::SemanticIssue::Typing(report) = &diagnostic.issue else {
            panic!()
        };
        let dotty::typer::TyperError::ApplicationArgumentTypeMismatch {
            argument_index: 0,
            actual_description,
            expected_description,
            ..
        } = report.error()
        else {
            panic!("{:?}", report.error())
        };
        assert_eq!(actual_description.as_ref(), "Boolean");
        assert_eq!(expected_description.as_ref(), "Function1[A, B]");
        let span = report.location().unwrap().span().range();
        assert_eq!(&wrong[span.start() as usize..span.end() as usize], "true");
        assert!(failed.type_reference_at(USE, at).is_none());
        assert_eq!(old.type_reference_at(USE, at), Some(&snapshot));
        let (repaired, errors, _, _) = analyze(MODEL, CALLER, reverse);
        assert!(errors.is_empty());
        let r = repaired.type_reference_at(USE, at).unwrap();
        assert_eq!(r.origin, snapshot.origin);
        let canonical = repaired
            .symbol_at(OPS, MODEL.find("class B").unwrap() as u32 + 6)
            .unwrap()
            .symbol;
        assert_eq!(r.symbol, canonical);
        let changed = CALLER.replace(
            "f: (model.A, model.B) ?=> model.C",
            "f: (other.A, other.B, other.C, other.D)",
        );
        let (edited, errors, _, _) = analyze(MODEL, &changed, reverse);
        assert!(errors.is_empty(), "{errors:?}");
        let at = changed.find("other.A").unwrap() as u32 + 6;
        assert_eq!(
            edited
                .type_reference_at(USE, at)
                .unwrap()
                .target
                .unwrap()
                .source,
            SourceId::from_index(11)
        );
        let context = edited
            .symbol_info_at(USE, changed.find("context(").unwrap() as u32)
            .unwrap()
            .1;
        let dotty::SourceSymbolSignature::Method { clauses, .. } = &context.signature else {
            panic!()
        };
        let dotty::SourceTypeKind::Applied {
            constructor,
            arguments,
        } = &clauses[0].parameters[0].ty.kind
        else {
            panic!()
        };
        assert_eq!(constructor.as_named().unwrap().name.as_ref(), "Tuple4");
        assert_eq!(arguments.len(), 4);
        assert_eq!(
            old.type_reference_at(USE, snapshot.origin.span().range().start()),
            Some(&snapshot)
        );
    }
}
