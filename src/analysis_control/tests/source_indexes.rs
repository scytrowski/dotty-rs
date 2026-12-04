use super::*;

fn query_snapshot(index: &ResolvedMemberIndex, files: &[NamedClassSource]) -> Vec<String> {
    let mut result = Vec::new();
    for file in files {
        let end = file
            .ast()
            .get(file.named().syntax().root)
            .position
            .unwrap()
            .span()
            .range()
            .end();
        for at in 0..end {
            if let Some(site) = index.symbol_at(file.source(), at) {
                result.push(format!(
                    "{:?}:{at}:{site:?}:{:?}:{:?}",
                    file.source(),
                    index.symbol_info_at(file.source(), at),
                    index.references_to(site.symbol)
                ));
            }
        }
    }
    result.push(format!("{:?}", index.diagnostics()));
    result
}

#[test]
fn checked_index_cancellation_is_read_only_at_every_checkpoint_and_keeps_old_views() {
    for reverse in [false, true] {
        let mut texts = [
            "class Base(seed: Int) { val answer: Int = seed; def take(x: Int): Int = x }",
            "class Use(n: Int) extends Base(n) { def value(b: Base): Int = { val local = b.answer; b.take(local) }; def bad(): Int = false }",
        ];
        if reverse {
            texts.reverse();
        }
        let (mut store, defs, packages, files) = prepare(&texts);
        let sources = NamedClassSources::new(&files, &store).unwrap();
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
        let ready = headers.finish().ready;
        let selection = sources
            .member_signatures(ready.iter().copied(), &store)
            .unwrap();
        let mut members = MemberSignaturePhase::new(&selection, &mut store, defs, &packages);
        members.complete_all(NoResolver);
        let (_, work) = members.finish_with_body_work();
        let mut bodies = CheckedClassBodies::default();
        for class in ready {
            let (body, _) = work.check(class, &mut store, defs, &packages, &mut arena, NoResolver);
            bodies.record(body).unwrap();
        }
        let previous =
            ResolvedMemberIndex::build_with_headers(&sources, &bodies, &bindings, &arena, &store);
        let snapshot = query_snapshot(&previous, &files);
        assert!(snapshot.len() > 20);
        let store_before = store.checkpoint();
        let arena_before = arena.checkpoint();
        let counter = Budget::new(usize::MAX);
        let complete = ResolvedMemberIndex::build_with_headers_controlled(
            &sources, &bodies, &bindings, &arena, &store, &counter,
        )
        .unwrap();
        assert_eq!(query_snapshot(&complete, &files), snapshot);
        let count = counter.calls.load(Ordering::Relaxed);
        assert!(count > 20);
        for allowed in 0..count {
            assert!(matches!(
                ResolvedMemberIndex::build_with_headers_controlled(
                    &sources,
                    &bodies,
                    &bindings,
                    &arena,
                    &store,
                    &Budget::new(allowed)
                ),
                Err(AnalysisCancelled)
            ));
            assert_eq!(store.checkpoint(), store_before);
            assert_eq!(arena.checkpoint(), arena_before);
            assert_eq!(query_snapshot(&previous, &files), snapshot);
        }
        let retry = ResolvedMemberIndex::build_with_headers_controlled(
            &sources,
            &bodies,
            &bindings,
            &arena,
            &store,
            &CancellationToken::new(),
        )
        .unwrap();
        assert_eq!(query_snapshot(&retry, &files), snapshot);
        let ordinary = ResolvedMemberIndex::build(&sources, &bodies, &arena, &store);
        let controlled = ResolvedMemberIndex::build_controlled(
            &sources,
            &bodies,
            &arena,
            &store,
            &CancellationToken::new(),
        )
        .unwrap();
        assert_eq!(
            query_snapshot(&ordinary, &files),
            query_snapshot(&controlled, &files)
        );
    }
}

#[test]
fn an_empty_checked_index_observes_cancellation_before_publishing() {
    let (store, _, _, files) = prepare(&[]);
    let sources = NamedClassSources::new(&files, &store).unwrap();
    assert!(matches!(
        ResolvedMemberIndex::build_controlled(
            &sources,
            &CheckedClassBodies::default(),
            &AstArena::new(),
            &store,
            &Budget::new(0)
        ),
        Err(AnalysisCancelled)
    ));
}

// Cross-session retries compare copied presentation structure, not semantic IDs.
fn copied_type(ty: &SourceType) -> String {
    match &ty.kind {
        SourceTypeKind::Named(named) => named.name.to_string(),
        SourceTypeKind::Applied {
            constructor,
            arguments,
        } => format!(
            "{}[{}]",
            copied_type(constructor),
            arguments
                .iter()
                .map(copied_type)
                .collect::<Vec<_>>()
                .join(",")
        ),
        other => panic!("unexpected fixture type: {other:?}"),
    }
}
fn copied_parameters(parameters: &[SourceSignatureParameter]) -> Vec<(String, String)> {
    parameters
        .iter()
        .map(|p| (p.name.to_string(), copied_type(&p.ty)))
        .collect()
}

