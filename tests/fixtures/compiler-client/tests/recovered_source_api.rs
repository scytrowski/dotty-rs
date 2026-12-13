//! A diagnostic compiler uses the facade as its only dependency.
use dotty::core::{AstArena, Definitions, NoResolver, Packages, SemanticStore, SourceId, SymbolId};
use dotty::{
    CheckedBodyError, CheckedClassBodies, ClassHeaderBindings, ClassHeaderPhase,
    IncompleteCallIndex, MemberSignaturePhase, NamedClassSources, PreparationDiagnostic,
    ResolvedMemberIndex, SemanticDiagnostic, SemanticIssue, SignatureBlockage, parse_source,
};
use std::collections::HashMap;

const OPS: SourceId = SourceId::from_index(7);
const USE: SourceId = SourceId::from_index(2);
const ENTRY: SourceId = SourceId::from_index(9);
const METHODS: &str = "class Ops { def value(n: Int): Int = n; def add(a: Int)(b: Int): Int = a + b; def keep[T](a: T)(b: Int): T = a }";
const CALLER: &str = "class Entry { def read(u: Use, o: Ops): Int = u.before(o) }";

struct Snapshot {
    members: ResolvedMemberIndex,
    pending: IncompleteCallIndex,
    preparation: Vec<PreparationDiagnostic>,
    semantic: Vec<SemanticDiagnostic>,
    blockages: Vec<(SymbolId, SignatureBlockage)>,
    status: HashMap<SourceId, (SymbolId, Result<(), CheckedBodyError>)>,
}

