//! Generic field typing through the sole public dotty dependency.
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
);
fn analyze(provider: &str, caller: &str, reverse: bool) -> Analysis {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let mut files = [
        (
            SourceId::from_index(11),
            "Decoy.scala",
            "package other\nclass Box[T]",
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
    (checked, diagnostics, preparation)
}

#[test]
fn generic_field_signatures_and_uses_remain_owned_and_specialize_across_files() {
    let model = "package model\nclass Cell[T]; class Box[A, B](x: A, y: B, nested: Cell[Cell[A]]) { val value: A = x; var state: B = y; val inferred = x; val deep = nested; def copy[A](v: A): A = { val local: A = v; local } }";
    let caller = "package model\nclass Use(b: Box[Int, Boolean]) { def read: Int = b.value; def inferred: Int = b.inferred; def deep: Cell[Cell[Int]] = b.deep; def write(n: Boolean): Unit = b.state = n }";
    for reverse in [false, true] {
        let (index, errors, preparation) = analyze(model, caller, reverse);
        assert!(errors.is_empty() && preparation.is_empty(), "{errors:?}");
        let a = index
            .type_parameter_at(OPS, model.find("[A,").unwrap() as u32 + 1)
            .unwrap();
        let b = index
            .type_parameter_at(OPS, model.find(", B]").unwrap() as u32 + 2)
            .unwrap();
        for (name, expected, parameter) in [
            ("value", "Int", a.symbol),
            ("inferred", "Int", a.symbol),
            ("state", "Boolean", b.symbol),
        ] {
            let declaration = model
                .find(&format!("{name}:"))
                .or_else(|| model.find(&format!("{name} =")))
                .unwrap() as u32;
            let (site, info) = index.symbol_info_at(OPS, declaration).unwrap();
            let dotty::SourceSymbolSignature::Value(ty) = &info.signature else {
                panic!()
            };
            assert!(
                matches!(ty.kind, dotty::SourceTypeKind::TypeParameter { symbol, .. } if symbol == parameter)
            );
            let at = caller.find(&format!("b.{name}")).unwrap() as u32 + 2;
            let view = index.member_type_at(USE, at).unwrap();
            assert_eq!(view.member, site.symbol);
            let dotty::SourceSymbolSignature::Value(ty) = &view.info.signature else {
                panic!()
            };
            assert_eq!(ty.as_named().unwrap().name.as_ref(), expected);
            assert_eq!(index.symbol_at(USE, at).unwrap().target.source, OPS);
            assert_eq!(
                index
                    .references_to(site.symbol)
                    .iter()
                    .filter(|s| s.source() == USE)
                    .count(),
                1
            );
        }
        let view = index
            .member_type_at(USE, caller.find("b.deep").unwrap() as u32 + 2)
            .unwrap();
        let dotty::SourceSymbolSignature::Value(ty) = &view.info.signature else {
            panic!()
        };
        let dotty::SourceTypeKind::Applied {
            constructor,
            arguments,
        } = &ty.kind
        else {
            panic!()
        };
        assert_eq!(constructor.as_named().unwrap().name.as_ref(), "Cell");
        let dotty::SourceTypeKind::Applied { arguments, .. } = &arguments[0].kind else {
            panic!()
        };
        assert_eq!(arguments[0].as_named().unwrap().name.as_ref(), "Int");
        let method_parameter = index
            .type_parameter_at(OPS, model.find("copy[A]").unwrap() as u32 + 5)
            .unwrap();
        assert_ne!(a.symbol, method_parameter.symbol);
        let local = model.find("local: A").unwrap() as u32 + 7;
        assert_eq!(
            index.type_reference_at(OPS, local).unwrap().symbol,
            method_parameter.symbol
        );
    }
}

#[test]
fn generic_field_snapshots_keep_typed_errors_across_edits_and_repair() {
    let model = "package model\nclass Box[A, B](x: A, y: B) { val value: A = x; var state: B = y; val inferred = x }";
    let caller = "package model\nclass Use(b: Box[Int, Boolean]) { def read: Int = b.value; def inferred: Int = b.inferred; def write(n: Boolean): Unit = b.state = n }";
    for reverse in [false, true] {
        let (old, errors, _) = analyze(model, caller, reverse);
        assert!(errors.is_empty(), "{errors:?}");
        let at = caller.find("b.value").unwrap() as u32 + 2;
        let old_type = old.member_type_at(USE, at).unwrap().info.clone();
        let broken = model.replace("value: A = x", "value: A = y");
        let (failed, errors, preparation) = analyze(&broken, caller, reverse);
        assert!(preparation.is_empty());
        let [diagnostic] = errors.as_slice() else {
            panic!("{errors:?}")
        };
        assert_eq!(diagnostic.phase, dotty::SemanticPhase::ClassBody);
        let dotty::SemanticIssue::Typing(report) = &diagnostic.issue else {
            panic!()
        };
        assert!(
            matches!(report.error(), dotty::typer::TyperError::ExpectedExpressionConformanceUnsupported { error, .. }
            if matches!(**error, dotty::typer::TypeRelationError::NonClassLikeSymbol { kind: dotty::core::SymbolKind::TypeParameter, .. }))
        );
        assert_eq!(
            report.code(),
            Some("typer.expected_expression_conformance_unsupported")
        );
        let span = report.location().unwrap();
        assert_eq!(span.source(), OPS);
        assert_eq!(
            span.span().range().start(),
            broken.find("value: A = y").unwrap() as u32 + 11
        );
        assert_eq!(span.span().range().len(), 1);
        assert_eq!(
            report.render().message,
            "Cannot check expression conformance for these types"
        );
        let dotty::SourceSymbolSignature::Value(ty) =
            &failed.member_type_at(USE, at).unwrap().info.signature
        else {
            panic!()
        };
        assert_eq!(ty.as_named().unwrap().name.as_ref(), "Int");
        let (repaired, errors, _) = analyze(model, caller, reverse);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(
            repaired.member_type_at(USE, at).unwrap().info.name.as_ref(),
            "value"
        );
        let changed_model = model.replace("val value: A = x", "val value: B = y");
        let changed_caller = caller.replace("def read: Int", "def read: Boolean");
        let (changed, errors, _) = analyze(&changed_model, &changed_caller, reverse);
        assert!(errors.is_empty(), "{errors:?}");
        let dotty::SourceSymbolSignature::Value(ty) = &changed
            .member_type_at(USE, changed_caller.find("b.value").unwrap() as u32 + 2)
            .unwrap()
            .info
            .signature
        else {
            panic!()
        };
        assert_eq!(ty.as_named().unwrap().name.as_ref(), "Boolean");
        // Snapshots stay readable after all newer stores and arenas were dropped.
        assert_eq!(old.member_type_at(USE, at).unwrap().info, old_type);
        let dotty::SourceSymbolSignature::Value(ty) = &old_type.signature else {
            panic!()
        };
        assert_eq!(ty.as_named().unwrap().name.as_ref(), "Int");
    }
}
