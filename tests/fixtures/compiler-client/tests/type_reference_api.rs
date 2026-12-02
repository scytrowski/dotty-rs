//! The facade is the sole dependency for provisional and checked call queries.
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

#[test]
fn typed_annotations_and_call_arguments_resolve_canonical_targets_after_session_release() {
    let provider = "package model\nclass Item; class Box[T](val value: T)";
    let caller = "package model\nclass Use { def id[U](x: U): U = x; def plain(i: Item): Item = i; def applied(b: Box[Item]): Box[Item] = b; def make(i: Item): Box[Item] = new Box[Item](i); def invoke(i: Item): Item = id[Item](i) }";
    for reverse in [false, true] {
        let (index, _, diagnostics, preparation, _) = analyze(provider, caller, reverse);
        assert!(diagnostics.is_empty() && preparation.is_empty());
        let item = index
            .symbol_at(OPS, provider.find("Item").unwrap() as u32)
            .unwrap()
            .symbol;
        let boxed = index
            .symbol_at(OPS, provider.find("Box").unwrap() as u32)
            .unwrap()
            .symbol;
        for (token, symbol) in [("Item", item), ("Box", boxed)] {
            let expected: Vec<_> = caller.match_indices(token).map(|(i, _)| i as u32).collect();
            assert_eq!(
                index
                    .references_to(symbol)
                    .iter()
                    .map(|p| p.span().range().start())
                    .collect::<Vec<_>>(),
                expected
            );
            for at in expected {
                let reference = index.type_reference_at(USE, at).unwrap();
                assert_eq!(reference.symbol, symbol);
                assert_eq!(reference.target.unwrap().source, OPS);
                assert_eq!(index.symbol_at(USE, at).unwrap().symbol, symbol);
            }
        }
        assert_eq!(index.references_to(item).len(), 10);
        assert!(
            index
                .references_to(
                    index
                        .symbol_at(
                            SourceId::from_index(11),
                            "package other\nclass ".len() as u32
                        )
                        .unwrap()
                        .symbol
                )
                .is_empty()
        );
        let at = caller.find("Box[Item]").unwrap() as u32;
        let dotty::SourceTypeKind::Applied {
            constructor,
            arguments,
        } = &index.type_reference_at(USE, at).unwrap().ty.kind
        else {
            panic!()
        };
        assert_eq!(constructor.as_named().unwrap().symbol, boxed);
        assert_eq!(arguments[0].as_named().unwrap().symbol, item);
    }
}

#[test]
fn type_parameter_ownership_bounds_and_builtin_absence_are_typed_data() {
    let provider = "package model\nclass Item";
    let caller = "package model\nclass Shadow[T](val original: T) { def id[T](x: T): T = x; def limit[U >: Item <: Any](x: U): U = x; def number(n: Int): Int = n }";
    for reverse in [false, true] {
        let (index, _, errors, _, _) = analyze(provider, caller, reverse);
        assert!(errors.is_empty(), "{errors:?}");
        let outer = index
            .type_parameter_at(USE, caller.find("[T]").unwrap() as u32 + 1)
            .unwrap();
        let method = index
            .type_parameter_at(USE, caller.find("id[T]").unwrap() as u32 + 3)
            .unwrap();
        assert_ne!(outer.symbol, method.symbol);
        assert_ne!(outer.owner, method.owner);
        assert_eq!(index.references_to(outer.symbol).len(), 1);
        assert_eq!(index.references_to(method.symbol).len(), 2);
        for span in index.references_to(method.symbol) {
            let r = index
                .type_reference_at(USE, span.span().range().start())
                .unwrap();
            assert_eq!((r.symbol, r.owner), (method.symbol, Some(method.owner)));
            assert_eq!(r.target, Some(method.target));
        }
        let bound = index
            .type_parameter_at(USE, caller.find("[U >:").unwrap() as u32 + 1)
            .unwrap();
        assert_eq!(bound.low.as_named().unwrap().name.as_ref(), "Item");
        assert_eq!(bound.high.as_named().unwrap().name.as_ref(), "Any");
        for (at, _) in caller.match_indices("Int") {
            let r = index.type_reference_at(USE, at as u32).unwrap();
            assert!(r.target.is_none());
            assert_eq!(r.ty.as_named().unwrap().name.as_ref(), "Int");
            assert_eq!(index.references_to(r.symbol).len(), 2);
        }
    }
}

