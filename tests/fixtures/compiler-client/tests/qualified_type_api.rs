//! Qualified type occurrences through the sole public dotty dependency.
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
        (
            SourceId::from_index(11),
            "Decoy.scala",
            "package other\nclass Item; class Box[T]",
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

const MODEL: &str = "package model.sub\nclass Item; class Box[T](val value: T)";
const CALLER: &str = "package model.sub\nclass Use(input: model.sub.Box[model.sub.Item]) { val field: model.sub.Box[model.sub.Item] = input; def id[T](x: T): T = x; def shadow[Item](x: model.sub.Item): model.sub.Item = x; def copy[T <: _root_.model.sub.Item](x: model.sub.Box[model.sub.Item]): model.sub.Box[model.sub.Item] = { /* 😀 */ val local: model.sub.Box[model.sub.Item] = x; local }; def call(x: model.sub.Item): model.sub.Item = id[model.sub.Item](x); def make(x: model.sub.Item): model.sub.Box[model.sub.Item] = new Box[model.sub.Item](x); def integer(x: Int): Int = x }";

#[test]
fn qualified_type_occurrences_keep_exact_owners_roles_and_file_order_after_arena_release() {
    for reverse in [false, true] {
        let (index, errors, preparation, package) = analyze(MODEL, CALLER, reverse);
        assert!(errors.is_empty() && preparation.is_empty(), "{errors:?}");
        let model_item = index
            .symbol_at(OPS, MODEL.find("Item").unwrap() as u32)
            .unwrap();
        let decoy = index
            .symbol_at(
                SourceId::from_index(11),
                "package other\nclass ".len() as u32,
            )
            .unwrap();
        assert_ne!(model_item.symbol, decoy.symbol);
        let mut expected = Vec::new();
        for (start, _) in CALLER.match_indices("model.sub.Item") {
            let at = start as u32 + 10;
            let reference = index.type_reference_at(USE, at).unwrap();
            assert_eq!(reference.symbol, model_item.symbol);
            assert_eq!(reference.owner, Some(package));
            assert_eq!(reference.target.unwrap().source, OPS);
            assert_eq!(reference.ty.as_named().unwrap().symbol, model_item.symbol);
            assert_eq!(
                reference.origin.span().range(),
                dotty::core::TextRange::new(at, at + 4).unwrap()
            );
            assert!(index.type_reference_at(USE, at + 4).is_none());
            assert!(index.type_reference_at(USE, start as u32).is_none());
            assert!(index.symbol_at(USE, start as u32 + 9).is_none());
            expected.push(at);
        }
        assert_eq!(
            index
                .references_to(model_item.symbol)
                .iter()
                .map(|s| (s.source(), s.span().range().start()))
                .collect::<Vec<_>>(),
            expected.into_iter().map(|at| (USE, at)).collect::<Vec<_>>()
        );
        let shadow = index
            .type_parameter_at(USE, CALLER.find("shadow[Item]").unwrap() as u32 + 7)
            .unwrap();
        assert_ne!(shadow.symbol, model_item.symbol);
        assert!(index.references_to(shadow.symbol).is_empty());
        for (needle, expected_role) in [
            ("T <: _root_.model.sub.Item", "bound"),
            ("local: model.sub.Box[model.sub.Item]", "local"),
            ("id[model.sub.Item]", "method"),
            ("new Box[model.sub.Item]", "constructor"),
        ] {
            let start = CALLER.find(needle).unwrap();
            let at = start + needle.find("Item").unwrap();
            let reference = index.type_reference_at(USE, at as u32).unwrap();
            assert!(match reference.role {
                dotty::TypeReferenceRole::UpperBound { .. } => expected_role == "bound",
                dotty::TypeReferenceRole::Local { .. } => expected_role == "local",
                dotty::TypeReferenceRole::MethodTypeArgument { ordinal: 0, .. } =>
                    expected_role == "method",
                dotty::TypeReferenceRole::ConstructorTypeArgument { ordinal: 0, .. } =>
                    expected_role == "constructor",
                _ => false,
            });
        }
        for (at, _) in CALLER.match_indices("Int") {
            let reference = index.type_reference_at(USE, at as u32).unwrap();
            assert_eq!(reference.ty.as_named().unwrap().name.as_ref(), "Int");
            assert!(reference.target.is_none());
        }
    }
}

#[test]
fn qualified_annotations_refresh_through_typed_failures_repair_and_a_same_named_type_edit() {
    for reverse in [false, true] {
        let (old, errors, _, _) = analyze(MODEL, CALLER, reverse);
        assert!(errors.is_empty());
        let local = CALLER.find("local: model.sub.Box[model.sub.Item]").unwrap();
        let old_at = local as u32 + "local: model.sub.Box[model.sub.".len() as u32;
        let snapshot = old.type_reference_at(USE, old_at).unwrap().clone();
        let broken = CALLER.replace(
            "local: model.sub.Box[model.sub.Item]",
            "local: model.sub.Box[model.sub.Missing]",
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
            "model.sub.Missing"
        );
        assert!(failed.type_reference_at(USE, old_at).is_none());
        let field = broken.find("field: model.sub.Box").unwrap() as u32 + 17;
        assert!(failed.type_reference_at(USE, field).is_some());
        let wrong_call = CALLER.replace("id[model.sub.Item](x)", "id[model.sub.Item](true)");
        let (failed_call, errors, _, _) = analyze(MODEL, &wrong_call, reverse);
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
        let span = report.location().unwrap().span().range();
        assert_eq!(
            &wrong_call[span.start() as usize..span.end() as usize],
            "true"
        );
        let argument = wrong_call.find("id[model.sub.Item]").unwrap() as u32 + 13;
        assert!(failed_call.type_reference_at(USE, argument).is_none());
        let (repaired, errors, _, _) = analyze(MODEL, CALLER, reverse);
        assert!(errors.is_empty());
        assert_eq!(
            repaired
                .type_reference_at(USE, old_at)
                .unwrap()
                .target
                .unwrap()
                .source,
            OPS
        );
        // Edit only copy's parameter, result and local annotation to the decoy package.
        let start = CALLER.find("def copy").unwrap();
        let end = CALLER.find("; def call").unwrap();
        let edited = format!(
            "{}{}{}",
            &CALLER[..start],
            CALLER[start..end].replace("model.sub.Box[model.sub.Item]", "other.Box[other.Item]"),
            &CALLER[end..]
        );
        let (changed, errors, _, _) = analyze(MODEL, &edited, reverse);
        assert!(errors.is_empty(), "{errors:?}");
        let at = edited.find("local: other.Box[other.Item]").unwrap() as u32
            + "local: other.Box[other.".len() as u32;
        let reference = changed.type_reference_at(USE, at).unwrap();
        assert_eq!(reference.target.unwrap().source, SourceId::from_index(11));
        assert_eq!(reference.ty.as_named().unwrap().name.as_ref(), "Item");
        assert_eq!(old.type_reference_at(USE, old_at).unwrap(), &snapshot);
        assert_eq!(snapshot.target.unwrap().source, OPS);
    }
}
