//! Compound type occurrences through the sole public dotty dependency.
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
            "package other\nclass A; class B; class Box[T]",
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

const MODEL: &str = "package model\nclass A; class B; class Box[T]";
const CALLER: &str = "package model\nclass Use(input: (model.A | model.B)) { val field: ((model.A | model.B)) = input; def id[T](x: T): T = x; def shadow[A](x: (A | model.A)): Int = 1; def bounds[T >: model.A <: (model.A | model.B)](x: T): Int = 1; def nested(x: Box[(model.A | model.B) & (model.A | model.B)]): Int = 1; def copy(x: (model.A | model.B)): (model.A | model.B) = { /* 😀 */ var local: (model.A | model.B) = x; id[(model.A | model.B)](local) }; def make(): Int = { new Box[(model.A | model.B)](); 7 } }";

#[test]
fn compound_occurrences_keep_owned_shapes_canonical_leaves_and_written_roles() {
    for reverse in [false, true] {
        let (index, errors, preparation, package) = analyze(MODEL, CALLER, reverse);
        assert!(errors.is_empty() && preparation.is_empty(), "{errors:?}");
        for name in ["A", "B"] {
            let symbol = index
                .symbol_at(
                    OPS,
                    MODEL.find(&format!("class {name}")).unwrap() as u32 + 6,
                )
                .unwrap()
                .symbol;
            let needle = format!("model.{name}");
            let mut expected = Vec::new();
            for (at, _) in CALLER.match_indices(&needle) {
                let at = at as u32 + 6;
                let r = index.type_reference_at(USE, at).unwrap();
                assert_eq!(r.symbol, symbol);
                assert_eq!(r.owner, Some(package));
                assert_eq!(r.ty.as_named().unwrap().symbol, symbol);
                assert_eq!(r.target.unwrap().source, OPS);
                assert_eq!(
                    r.origin.span().range(),
                    dotty::core::TextRange::new(at, at + 1).unwrap()
                );
                assert_eq!(index.symbol_at(USE, at).unwrap().symbol, symbol);
                assert!(index.type_reference_at(USE, at - 1).is_none());
                expected.push(at);
            }
            assert_eq!(
                index
                    .references_to(symbol)
                    .iter()
                    .filter(|s| s.source() == USE)
                    .map(|s| s.span().range().start())
                    .collect::<Vec<_>>(),
                expected
            );
        }
        for (at, _) in CALLER
            .char_indices()
            .filter(|(_, c)| matches!(c, '|' | '&' | '(' | ')'))
        {
            assert!(index.type_reference_at(USE, at as u32).is_none());
        }
        let at = CALLER.find("Box[").unwrap() as u32;
        let dotty::SourceTypeKind::Applied { arguments, .. } =
            &index.type_reference_at(USE, at).unwrap().ty.kind
        else {
            panic!()
        };
        let dotty::SourceTypeKind::Intersection { left, right } = &arguments[0].kind else {
            panic!()
        };
        assert!(matches!(left.kind, dotty::SourceTypeKind::Union { .. }));
        assert!(matches!(right.kind, dotty::SourceTypeKind::Union { .. }));
        let field = index
            .symbol_info_at(USE, CALLER.find("field:").unwrap() as u32)
            .unwrap();
        let dotty::SourceSymbolSignature::Value(ty) = &field.1.signature else {
            panic!()
        };
        assert!(matches!(ty.kind, dotty::SourceTypeKind::Union { .. }));
        for (needle, role) in [
            ("input:", "constructor"),
            ("field:", "field"),
            ("local:", "local"),
            ("id[(", "method"),
            ("new Box[(", "allocation"),
            ("T >:", "lower"),
            ("<: (", "upper"),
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
                    dotty::TypeReferenceRole::LowerBound { .. } => role == "lower",
                    dotty::TypeReferenceRole::UpperBound { .. } => role == "upper",
                    _ => false,
                }
            );
        }
        let shadow = index
            .type_parameter_at(USE, CALLER.find("shadow[A]").unwrap() as u32 + 7)
            .unwrap();
        let at = CALLER.find("(A | model.A)").unwrap() as u32 + 1;
        assert_eq!(
            index.type_reference_at(USE, at).unwrap().symbol,
            shadow.symbol
        );
        assert_ne!(
            index.type_reference_at(USE, at + 10).unwrap().symbol,
            shadow.symbol
        );
    }
}

