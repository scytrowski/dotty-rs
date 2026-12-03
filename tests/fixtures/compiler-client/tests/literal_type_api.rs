//! Literal singleton queries from a client with only the public dotty dependency.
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

const MODEL: &str = "package model\nclass Item; class Box[T](val value: T); class Ops { def take(a: 1, b: true, c: 1L, d: 'a'): Int = 1; def pick(a: Int, b: Boolean, c: 1, d: Int): Int = 1; def pick(a: Int, b: Boolean, c: 2, d: Boolean): Int = 1; def one(value: 1): 1 = 1; def kinds(f: 1.0f, d: 1.0, text: \"Café\\n😀\"): Int = 1 }";
const CALLER: &str = "package model\nclass Use { def run(o: Ops): Int = { /* 😀 */ o.take(1, true, 1L, 'a') }; def first(o: Ops): Int = o.pick(1, true, 1, 7); def second(o: Ops): Int = o.pick(1, true, 2, false); def good(o: Ops): 1 = o.one(1); def generic[T](x: T): Int = 1; def invoke(): Int = generic[1](1); def make(): Box[1] = new Box[1](1) }";

#[test]
fn literal_signatures_instantiations_and_third_slot_overloads_survive_arena_release() {
    use dotty::{SourceLiteral as L, SourceSymbolSignature as S, SourceTypeKind as K};
    for reverse in [false, true] {
        let (index, _, errors, preparation, _) = analyze(MODEL, CALLER, reverse);
        assert!(errors.is_empty() && preparation.is_empty(), "{errors:?}");
        let method = |name| {
            index
                .symbol_info_at(OPS, MODEL.find(name).unwrap() as u32)
                .unwrap()
                .1
        };
        let S::Method { clauses, .. } = &method("take(").signature else {
            panic!()
        };
        assert_eq!(
            clauses[0]
                .parameters
                .iter()
                .map(|p| &p.ty.kind)
                .collect::<Vec<_>>(),
            [
                &K::Literal(L::Int(1)),
                &K::Literal(L::Boolean(true)),
                &K::Literal(L::Long(1)),
                &K::Literal(L::Char(0x61)),
            ]
        );
        let S::Method { clauses, .. } = &method("kinds(").signature else {
            panic!()
        };
        assert_eq!(
            clauses[0].parameters[0].ty.kind,
            K::Literal(L::FloatBits(1.0f32.to_bits()))
        );
        assert_eq!(
            clauses[0].parameters[1].ty.kind,
            K::Literal(L::DoubleBits(1.0f64.to_bits()))
        );
        assert_eq!(
            clauses[0].parameters[2].ty.kind,
            K::Literal(L::String("Café\n😀".into()))
        );
        for (expression, ordinal, tail) in [
            ("pick(1, true, 1, 7)", 0, "Int"),
            ("pick(1, true, 2, false)", 1, "Boolean"),
        ] {
            let at = CALLER.find(expression).unwrap() as u32;
            let help = index.call_signature_at(USE, at + 16).unwrap();
            assert_eq!(
                help.call.method,
                index
                    .symbol_at(
                        OPS,
                        MODEL.match_indices("pick(").nth(ordinal).unwrap().0 as u32
                    )
                    .unwrap()
                    .symbol
            );
            assert_eq!(
                help.parameters[2].ty.kind,
                K::Literal(L::Int(ordinal as i32 + 1))
            );
            assert_eq!(
                help.parameters[3].ty.as_named().unwrap().name.as_ref(),
                tail
            );
        }
        let generic = CALLER.find("generic[1]").unwrap() as u32;
        assert_eq!(
            index
                .call_instantiation_at(USE, generic)
                .unwrap()
                .type_arguments[0]
                .kind,
            K::Literal(L::Int(1))
        );
        let boxed = CALLER.find("new Box[1]").unwrap() as u32 + 4;
        let view = index.type_reference_at(USE, boxed).unwrap();
        assert_eq!(view.target.unwrap().source, OPS);
        let K::Applied { arguments, .. } = &view.ty.kind else {
            panic!()
        };
        assert_eq!(arguments[0].kind, K::Literal(L::Int(1)));
        assert!(index.symbol_at(USE, boxed + 4).is_none());
        assert!(index.type_reference_at(USE, boxed + 4).is_none());
    }
}