#[test]
fn rebuilding_after_type_edits_replaces_references_and_retains_valid_signature_data() {
    let provider = "package model\nclass Item; class Other; class Box[T]";
    for reverse in [false, true] {
        let original = "package model\nclass Use { def echo(x: Box[Item]): Box[Item] = x; def good(i: Item): Item = i }";
        let (old, _, errors, _, _) = analyze(provider, original, reverse);
        assert!(errors.is_empty());
        let edited = original.replace("Box[Item]", "Box[Other]");
        let (new, _, errors, _, _) = analyze(provider, &edited, reverse);
        assert!(errors.is_empty());
        let item = new
            .symbol_at(OPS, provider.find("Item").unwrap() as u32)
            .unwrap()
            .symbol;
        let other = new
            .symbol_at(OPS, provider.find("Other").unwrap() as u32)
            .unwrap()
            .symbol;
        assert_eq!(new.references_to(item).len(), 2);
        assert_eq!(new.references_to(other).len(), 2);
        let old_item = old
            .symbol_at(OPS, provider.find("Item").unwrap() as u32)
            .unwrap()
            .symbol;
        assert_eq!(old.references_to(old_item).len(), 4);
        let broken = edited.replace("= x;", "= missing;");
        let (body, _, errors, _, _) = analyze(provider, &broken, reverse);
        assert_eq!(errors.len(), 1);
        assert!(
            body.type_reference_at(USE, broken.find("Other").unwrap() as u32)
                .is_some()
        );
        let rejected = edited.replacen("Box[Other] = x", "Missing = x", 1);
        let (bad, _, errors, _, _) = analyze(provider, &rejected, reverse);
        assert_eq!(errors.len(), 1);
        assert!(
            bad.type_reference_at(USE, rejected.find("Other").unwrap() as u32)
                .is_none()
        );
        assert!(
            bad.type_reference_at(USE, rejected.rfind("Item").unwrap() as u32)
                .is_some()
        );
    }
}

#[test]
fn unsupported_explicit_overload_values_and_unfinished_bodies_do_not_fabricate_type_uses() {
    let provider = "package model\nclass Item";
    let source = "package model\nclass Use { def pick[T](x: T): T = x; def pick(x: Int): Int = x; def bad(i: Item): Item = pick[Item] }";
    for reverse in [false, true] {
        let (index, _, errors, _, _) = analyze(provider, source, reverse);
        let [diagnostic] = errors.as_slice() else {
            panic!("{errors:?}")
        };
        assert!(
            matches!(&diagnostic.issue,dotty::SemanticIssue::Typing(e) if matches!(e.error(),dotty::typer::TyperError::OverloadedTypeApplicationDeferred {..}))
        );
        assert!(
            index
                .type_reference_at(USE, source.rfind("Item").unwrap() as u32)
                .is_none()
        );
        let open = "package model\nclass Use {\n def id[T](x: T): T = x\n def editing(i: Item): Item = id[Item](\n}";
        let (index, pending, _, preparation, _) = analyze(provider, open, reverse);
        assert!(!preparation.is_empty());
        assert!(pending.at(USE, open.rfind('\n').unwrap() as u32).is_some());
        assert!(
            index
                .type_reference_at(USE, open.rfind("Item").unwrap() as u32)
                .is_none()
        );
        assert!(
            index
                .type_reference_at(USE, open.find("i: Item").unwrap() as u32 + 3)
                .is_some()
        );
    }
}