#[test]
fn failed_compound_arguments_drop_only_body_evidence_and_repair_rebuilds_snapshots() {
    for reverse in [false, true] {
        let (old, errors, _, _) = analyze(MODEL, CALLER, reverse);
        assert!(errors.is_empty());
        let local = CALLER.find("local:").unwrap();
        let at = (local + CALLER[local..].find("model.A").unwrap() + 6) as u32;
        let snapshot = old.type_reference_at(USE, at).unwrap().clone();
        let broken = CALLER.replace(
            "local: (model.A | model.B)",
            "local: (model.A | model.Missing)",
        );
        let (index, errors, preparation, _) = analyze(MODEL, &broken, reverse);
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
        let r = report.location().unwrap().span().range();
        assert_eq!(
            &broken[r.start() as usize..r.end() as usize],
            "model.Missing"
        );
        assert!(index.type_reference_at(USE, at).is_none());
        assert!(
            index
                .type_reference_at(USE, CALLER.find("model.A").unwrap() as u32 + 6)
                .is_some()
        );
        assert_eq!(old.type_reference_at(USE, at), Some(&snapshot));
        let wrong = CALLER.replace("](local)", "](true)");
        let (failed_call, failures, _, _) = analyze(MODEL, &wrong, reverse);
        let [diagnostic] = failures.as_slice() else {
            panic!("{failures:?}")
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
        assert_eq!(expected_description.as_ref(), "(A | B)");
        let r = report.location().unwrap().span().range();
        assert_eq!(&wrong[r.start() as usize..r.end() as usize], "true");
        assert!(failed_call.type_reference_at(USE, at).is_none());
        let unsupported = CALLER
            .replace("id[(model.A | model.B)]", "id[(model.A & model.B)]")
            .replace(
                "new Box[(model.A | model.B)]",
                "new Box[(model.A & model.B)]",
            );
        let (index, errors, preparation, _) = analyze(MODEL, &unsupported, reverse);
        assert!(preparation.is_empty());
        assert_eq!(errors.len(), 2, "{errors:?}");
        for (ordinal, diagnostic) in errors.iter().enumerate() {
            let dotty::SemanticIssue::Typing(report) = &diagnostic.issue else {
                panic!()
            };
            let cause = match (ordinal, report.error()) {
                (
                    0,
                    dotty::typer::TyperError::ExplicitTypeArgumentBoundCheckUnsupported {
                        parameter_index: 0,
                        error,
                        ..
                    },
                ) => error,
                (
                    1,
                    dotty::typer::TyperError::ConstructorTypeArgumentBoundCheckUnsupported {
                        parameter_index: 0,
                        error,
                        ..
                    },
                ) => error,
                _ => panic!("{:?}", report.error()),
            };
            assert!(matches!(
                **cause,
                dotty::typer::TypeRelationError::UnsupportedType { .. }
            ));
            let r = report.location().unwrap().span().range();
            assert_eq!(
                &unsupported[r.start() as usize..r.end() as usize],
                "(model.A & model.B)"
            );
            assert_eq!(
                report.render().message,
                "Cannot check this type argument against its bound"
            );
        }
        assert!(index.type_reference_at(USE, at).is_none());
        let (repaired, errors, _, _) = analyze(MODEL, CALLER, reverse);
        assert!(errors.is_empty());
        let restored = repaired.type_reference_at(USE, at).unwrap();
        let canonical = repaired
            .symbol_at(OPS, MODEL.find("class A").unwrap() as u32 + 6)
            .unwrap();
        assert_eq!(restored.symbol, canonical.symbol);
        assert_eq!(restored.origin, snapshot.origin);
        assert_eq!(restored.target.unwrap().source, OPS);
        let changed = CALLER.replace(
            "Box[(model.A | model.B) & (model.A | model.B)]",
            "Box[(other.A & other.B)]",
        );
        let (edited, errors, _, _) = analyze(MODEL, &changed, reverse);
        assert!(errors.is_empty(), "{errors:?}");
        let leaf = changed.find("other.A").unwrap() as u32 + 6;
        assert_eq!(
            edited
                .type_reference_at(USE, leaf)
                .unwrap()
                .target
                .unwrap()
                .source,
            SourceId::from_index(11)
        );
        let box_at = changed.find("Box[").unwrap() as u32;
        let dotty::SourceTypeKind::Applied { arguments, .. } =
            &edited.type_reference_at(USE, box_at).unwrap().ty.kind
        else {
            panic!()
        };
        assert!(matches!(
            arguments[0].kind,
            dotty::SourceTypeKind::Intersection { .. }
        ));
        assert_eq!(old.type_reference_at(USE, at), Some(&snapshot));
    }
}