#[test]
fn provisional_literal_calls_filter_exact_values_and_refresh_after_source_edits() {
    for reverse in [false, true] {
        for (expression, count, last) in [
            ("o.take(1, true, 1L, ", 1, None),
            ("o.take(2, ", 0, None),
            ("o.pick(1, true, ", 2, None),
            ("o.pick(1, true, 1, ", 1, Some("Int")),
            ("o.pick(1, true, 2, ", 1, Some("Boolean")),
            ("o.pick(1, true, 3, ", 0, None),
        ] {
            let caller =
                format!("package model\nclass Use {{ def run(o: Ops): Int = {expression}\n}}");
            let (_, pending, _, preparation, _) = analyze(MODEL, &caller, reverse);
            assert!(!preparation.is_empty());
            let at = (caller.find(expression).unwrap() + expression.len()) as u32;
            let help = pending.at(USE, at);
            assert_eq!(
                help.as_ref().map_or(0, |h| h.candidates.len()),
                count,
                "{expression}"
            );
            if let Some(last) = last {
                assert_eq!(
                    help.unwrap().candidates[0].parameters[3]
                        .ty
                        .as_named()
                        .unwrap()
                        .name
                        .as_ref(),
                    last
                );
            }
        }
        let bad = CALLER.replace("o.one(1)", "o.one(2)");
        let (index, _, errors, _, _) = analyze(MODEL, &bad, reverse);
        let [diagnostic] = errors.as_slice() else {
            panic!("{errors:?}")
        };
        let dotty::SemanticIssue::Typing(report) = &diagnostic.issue else {
            panic!()
        };
        assert!(matches!(
            report.error(),
            dotty::typer::TyperError::ApplicationArgumentTypeMismatch {
                argument_index: 0,
                ..
            }
        ));
        assert_eq!(
            report.code(),
            Some("typer.application_argument_type_mismatch")
        );
        assert_eq!(report.source(), Some(USE));
        let unlocated = dotty::SourceDiagnostic::from_typer(report.error(), |_| None);
        assert_eq!(unlocated.location, None);
        assert_eq!(unlocated.message, report.render().message);
        let r = report.location().unwrap().span().range();
        assert_eq!(&bad[r.start() as usize..r.end() as usize], "2");
        assert!(
            index
                .call_at(USE, bad.find("one(2)").unwrap() as u32)
                .is_none()
        );
        assert!(
            index
                .call_at(USE, bad.find("take(1").unwrap() as u32)
                .is_some()
        );
        assert!(
            index
                .symbol_info_at(OPS, MODEL.find("one(").unwrap() as u32)
                .is_some()
        );
        let edited = MODEL.replace("one(value: 1): 1 = 1", "one(value: 2): 2 = 2");
        let changed = CALLER.replace("good(o: Ops): 1 = o.one(1)", "good(o: Ops): 2 = o.one(2)");
        let (fresh, _, errors, _, _) = analyze(&edited, &changed, reverse);
        assert!(errors.is_empty(), "{errors:?}");
        let help = fresh
            .call_signature_at(USE, changed.find("one(2)").unwrap() as u32 + 4)
            .unwrap();
        assert_eq!(
            help.parameters[0].ty.kind,
            dotty::SourceTypeKind::Literal(dotty::SourceLiteral::Int(2))
        );
        let (repaired, _, errors, _, _) = analyze(MODEL, CALLER, reverse);
        assert!(errors.is_empty());
        let help = repaired
            .call_signature_at(USE, CALLER.find("one(1)").unwrap() as u32 + 4)
            .unwrap();
        assert_eq!(
            help.parameters[0].ty.kind,
            dotty::SourceTypeKind::Literal(dotty::SourceLiteral::Int(1))
        );
        // Both prior revisions remain readable without comparing IDs across sessions.
        assert!(
            index
                .symbol_info_at(OPS, MODEL.find("one(").unwrap() as u32)
                .is_some()
        );
        assert_eq!(
            fresh
                .call_signature_at(USE, changed.find("one(2)").unwrap() as u32 + 4)
                .unwrap()
                .parameters[0]
                .ty
                .kind,
            dotty::SourceTypeKind::Literal(dotty::SourceLiteral::Int(2))
        );
    }
}
