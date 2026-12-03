//! Parameter modes and shared diagnostics through the sole dotty dependency.
use dotty::core::{AstArena, Definitions, NoResolver, Packages, SemanticStore, SourceId};
use dotty::{
    CheckedClassBodies, ClassHeaderBindings, ClassHeaderPhase, IncompleteCallIndex,
    MemberSignaturePhase, NamedClassSources, ResolvedMemberIndex, SemanticDiagnostic, parse_source,
};

const OPS: SourceId = SourceId::from_index(7);
const USE: SourceId = SourceId::from_index(2);
type Analysis = (
    ResolvedMemberIndex,
    IncompleteCallIndex,
    Vec<SemanticDiagnostic>,
    Vec<dotty::PreparationDiagnostic>,
    String,
);
fn analyze(provider: &str, caller: &str, reverse: bool) -> Analysis {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let mut files = [
        (
            SourceId::from_index(11),
            "Decoy.scala",
            "package other\nclass Item",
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
    let pending = IncompleteCallIndex::from_named_sources(&sources, store, defs, packages);
    (
        checked,
        pending,
        diagnostics,
        preparation,
        caller.to_owned(),
    )
}

const MODEL: &str = "package model\nclass Item; class Box[T]; class Ops { def force(value: => Item): Item = value; def many(values: Box[Item]*): Int = 1; def take(a: Int, b: => Int, c: Boolean, d: => Int): Int = b; def generic[T](value: => T): Int = 1; def repeated[T](values: T*): Int = 1 }";
const CALLER: &str = "package model\nclass Use { def copy(o: Ops, value: Item): Item = o.force(value); def run(o: Ops): Int = { /* 😀 */ o.take(1, 2, true, 4) } }";

#[test]
fn parameter_modes_and_checked_call_bindings_outlive_the_session_in_both_source_orders() {
    for reverse in [false, true] {
        let (index, _, errors, preparation, _) = analyze(MODEL, CALLER, reverse);
        assert!(errors.is_empty() && preparation.is_empty(), "{errors:?}");
        let method = |name| {
            index
                .symbol_info_at(OPS, MODEL.find(name).unwrap() as u32)
                .unwrap()
                .1
        };
        let dotty::SourceSymbolSignature::Method { clauses, .. } = &method("force(").signature
        else {
            panic!()
        };
        let lazy = &clauses[0].parameters[0];
        assert!(!lazy.varargs);
        let dotty::SourceTypeKind::ByName { result } = &lazy.ty.kind else {
            panic!()
        };
        assert_eq!(result.as_named().unwrap().name.as_ref(), "Item");
        let dotty::SourceSymbolSignature::Method { clauses, .. } = &method("many(").signature
        else {
            panic!()
        };
        let repeated = &clauses[0].parameters[0];
        assert!(repeated.varargs);
        let dotty::SourceTypeKind::Applied {
            constructor,
            arguments,
        } = &repeated.ty.kind
        else {
            panic!()
        };
        assert_eq!(constructor.as_named().unwrap().name.as_ref(), "Box");
        assert_eq!(arguments[0].as_named().unwrap().name.as_ref(), "Item");
        let at = MODEL.find("values: Box[Item]*").unwrap() as u32;
        let parameter = index.parameter_at(OPS, at).unwrap();
        let value = index.symbol_info_at(OPS, at).unwrap().1;
        let dotty::SourceSymbolSignature::Value(ty) = &value.signature else {
            panic!()
        };
        let dotty::SourceTypeKind::Repeated { element } = &ty.kind else {
            panic!()
        };
        assert_eq!(**element, repeated.ty);
        assert_ne!(ty.ty, element.ty);
        let item = index
            .symbol_at(OPS, MODEL.find("class Item").unwrap() as u32 + 6)
            .unwrap()
            .symbol;
        for (byte, _) in MODEL.match_indices("Item") {
            if byte == MODEL.find("Item").unwrap() {
                continue;
            }
            let r = index.type_reference_at(OPS, byte as u32).unwrap();
            assert_eq!(r.symbol, item);
            assert_eq!(r.ty.as_named().unwrap().symbol, item);
        }
        let star = MODEL.find("Box[Item]*").unwrap() as u32 + 9;
        assert!(index.symbol_at(OPS, star).is_none());
        assert!(index.type_reference_at(OPS, star).is_none());
        let generic = method("repeated[");
        let dotty::SourceSymbolSignature::Method { ty, clauses, .. } = &generic.signature else {
            panic!()
        };
        assert!(clauses[0].parameters[0].varargs);
        assert!(
            matches!(clauses[0].parameters[0].ty.kind, dotty::SourceTypeKind::Parameter { binder, index: 0, .. } if binder == *ty)
        );
        let call = CALLER.find("take(1").unwrap() as u32;
        let help = index.call_signature_at(USE, call + 17).unwrap();
        assert_eq!(help.active_parameter, Some(3));
        assert!(matches!(
            help.parameters[3].ty.kind,
            dotty::SourceTypeKind::ByName { .. }
        ));
        let binding = index.call_arguments_at(USE, call).unwrap();
        assert_eq!(
            binding
                .written
                .iter()
                .map(|w| w.ordinal)
                .collect::<Vec<_>>(),
            [0, 1, 2, 3]
        );
        assert_eq!(
            parameter.method,
            index
                .symbol_at(OPS, MODEL.find("many(").unwrap() as u32)
                .unwrap()
                .symbol
        );
        let unfinished = "package model\nclass Use { def run(o: Ops): Int = o.take(1, 2, true,\n}";
        let (_, pending, _, preparation, _) = analyze(MODEL, unfinished, reverse);
        assert!(!preparation.is_empty());
        let cursor = unfinished.find("o.take(1, 2, true,").unwrap() as u32
            + "o.take(1, 2, true,".len() as u32;
        let help = pending.at(USE, cursor).unwrap();
        assert_eq!(help.candidates[0].active_parameter, Some(3));
        assert!(matches!(
            help.candidates[0].parameters[3].ty.kind,
            dotty::SourceTypeKind::ByName { .. }
        ));
        let unfinished = unfinished.replace("o.take(1, 2, true,", "o.many(");
        let (_, pending, _, _, _) = analyze(MODEL, &unfinished, reverse);
        let cursor = unfinished.find("o.many(").unwrap() as u32 + 7;
        assert!(pending.at(USE, cursor).is_none());
    }
}

#[test]
fn mode_failures_keep_typed_payloads_exact_locations_and_independent_declarations_until_repair() {
    for reverse in [false, true] {
        let (old, _, errors, _, _) = analyze(MODEL, CALLER, reverse);
        assert!(errors.is_empty());
        let declaration = MODEL.find("many(").unwrap() as u32;
        let snapshot = old.symbol_info_at(OPS, declaration).unwrap().1.clone();
        for (expression, code, message, variant) in [
            (
                "o.many(1)",
                "typer.varargs_application_parameter_deferred",
                "Calls with repeated parameters are not supported yet",
                0,
            ),
            (
                "o.generic(1)",
                "typer.unsupported_polymorphic_application_shape",
                "This polymorphic application shape is not supported yet",
                1,
            ),
            (
                "o.take(1, false, true, 4)",
                "typer.application_argument_type_mismatch",
                "Expected Int, found Boolean",
                2,
            ),
        ] {
            let text = CALLER.replace("o.take(1, 2, true, 4)", expression);
            let (index, _, errors, preparation, _) = analyze(MODEL, &text, reverse);
            assert!(preparation.is_empty());
            let [diagnostic] = errors.as_slice() else {
                panic!("{errors:?}")
            };
            let dotty::SemanticIssue::Typing(report) = &diagnostic.issue else {
                panic!()
            };
            assert!(matches!(
                (variant, report.error()),
                (
                    0,
                    dotty::typer::TyperError::VarargsApplicationParameterDeferred {
                        parameter_index: 0,
                        ..
                    },
                ) | (
                    1,
                    dotty::typer::TyperError::UnsupportedPolymorphicApplicationShape { .. }
                ) | (
                    2,
                    dotty::typer::TyperError::ApplicationArgumentTypeMismatch {
                        argument_index: 1,
                        ..
                    },
                )
            ));
            assert_eq!(report.code(), Some(code));
            assert_eq!(report.render().message, message);
            let r = report.location().unwrap().span().range();
            assert_eq!(
                &text[r.start() as usize..r.end() as usize],
                if variant == 2 { "false" } else { expression }
            );
            assert_eq!(report.source(), Some(USE));
            assert!(
                index
                    .call_at(USE, text.find(expression).unwrap() as u32 + 2)
                    .is_none()
            );
            assert!(
                index
                    .call_at(USE, text.find("force(value)").unwrap() as u32)
                    .is_some()
            );
            assert!(index.symbol_info_at(OPS, declaration).is_some());
        }
        let broken = MODEL.replace(
            "many(values: Box[Item]*): Int = 1",
            "many(values: Box[Item]*): Int = values",
        );
        let (index, _, errors, _, _) = analyze(&broken, CALLER, reverse);
        let [diagnostic] = errors.as_slice() else {
            panic!("{errors:?}")
        };
        let dotty::SemanticIssue::Typing(report) = &diagnostic.issue else {
            panic!()
        };
        let formal = index
            .parameter_at(OPS, broken.find("values: Box[Item]*").unwrap() as u32)
            .unwrap();
        assert!(
            matches!(report.error(), dotty::typer::TyperError::VarargsParameterReferenceDeferred { symbol, .. } if *symbol == formal.parameter)
        );
        assert_eq!(
            report.code(),
            Some("typer.varargs_parameter_reference_deferred")
        );
        assert_eq!(report.source(), Some(OPS));
        let r = report.location().unwrap().span().range();
        assert_eq!(&broken[r.start() as usize..r.end() as usize], "values");
        assert!(
            index
                .symbol_info_at(OPS, broken.find("many(").unwrap() as u32)
                .is_some()
        );
        let edited = MODEL
            .replace("value: => Item", "value: Item")
            .replace("values: Box[Item]*", "values: Box[Item]");
        let (index, _, errors, _, _) = analyze(&edited, CALLER, reverse);
        assert!(errors.is_empty(), "{errors:?}");
        let force = index
            .symbol_info_at(OPS, edited.find("force(").unwrap() as u32)
            .unwrap()
            .1;
        let dotty::SourceSymbolSignature::Method { clauses, .. } = &force.signature else {
            panic!()
        };
        assert!(clauses[0].parameters[0].ty.as_named().is_some());
        let many = index
            .symbol_info_at(OPS, edited.find("many(").unwrap() as u32)
            .unwrap()
            .1;
        let dotty::SourceSymbolSignature::Method { clauses, .. } = &many.signature else {
            panic!()
        };
        assert!(!clauses[0].parameters[0].varargs);
        let (_, _, errors, _, _) = analyze(MODEL, CALLER, reverse);
        assert!(errors.is_empty());
        assert_eq!(old.symbol_info_at(OPS, declaration).unwrap().1, &snapshot);
    }
}