fn provisional_attempt(
    allowed: Option<usize>,
    legacy: bool,
    expression: &str,
    reverse: bool,
) -> (Result<String, AnalysisCancelled>, usize) {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let text = if legacy {
        "class Use(n: Int) extends Base(n + 1,\n".to_owned()
    } else {
        format!(
            "class Use {{ def good(): Int = 7; def run(b: Box[Int]): Any = {{ val saved = 7; {expression}\n}} }}"
        )
    };
    let mut inputs = [
        (
            7,
            "Box.scala",
            "class Base(first: Int, last: Int); class Box[T](value: T, tail: Int) { def keep(x: T, y: Int): T = x; def pick(a: T, b: Int, c: Int, d: Boolean): T = a; def pick(a: T, b: Int, c: Boolean, d: Int): T = a }",
        ),
        (2, "Use.scala", text.as_str()),
    ];
    if reverse {
        inputs.reverse();
    }
    let mut files = Vec::new();
    let mut unfinished = Vec::new();
    for (id, filename, content) in inputs {
        let parsed = parse_source(SourceId::from_index(id), content, Default::default())
            .unwrap()
            .bind(&mut store.names);
        if legacy && id == 2 {
            unfinished.push((filename, parsed));
        } else {
            files.push(
                parsed
                    .prepare_classes_recovering_calls(filename, &mut store, &mut packages)
                    .into_parts()
                    .0
                    .unwrap(),
            );
        }
    }
    let sources = NamedClassSources::new(&files, &store).unwrap();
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
    let ready = headers.finish().ready;
    let selection = sources.member_signatures(ready, &store).unwrap();
    MemberSignaturePhase::new(&selection, &mut store, defs, &packages).complete_all(NoResolver);
    let budget = Arc::new(Budget::new(allowed.unwrap_or(usize::MAX)));
    let pending = match (legacy, allowed) {
        (true, Some(_)) => IncompleteCallIndex::build_controlled(
            &sources,
            unfinished,
            store,
            defs,
            packages,
            budget.clone(),
        ),
        (false, Some(_)) => IncompleteCallIndex::from_named_sources_controlled(
            &sources,
            store,
            defs,
            packages,
            budget.clone(),
        ),
        (true, None) => Ok(IncompleteCallIndex::build(
            &sources, unfinished, store, defs, packages,
        )),
        (false, None) => Ok(IncompleteCallIndex::from_named_sources(
            &sources, store, defs, packages,
        )),
    };
    let at = text.rfind('\n').unwrap() as u32;
    (
        pending.map(|index| {
            if legacy || expression.starts_with("new ") {
                index
                    .primary_constructor_at(SourceId::from_index(2), at)
                    .map(|view| {
                        format!(
                            "Some({:?})",
                            (
                                view.active_parameter,
                                copied_type(view.instance),
                                copied_parameters(view.parameters)
                            )
                        )
                    })
                    .unwrap_or_else(|| "None".into())
            } else {
                index
                    .at(SourceId::from_index(2), at)
                    .map(|view| {
                        format!(
                            "Some({:?})",
                            view.candidates
                                .iter()
                                .map(|c| (
                                    c.name.to_string(),
                                    c.active_parameter,
                                    copied_parameters(c.parameters),
                                    copied_type(&c.result)
                                ))
                                .collect::<Vec<_>>()
                        )
                    })
                    .unwrap_or_else(|| "None".into())
            }
        }),
        budget.calls.load(Ordering::Relaxed),
    )
}

#[test]
fn provisional_method_allocation_and_parent_builds_never_publish_cancelled_candidates() {
    for reverse in [false, true] {
        for (legacy, expression) in [
            (false, "b.pick(saved, 1,"),
            (false, "new Box[Int](saved,"),
            (true, ""),
        ] {
            let (ordinary, _) = provisional_attempt(None, legacy, expression, reverse);
            let (controlled, count) =
                provisional_attempt(Some(usize::MAX), legacy, expression, reverse);
            assert_eq!(controlled, ordinary);
            assert!(
                controlled.unwrap().starts_with("Some("),
                "{expression}, legacy={legacy}"
            );
            assert!(count > 5);
            for allowed in 0..count {
                assert_eq!(
                    provisional_attempt(Some(allowed), legacy, expression, reverse).0,
                    Err(AnalysisCancelled)
                );
            }
            // Retry owns a fresh disposable store; no transient IDs cross sessions.
            assert_eq!(
                provisional_attempt(Some(usize::MAX), legacy, expression, reverse).0,
                ordinary
            );
        }
    }
}

#[test]
fn an_ill_typed_provisional_prefix_remains_a_successful_empty_view() {
    for reverse in [false, true] {
        let (ordinary, _) = provisional_attempt(None, false, "b.keep(false,", reverse);
        let (controlled, _) =
            provisional_attempt(Some(usize::MAX), false, "b.keep(false,", reverse);
        assert_eq!(ordinary.unwrap(), "None");
        assert_eq!(controlled.unwrap(), "None");
    }
}
