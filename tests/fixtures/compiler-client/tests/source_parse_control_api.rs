//! Public-only file scanning/parsing, worker isolation and typed cancellation.
use dotty::core::{NameInterner, SourceId};
use dotty::{
    AnalysisCancelled, AnalysisControl, AnalysisError, CancellationToken, parse_source,
    parse_source_controlled,
};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
struct Budget {
    allowed: usize,
    calls: AtomicUsize,
}
impl Budget {
    fn new(allowed: usize) -> Self {
        Self {
            allowed,
            calls: AtomicUsize::new(0),
        }
    }
}
impl AnalysisControl for Budget {
    fn check(&self) -> Result<(), AnalysisCancelled> {
        if self.calls.fetch_add(1, Ordering::Relaxed) < self.allowed {
            Ok(())
        } else {
            Err(AnalysisCancelled)
        }
    }
}
fn snapshot(parsed: dotty::DetachedSource) -> String {
    let mut names = NameInterner::new();
    names.intern("session seed");
    format!("{:?}", parsed.bind(&mut names))
}
#[test]
fn controlled_file_results_match_syntax_and_typed_reports_or_leave_the_owner_untouched() {
    let source = SourceId::from_index(7);
    for text in [
        "",
        "class Café { val hidden: Int 0x; def good(): Int = 7 } /* 😀 open",
        "class Box[T](val value: T); class Use { def f(b: Box[Int]): Int = b.value }",
        "class C { def run(): Int = only(7,1,true,\r\n}",
    ] {
        let expected = snapshot(parse_source(source, text, Default::default()).unwrap());
        let probe = Arc::new(Budget::new(usize::MAX));
        assert_eq!(
            snapshot(
                parse_source_controlled(source, text, Default::default(), probe.clone()).unwrap()
            ),
            expected
        );
        let count = probe.calls.load(Ordering::Relaxed);
        let mut names = NameInterner::new();
        names.intern("owner");
        for allowed in 0..count {
            assert!(matches!(
                parse_source_controlled(
                    source,
                    text,
                    Default::default(),
                    Arc::new(Budget::new(allowed))
                ),
                Err(AnalysisError::Cancelled(AnalysisCancelled))
            ));
            assert_eq!(names.spellings().collect::<Vec<_>>(), ["owner"]);
        }
        assert_eq!(
            snapshot(
                parse_source_controlled(
                    source,
                    text,
                    Default::default(),
                    Arc::new(CancellationToken::new())
                )
                .unwrap()
            ),
            expected
        );
        // Both diagnostic ADTs remain available before the client formats text.
        if text.contains("hidden") {
            let parsed = parse_source_controlled(
                source,
                text,
                Default::default(),
                Arc::new(CancellationToken::new()),
            )
            .unwrap()
            .bind(&mut names);
            assert!(
                parsed
                    .diagnostics
                    .iter()
                    .any(|d| matches!(d, dotty::SyntaxDiagnostic::Lexer { .. }))
            );
            assert!(
                parsed
                    .diagnostics
                    .iter()
                    .any(|d| matches!(d, dotty::SyntaxDiagnostic::Parser(_)))
            );
        }
    }
}
#[test]
fn cancelled_parse_workers_return_no_bindable_results_and_a_fresh_batch_binds_in_input_order() {
    let inputs = [
        "class A { def value(): Int = 40 }",
        "class B { def value(): Int = 7 }",
    ];
    let stopped = Arc::new(Budget::new(2));
    let results = std::thread::scope(|scope| {
        inputs
            .iter()
            .enumerate()
            .map(|(i, text)| {
                let stopped = stopped.clone();
                scope.spawn(move || {
                    parse_source_controlled(
                        SourceId::from_index(i as u32),
                        text,
                        Default::default(),
                        stopped,
                    )
                })
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|h| h.join().unwrap())
            .collect::<Vec<_>>()
    });
    assert!(
        results
            .into_iter()
            .all(|r| matches!(r, Err(AnalysisError::Cancelled(AnalysisCancelled))))
    );
    let fresh = Arc::new(CancellationToken::new());
    let results = std::thread::scope(|scope| {
        inputs
            .iter()
            .enumerate()
            .map(|(i, text)| {
                let fresh = fresh.clone();
                scope.spawn(move || {
                    parse_source_controlled(
                        SourceId::from_index(i as u32),
                        text,
                        Default::default(),
                        fresh,
                    )
                })
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|h| h.join().unwrap().unwrap())
            .collect::<Vec<_>>()
    });
    let mut owner = NameInterner::new();
    let parsed: Vec<_> = results.into_iter().map(|p| p.bind(&mut owner)).collect();
    assert!(parsed.iter().all(|p| p.diagnostics.is_empty()));
    assert!(owner.get("A").unwrap().index() < owner.get("B").unwrap().index());
}