fn analyze(text: &str, entry: &str, reverse: bool) -> Snapshot {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let mut files = [
        (OPS, "Ops.scala", METHODS),
        (USE, "Use.scala", text),
        (ENTRY, "Entry.scala", entry),
    ];
    if reverse {
        files.reverse();
    }
    let mut units = Vec::new();
    let mut preparation = Vec::new();
    for (source, filename, text) in files {
        let control = dotty::CancellationToken::new();
        let parsed = parse_source(source, text, Default::default())
            .unwrap()
            .bind(&mut store.names);
        let named = parsed
            .name_recovering_calls_controlled(filename, &mut store, &mut packages, &control)
            .unwrap();
        let (file, issues) =
            dotty::ClassPreparation::from_named_controlled(named, &store, &control)
                .unwrap()
                .into_parts();
        preparation.extend(issues);
        units.push(file.expect("only the call body needs recovery"));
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
    let mut phase = MemberSignaturePhase::new(&selection, &mut store, defs, &packages);
    phase.complete_all(NoResolver);
    let (signatures, work) = phase.finish_with_body_work();
    assert!(signatures.remaining.is_empty());
    let mut semantic: Vec<_> = signatures
        .failures
        .into_iter()
        .map(|f| f.into_semantic_diagnostic(&sources))
        .collect();
    let mut bodies = CheckedClassBodies::default();
    let mut status = HashMap::new();
    for class in headers.ready {
        let (body, report) = work.check(class, &mut store, defs, &packages, &mut arena, NoResolver);
        semantic.extend(report.into_semantic_diagnostics(&sources));
        bodies.record(body).unwrap();
        status.insert(
            sources.class(class).unwrap().0.source(),
            (class, bodies.complete(class).map(|_| ())),
        );
    }
    let members =
        ResolvedMemberIndex::build_with_headers(&sources, &bodies, &bindings, &arena, &store);
    let pending = IncompleteCallIndex::from_named_sources(&sources, store, defs, packages);
    Snapshot {
        members,
        pending,
        preparation,
        semantic,
        blockages: signatures.blockages,
        status,
    }
}

fn use_text(expression: &str) -> String {
    format!(
        "class Use {{\n def before(o: Ops): Int = o.value(7)\n def editing(o: Ops): Int = /* 😀 */ {expression}\n def after(o: Ops): Int = o.value(8)\n}}"
    )
}

fn assert_siblings(snapshot: &Snapshot, text: &str) {
    for token in ["value(7)", "value(8)"] {
        let (site, _) = snapshot
            .members
            .symbol_info_at(USE, text.find(token).unwrap() as u32)
            .unwrap();
        assert_eq!(site.target.source, OPS);
    }
    let call = snapshot
        .members
        .call_at(ENTRY, CALLER.find("before(o)").unwrap() as u32)
        .unwrap();
    assert_eq!(call.target.source, USE);
    assert_eq!(
        &text[call.target.name.start() as usize..call.target.name.end() as usize],
        "before"
    );
    let (class, _) = snapshot
        .members
        .symbol_info_at(ENTRY, CALLER.find("Use").unwrap() as u32)
        .unwrap();
    assert_eq!(class.target.source, USE);
}

#[test]
fn unrelated_declarations_and_the_third_file_survive_edit_and_repair_in_both_orders() {
    for reverse in [false, true] {
        for (prefix, closed) in [
            ("o.add(1)(", "o.add(1)(2)"),
            ("o.keep[Int](7)(", "o.keep[Int](7)(2)"),
            ("o.keep(7)(", "o.keep(7)(2)"),
            ("o.value(7", "o.value(7)"),
        ] {
            for (expression, recovered) in [(closed, false), (prefix, true), (closed, false)] {
                let text = use_text(expression);
                let snapshot = analyze(&text, CALLER, reverse);
                assert_siblings(&snapshot, &text);
                assert!(snapshot.semantic.is_empty(), "{:?}", snapshot.semantic);
                assert!(snapshot.blockages.is_empty());
                let &(class, result) = snapshot.status.get(&USE).unwrap();
                let token = text.find("/* 😀 */").unwrap() + "/* 😀 */ ".len();
                let cursor = (token + expression.len()) as u32;
                if recovered {
                    assert_eq!(result, Err(CheckedBodyError::Partial(class)));
                    assert!(!snapshot.preparation.is_empty());
                    assert!(snapshot.preparation.iter().all(|d| matches!(
                        d,
                        PreparationDiagnostic::Syntax(dotty::SyntaxDiagnostic::Parser(_))
                    )));
                    assert!(snapshot.members.call_at(USE, token as u32 + 2).is_none());
                    let help = snapshot.pending.at(USE, cursor).unwrap();
                    let [candidate] = help.candidates.as_slice() else {
                        panic!()
                    };
                    assert_eq!(candidate.active_parameter, Some(0));
                    assert_eq!(
                        candidate.active_clause,
                        usize::from(!prefix.starts_with("o.value"))
                    );
                    assert_eq!(candidate.target.source, OPS);
                } else {
                    assert!(result.is_ok());
                    assert!(snapshot.preparation.is_empty());
                    assert!(snapshot.pending.at(USE, cursor - 1).is_none());
                    assert!(
                        snapshot
                            .members
                            .call_signature_at(USE, cursor - 1)
                            .is_some()
                    );
                }
            }
        }
    }
}

#[test]
fn an_unavailable_inferred_result_blocks_dependants_without_masking_independent_errors() {
    let text = "class Use {\n def before(o: Ops): Int = o.value(7)\n def dependent(o: Ops) = editing(o)\n def editing(o: Ops) = o.add(1)(\n def after(o: Ops): Int = o.value(false)\n}";
    let entry = "class Entry { def wait(u: Use, o: Ops) = u.editing(o); def read(u: Use, o: Ops): Int = u.before(o) }";
    for reverse in [false, true] {
        let snapshot = analyze(text, entry, reverse);
        let blocked: Vec<_> = snapshot
            .semantic
            .iter()
            .filter_map(|d| match d.issue {
                SemanticIssue::BodyUnavailable(id) => Some(id),
                _ => None,
            })
            .collect();
        let [provider] = blocked.as_slice() else {
            panic!("{:?}", snapshot.semantic)
        };
        assert_eq!(snapshot.blockages.len(), 2, "{:?}", snapshot.blockages);
        assert!(
            snapshot
                .blockages
                .iter()
                .all(|(_, why)| why == &SignatureBlockage::Failed(*provider))
        );
        let errors: Vec<_> = snapshot
            .semantic
            .iter()
            .filter_map(|d| match &d.issue {
                SemanticIssue::Typing(e) => Some(e),
                _ => None,
            })
            .collect();
        let [error] = errors.as_slice() else { panic!() };
        assert!(matches!(
            error.error(),
            dotty::typer::TyperError::ApplicationArgumentTypeMismatch {
                argument_index: 0,
                ..
            }
        ));
        let range = error.location().unwrap().span().range();
        assert_eq!(&text[range.start() as usize..range.end() as usize], "false");
        assert!(
            snapshot
                .members
                .call_at(USE, text.find("value(7)").unwrap() as u32)
                .is_some()
        );
        assert!(
            snapshot
                .members
                .call_at(ENTRY, entry.find("before(o)").unwrap() as u32)
                .is_some()
        );
        assert!(snapshot.status.values().filter(|(_, r)| r.is_err()).count() == 2);
    }
}

#[test]
fn the_public_recovery_mode_rejects_damaged_headers_and_unattributed_findings_before_naming() {
    for text in [
        "class Use(x: ) { def editing(): Int = f( }",
        "class Use { def editing(x: ): Int = f( }",
        "class Use { def editing(): Int = f(",
        "class Use { def editing(): Int = f( } /*",
        "class Use { def editing(): Int = f(\n def a(): Int = 1 def b(): Int = 2\n}",
    ] {
        let mut store = SemanticStore::new();
        let parsed = parse_source(USE, text, Default::default())
            .unwrap()
            .bind(&mut store.names);
        assert!(!parsed.supports_call_recovery(), "{text}");
        let original = parsed.diagnostics.clone();
        let before = store.checkpoint();
        let dotty::ClassPreparation::Rejected {
            source,
            diagnostics,
        } = parsed.prepare_classes_recovering_calls("Use.scala", &mut store, &mut Packages::new())
        else {
            panic!()
        };
        assert_eq!(source, USE);
        assert_eq!(diagnostics.len(), original.len());
        for (d, original) in diagnostics.iter().zip(&original) {
            assert!(matches!(d,PreparationDiagnostic::Syntax(s) if s==original));
        }
        assert_eq!(store.checkpoint(), before);
    }
}
