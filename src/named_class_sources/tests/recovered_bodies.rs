use super::*;

#[test]
fn recovered_sources_share_partial_and_provisional_views_without_naming_twice() {
    for reverse in [false, true] {
        let mut store = SemanticStore::new();
        let defs = Definitions::bootstrap(&mut store);
        let mut packages = Packages::new();
        let ops = named(
            7,
            "class Ops { def value(n: Int): Int = n; def add(a: Int)(b: Int): Int = a + b }",
            &mut store,
            &mut packages,
        );
        let text = "class Use {\n def before(o: Ops): Int = o.value(7)\n def editing(o: Ops): Int = o.add(1)(\n def after(o: Ops): Int = o.value(8)\n def bad(o: Ops): Int = o.value(false)\n}";
        let parsed = crate::parse_source(SourceId::from_index(2), text, Default::default())
            .unwrap()
            .bind(&mut store.names);
        let (use_file, syntax) = parsed
            .prepare_classes_recovering_calls("Use.scala", &mut store, &mut packages)
            .into_parts();
        assert_eq!(syntax.len(), 4, "{syntax:?}");
        let use_file = use_file.unwrap();
        let entry = named(
            9,
            "class Entry { def read(u: Use, o: Ops): Int = u.before(o) }",
            &mut store,
            &mut packages,
        );
        let files = if reverse {
            [&entry, &use_file, &ops]
        } else {
            [&ops, &use_file, &entry]
        };
        let sources = NamedClassSources::new(files, &store).unwrap();
        let mut arena = AstArena::new();
        let mut bindings = ClassHeaderBindings::default();
        let mut headers = crate::ClassHeaderPhase::prepare(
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
        let mut phase = crate::MemberSignaturePhase::new(&selection, &mut store, defs, &packages);
        phase.complete_all(NoResolver);
        let (report, work) = phase.finish_with_body_work();
        assert!(report.failures.is_empty() && report.blockages.is_empty());
        let editing = use_file.recovered_bodies()[0].declaration;
        assert!(report.ready.contains(&editing.symbol));
        assert!(
            work.members(use_file.classes()[0].symbol)
                .unwrap()
                .any(|(id, why)| id == editing.symbol
                    && why == Some(&crate::BodySkipReason::UnavailableBody))
        );
        let mut bodies = crate::CheckedClassBodies::default();
        let mut errors = Vec::new();
        for class in headers.ready {
            let (body, report) =
                work.check(class, &mut store, defs, &packages, &mut arena, NoResolver);
            errors.extend(report.into_semantic_diagnostics(&sources));
            bodies.record(body).unwrap();
        }
        assert_eq!(errors.len(), 1, "{errors:?}");
        let crate::SemanticIssue::Typing(error) = &errors[0].issue else {
            panic!()
        };
        assert!(
            matches!(error.error(),crate::typer::TyperError::ApplicationArgumentTypeMismatch {expected,actual,..} if *expected==defs.int && *actual==defs.boolean)
        );
        assert_eq!(
            &text[error.location().unwrap().span().range().start() as usize
                ..error.location().unwrap().span().range().end() as usize],
            "false"
        );
        let use_class = use_file.classes()[0].symbol;
        assert!(
            matches!(bodies.complete(use_class),Err(crate::CheckedBodyError::Partial(id)) if id==use_class)
        );
        assert!(
            bodies
                .bindings(use_class)
                .unwrap()
                .get(use_file.source(), editing.tree)
                .is_none()
        );
        let checked = crate::ResolvedMemberIndex::build_with_headers(
            &sources, &bodies, &bindings, &arena, &store,
        );
        for token in ["value(7)", "value(8)"] {
            assert!(
                checked
                    .call_at(use_file.source(), text.find(token).unwrap() as u32)
                    .is_some()
            );
        }
        assert!(
            checked
                .call_at(use_file.source(), text.find("add(1)").unwrap() as u32)
                .is_none()
        );
        let original_add = ops.classes()[0].methods().nth(1).unwrap().symbol;
        let pending =
            crate::IncompleteCallIndex::from_named_sources(&sources, store, defs, packages);
        let cursor = text.find("(1)(").unwrap() as u32 + 5;
        let help = pending.at(use_file.source(), cursor).unwrap();
        assert_eq!(help.candidates.len(), 1);
        assert_eq!(help.candidates[0].method, original_add);
        assert_eq!(help.candidates[0].active_clause, 1);
    }
}

#[test]
fn a_skipped_body_alone_still_prevents_a_complete_class() {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let file = crate::parse_source(
        SourceId::from_index(7),
        "class A { def good(): Int = 7; def editing(): Int = missing( }",
        Default::default(),
    )
    .unwrap()
    .bind(&mut store.names)
    .prepare_classes_recovering_calls("A.scala", &mut store, &mut packages)
    .into_parts()
    .0
    .unwrap();
    let sources = NamedClassSources::new([&file], &store).unwrap();
    let mut arena = AstArena::new();
    let mut bindings = ClassHeaderBindings::default();
    let mut headers = crate::ClassHeaderPhase::prepare(
        &sources,
        &mut store,
        defs,
        &packages,
        &mut arena,
        &mut bindings,
    );
    headers.complete_all();
    let ready = headers.finish().ready;
    let selection = sources.member_signatures(ready, &store).unwrap();
    let mut phase = crate::MemberSignaturePhase::new(&selection, &mut store, defs, &packages);
    phase.complete_all(NoResolver);
    let (signatures, work) = phase.finish_with_body_work();
    assert!(signatures.failures.is_empty());
    let (body, report) = work.check(
        file.classes()[0].symbol,
        &mut store,
        defs,
        &packages,
        &mut arena,
        NoResolver,
    );
    assert!(report.errors.is_empty());
    assert!(matches!(body, crate::CheckedClassBody::Partial(_)));
}

#[test]
fn direct_class_typing_cannot_emit_a_recovered_call_with_complete_operands() {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let file = crate::parse_source(
        SourceId::from_index(7),
        "class A { def value(n: Int): Int = n; def editing(): Int = value(7 }",
        Default::default(),
    )
    .unwrap()
    .bind(&mut store.names)
    .prepare_classes_recovering_calls("A.scala", &mut store, &mut packages)
    .into_parts()
    .0
    .unwrap();
    let sources = NamedClassSources::new([&file], &store).unwrap();
    let mut arena = AstArena::new();
    let mut bindings = ClassHeaderBindings::default();
    let mut headers = crate::ClassHeaderPhase::prepare(
        &sources,
        &mut store,
        defs,
        &packages,
        &mut arena,
        &mut bindings,
    );
    headers.complete_all();
    assert!(headers.finish().failures.is_empty());
    let editing = file.recovered_bodies()[0].declaration.symbol;
    let error = crate::type_class_body(
        &file.classes()[0],
        file.ast(),
        file.index(),
        &mut store,
        defs,
        &packages,
        &mut AstArena::new(),
    )
    .unwrap_err();
    assert!(
        matches!(error,crate::ClassBodyError::Member {error:crate::typer::TyperError::SourceBodyUnavailable {symbol},..} if symbol==editing)
    );
}

#[test]
fn a_real_signature_error_keeps_precedence_over_the_unavailable_body_reason() {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let file = crate::parse_source(
        SourceId::from_index(7),
        "class A { def editing(x: Missing): Int = f( }",
        Default::default(),
    )
    .unwrap()
    .bind(&mut store.names)
    .prepare_classes_recovering_calls("A.scala", &mut store, &mut packages)
    .into_parts()
    .0
    .unwrap();
    let sources = NamedClassSources::new([&file], &store).unwrap();
    let mut arena = AstArena::new();
    let mut bindings = ClassHeaderBindings::default();
    let mut headers = crate::ClassHeaderPhase::prepare(
        &sources,
        &mut store,
        defs,
        &packages,
        &mut arena,
        &mut bindings,
    );
    headers.complete_all();
    let ready = headers.finish().ready;
    let selection = sources.member_signatures(ready, &store).unwrap();
    let mut phase = crate::MemberSignaturePhase::new(&selection, &mut store, defs, &packages);
    phase.complete_all(NoResolver);
    let (report, work) = phase.finish_with_body_work();
    assert!(matches!(
        report.failures.as_slice(),
        [crate::MemberSignatureFailure::Typing { .. }]
    ));
    let (_, reason) = work
        .members(file.classes()[0].symbol)
        .unwrap()
        .next()
        .unwrap();
    assert_eq!(reason, Some(&crate::BodySkipReason::Rejected));
}

#[test]
fn admitted_and_conservatively_probed_files_keep_one_provider_identity() {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let ops = named(
        7,
        "class Ops { def add(a: Int)(b: Int): Int = a + b }",
        &mut store,
        &mut packages,
    );
    let text = "class Use { def editing(o: Ops): Int = o.add(1)( }";
    let file = crate::parse_source(SourceId::from_index(2), text, Default::default())
        .unwrap()
        .bind(&mut store.names)
        .prepare_classes_recovering_calls("Use.scala", &mut store, &mut packages)
        .into_parts()
        .0
        .unwrap();
    let sources = NamedClassSources::new([&ops, &file], &store).unwrap();
    prepare_bodies(&sources, &mut store, defs, &packages);
    let legacy = "class Other { def editing(o: Ops): Int = o.add(1)(";
    let parsed = crate::parse_source(SourceId::from_index(9), legacy, Default::default())
        .unwrap()
        .bind(&mut store.names);
    assert!(!parsed.supports_call_recovery());
    let pending = crate::IncompleteCallIndex::build(
        &sources,
        [("Other.scala", parsed)],
        store,
        defs,
        packages,
    );
    let method = ops.classes()[0].methods().next().unwrap().symbol;
    for (source, cursor) in [
        (file.source(), text.find("add(1)(").unwrap() as u32 + 7),
        (SourceId::from_index(9), legacy.len() as u32),
    ] {
        let help = pending.at(source, cursor).unwrap();
        assert_eq!(help.candidates[0].method, method);
        assert_eq!(help.candidates[0].active_clause, 1);
    }
}
