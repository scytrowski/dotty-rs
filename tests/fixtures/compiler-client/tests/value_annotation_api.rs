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
fn field_and_local_annotations_expose_owned_generic_types_roles_and_canonical_references() {
    let provider = "package model\nclass Item; class Box[T]; class Seed(input: Item)";
    let caller = "package model\nclass Use(input: Box[Box[Item]]) { val field: Box[Box[Item]] = input; def copy(x: Box[Box[Item]]): Box[Box[Item]] = { var local: Box[Box[Item]] = x; local } }";
    for reverse in [false, true] {
        let (index, _, errors, preparation, _) = analyze(provider, caller, reverse);
        assert!(errors.is_empty() && preparation.is_empty(), "{errors:?}");
        let method = index
            .symbol_at(USE, caller.find("copy").unwrap() as u32)
            .unwrap()
            .symbol;
        let class = index
            .symbol_at(USE, caller.find("Use").unwrap() as u32)
            .unwrap()
            .symbol;
        for (declaration, local) in [("field:", false), ("local:", true)] {
            let start = caller.find(declaration).unwrap();
            let symbol = index.symbol_at(USE, start as u32).unwrap().symbol;
            let at = start + caller[start..].find("Box").unwrap();
            let root = index.type_reference_at(USE, at as u32).unwrap();
            assert_eq!(
                root.role,
                if local {
                    dotty::TypeReferenceRole::Local {
                        method,
                        local: symbol,
                    }
                } else {
                    dotty::TypeReferenceRole::Field {
                        class,
                        field: symbol,
                    }
                }
            );
            let dotty::SourceTypeKind::Applied { arguments, .. } = &root.ty.kind else {
                panic!()
            };
            assert_eq!(
                &arguments[0],
                &index.type_reference_at(USE, at as u32 + 4).unwrap().ty
            );
            for offset in [0, 4, 8] {
                let reference = index.type_reference_at(USE, (at + offset) as u32).unwrap();
                assert_eq!(reference.role, root.role);
                assert_eq!(reference.target.unwrap().source, OPS);
                assert_eq!(
                    index.symbol_at(USE, (at + offset) as u32).unwrap().symbol,
                    reference.symbol
                );
            }
        }
        let item = index
            .symbol_at(OPS, provider.find("Item").unwrap() as u32)
            .unwrap()
            .symbol;
        let mut expected = Vec::new();
        let files = if reverse {
            [(USE, caller), (OPS, provider)]
        } else {
            [(OPS, provider), (USE, caller)]
        };
        for (source, text) in files {
            expected.extend(
                text.match_indices("Item")
                    .filter(|(at, _)| source != OPS || *at != provider.find("Item").unwrap())
                    .map(|(at, _)| (source, at as u32)),
            );
        }
        assert_eq!(
            index
                .references_to(item)
                .iter()
                .map(|s| (s.source(), s.span().range().start()))
                .collect::<Vec<_>>(),
            expected
        );
        let decoy = index
            .symbol_at(
                SourceId::from_index(11),
                "package other\nclass ".len() as u32,
            )
            .unwrap()
            .symbol;
        assert_ne!(item, decoy);
        assert!(index.references_to(decoy).is_empty());
        let reference = index
            .type_reference_at(USE, caller.find("field: Box").unwrap() as u32 + 7)
            .unwrap();
        assert!(
            index
                .type_reference_at(USE, reference.origin.span().range().end())
                .is_none()
        );
    }
}

#[test]
fn value_annotation_snapshots_survive_edits_rejected_members_and_repair() {
    let provider = "class Item; class Other";
    let first = "class Use(input: Item, other: Other) { var field: Item = input; def copy(input: Item, other: Other): Any = { val saved: Item = input; saved } }";
    let second = first
        .replace("field: Item = input", "field: Other = other")
        .replace("saved: Item = input", "saved: Other = other");
    let broken = second.replace("saved: Other = other", "saved: Missing = other");
    let wrong_initializer = second.replace("field: Other = other", "field: Other = true");
    for reverse in [false, true] {
        let (old, _, errors, preparation, _) = analyze(provider, first, reverse);
        assert!(errors.is_empty() && preparation.is_empty());
        let old_field = old
            .type_reference_at(USE, first.find("field: Item").unwrap() as u32 + 7)
            .unwrap();
        for text in [&second, &broken, &wrong_initializer, &second] {
            let (index, _, errors, preparation, _) = analyze(provider, text, reverse);
            assert!(preparation.is_empty());
            let field = index
                .type_reference_at(USE, text.find("field: Other").unwrap() as u32 + 7)
                .unwrap();
            assert_eq!(field.ty.as_named().unwrap().name.as_ref(), "Other");
            assert_eq!(field.target.unwrap().source, OPS);
            let local = text.find("saved:").unwrap() as u32;
            if text == &broken || text == &wrong_initializer {
                let [diagnostic] = errors.as_slice() else {
                    panic!("{errors:?}")
                };
                let dotty::SemanticIssue::Typing(report) = &diagnostic.issue else {
                    panic!()
                };
                let range = diagnostic.location().unwrap().span().range();
                if text == &broken {
                    assert!(matches!(
                        report.error(),
                        dotty::typer::TyperError::TypeNameNotFound { .. }
                    ));
                    assert_eq!(
                        &text[range.start() as usize..range.end() as usize],
                        "Missing"
                    );
                    assert!(index.type_reference_at(USE, local + 7).is_none());
                    assert!(index.symbol_at(USE, local).is_none());
                } else {
                    assert!(matches!(
                        report.error(),
                        dotty::typer::TyperError::ExpectedExpressionTypeMismatch { .. }
                    ));
                    assert_eq!(&text[range.start() as usize..range.end() as usize], "true");
                    assert!(index.type_reference_at(USE, local + 7).is_some());
                }
            } else {
                assert!(errors.is_empty(), "{errors:?}");
                assert_eq!(
                    index
                        .type_reference_at(USE, local + 7)
                        .unwrap()
                        .ty
                        .as_named()
                        .unwrap()
                        .name
                        .as_ref(),
                    "Other"
                );
            }
            assert_eq!(old_field.ty.as_named().unwrap().name.as_ref(), "Item");
            assert_eq!(old_field.target.unwrap().source, OPS);
        }
    }
}
