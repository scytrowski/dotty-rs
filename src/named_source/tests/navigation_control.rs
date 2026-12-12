use super::*;
use crate::{AnalysisCancelled, AnalysisControl, AnalysisError, CancellationToken};
use std::sync::atomic::{AtomicUsize, Ordering};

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
fn file(text: &str) -> (SemanticStore, NamedClassSource) {
    let mut store = SemanticStore::new();
    let file = crate::parse_source(SourceId::from_index(7), text, Default::default())
        .unwrap()
        .bind(&mut store.names)
        .name("A.scala", &mut store, &mut Packages::new())
        .unwrap()
        .into_classes(&store)
        .unwrap();
    (store, file)
}
const TEXT: &str = "class A { val seed: Int = 1; def take(x: Int): Int = x; def take(x: Boolean): Int = 7 }; class B { def value(): Int = 40 }";

#[test]
fn every_cold_checkpoint_leaves_cache_empty_and_same_source_can_retry() {
    for text in ["", TEXT] {
        let (_, probe_file) = file(text);
        let counter = Budget::new(usize::MAX);
        probe_file.navigation_controlled(&counter).unwrap();
        for allowed in 0..counter.calls.load(Ordering::Relaxed) {
            let (store, file) = file(text);
            let before = format!("{:?};{:?};{:?}", file, store.symbols, store.scopes);
            assert!(matches!(
                file.navigation_controlled(&Budget::new(allowed)),
                Err(AnalysisError::Cancelled(AnalysisCancelled))
            ));
            assert!(file.navigation.get().is_none(), "budget={allowed}");
            assert_eq!(
                format!("{:?};{:?};{:?}", file, store.symbols, store.scopes),
                before
            );
            let calls = file
                .navigation_controlled(&CancellationToken::new())
                .unwrap();
            assert!(std::ptr::eq(calls, file.navigation().unwrap()));
            assert!(std::ptr::eq(
                calls.call_names(),
                &file.named().syntax().call_names
            ));
            for class in file.classes() {
                for method in class.methods() {
                    let target = calls.target(file.source(), method.symbol).unwrap();
                    assert_eq!(
                        target.name,
                        calls.call_names().method_name(method.tree).unwrap()
                    );
                    assert_eq!(
                        target.declaration,
                        file.ast().get(method.tree).position.unwrap().span().range()
                    );
                    assert_eq!(target.source, file.source());
                }
            }
        }
    }
}

#[test]
fn warm_success_and_failure_check_cancellation_without_replacing_cached_results() {
    for invalid in [false, true] {
        let (_, mut file) = file(TEXT);
        if invalid {
            file.classes.reverse();
        }
        let expected = file.navigation();
        for allowed in [0, 1] {
            assert!(matches!(
                file.navigation_controlled(&Budget::new(allowed)),
                Err(AnalysisError::Cancelled(AnalysisCancelled))
            ));
            assert!(file.navigation.get().is_some());
        }
        let retry = file.navigation_controlled(&CancellationToken::new());
        match (expected, retry) {
            (Ok(a), Ok(b)) => assert!(std::ptr::eq(a, b)),
            (Err(a), Err(AnalysisError::Failed(b))) => assert_eq!(a, b),
            other => panic!("mismatched cached results: {other:?}"),
        }
    }
}

#[test]
fn cancelled_validation_failure_is_not_cached_but_completed_failure_is() {
    let (_, mut probe) = file(TEXT);
    probe.classes.reverse();
    let counter = Budget::new(usize::MAX);
    let expected = probe.navigation_controlled(&counter).unwrap_err();
    assert!(matches!(
        expected,
        AnalysisError::Failed(DeclarationError::InvalidBinding { .. })
    ));
    for allowed in 0..counter.calls.load(Ordering::Relaxed) {
        let (_, mut file) = file(TEXT);
        file.classes.reverse();
        assert!(matches!(
            file.navigation_controlled(&Budget::new(allowed)),
            Err(AnalysisError::Cancelled(AnalysisCancelled))
        ));
        assert!(file.navigation.get().is_none());
        assert_eq!(
            file.navigation_controlled(&CancellationToken::new())
                .unwrap_err(),
            expected
        );
        assert!(matches!(file.navigation.get(), Some(Err(_))));
    }
}

#[test]
fn concurrent_cold_readers_return_the_same_published_index() {
    let (_, file) = file(TEXT);
    let barrier = std::sync::Barrier::new(4);
    std::thread::scope(|scope| {
        let joins: Vec<_> = (0..4)
            .map(|i| {
                let file = &file;
                let barrier = &barrier;
                scope.spawn(move || {
                    barrier.wait();
                    if i % 2 == 0 {
                        file.navigation().unwrap()
                    } else {
                        file.navigation_controlled(&CancellationToken::new())
                            .unwrap()
                    }
                })
            })
            .collect();
        for join in joins {
            assert!(std::ptr::eq(
                join.join().unwrap(),
                file.navigation().unwrap()
            ));
        }
    });
}

#[test]
fn a_cancelled_reader_keeps_a_concurrent_readers_complete_result() {
    struct Paused {
        calls: AtomicUsize,
        barrier: std::sync::Barrier,
        token: CancellationToken,
    }
    impl AnalysisControl for Paused {
        fn check(&self) -> Result<(), AnalysisCancelled> {
            if self.calls.fetch_add(1, Ordering::Relaxed) == 1 {
                self.barrier.wait();
                self.barrier.wait();
            }
            self.token.check()
        }
    }
    let (_, file) = file(TEXT);
    let control = Paused {
        calls: AtomicUsize::new(0),
        barrier: std::sync::Barrier::new(2),
        token: CancellationToken::new(),
    };
    std::thread::scope(|scope| {
        let pending = scope.spawn(|| file.navigation_controlled(&control));
        control.barrier.wait();
        let published = file.navigation().unwrap();
        control.token.cancel();
        control.barrier.wait();
        assert!(matches!(
            pending.join().unwrap(),
            Err(AnalysisError::Cancelled(AnalysisCancelled))
        ));
        assert!(std::ptr::eq(
            published,
            file.navigation_controlled(&CancellationToken::new())
                .unwrap()
        ));
    });
}
