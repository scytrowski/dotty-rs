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
