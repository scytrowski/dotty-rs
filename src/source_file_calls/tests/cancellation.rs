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

#[test]
fn navigation_construction_checks_every_member_and_preserves_exact_targets() {
    for text in [
        "",
        "class A; class B",
        "class A { val seed: Int = 1; def take(x: Int): Int = x; def take(x: Boolean): Int = 7 }; class B { def value(): Int = 40 }",
    ] {
        let (parsed, index, classes) = named_text(text);
        let parsed = Arc::new(parsed);
        let ordinary = SourceFileCalls::build(
            CallNames::Parsed(Arc::clone(&parsed)),
            &parsed.ast,
            &index,
            &classes,
            || Ok(()),
            std::convert::identity,
        )
        .unwrap();
        let counter = Budget::new(usize::MAX);
        let complete = SourceFileCalls::build_controlled(
            CallNames::Parsed(Arc::clone(&parsed)),
            &parsed.ast,
            &index,
            &classes,
            &counter,
        )
        .unwrap();
        assert_eq!(complete.classes, ordinary.classes);
        assert_eq!(complete.targets, ordinary.targets);
        let count = counter.calls.load(Ordering::Relaxed);
        assert!(
            count >= 2 + classes.len() + classes.iter().map(|c| c.members.len()).sum::<usize>()
        );
        for allowed in 0..count {
            assert!(matches!(
                SourceFileCalls::build_controlled(
                    CallNames::Parsed(Arc::clone(&parsed)),
                    &parsed.ast,
                    &index,
                    &classes,
                    &Budget::new(allowed)
                ),
                Err(AnalysisError::Cancelled(AnalysisCancelled))
            ));
            let retry = SourceFileCalls::build_controlled(
                CallNames::Parsed(Arc::clone(&parsed)),
                &parsed.ast,
                &index,
                &classes,
                &CancellationToken::new(),
            )
            .unwrap();
            assert_eq!(retry.classes, ordinary.classes);
            assert_eq!(retry.targets, ordinary.targets);
        }
    }
}

#[test]
fn navigation_rejection_retains_binding_identity_and_final_cancellation_wins() {
    let (parsed, index, mut classes) =
        named_text("class A { def value(): Int = 7 }; class B { def value(): Int = 40 }");
    let parsed = Arc::new(parsed);
    classes[0].members[0] = classes[1].members[0];
    let expected = DeclarationError::InvalidBinding {
        source: parsed.call_names.source(),
        tree: classes[1].methods().next().unwrap().tree,
    };
    assert_eq!(
        SourceFileCalls::build(
            CallNames::Parsed(Arc::clone(&parsed)),
            &parsed.ast,
            &index,
            &classes,
            || Ok(()),
            std::convert::identity
        )
        .unwrap_err(),
        expected
    );
    let counter = Budget::new(usize::MAX);
    assert_eq!(
        SourceFileCalls::build_controlled(
            CallNames::Parsed(Arc::clone(&parsed)),
            &parsed.ast,
            &index,
            &classes,
            &counter
        )
        .unwrap_err(),
        AnalysisError::Failed(expected)
    );
    for allowed in 0..counter.calls.load(Ordering::Relaxed) {
        assert!(matches!(
            SourceFileCalls::build_controlled(
                CallNames::Parsed(Arc::clone(&parsed)),
                &parsed.ast,
                &index,
                &classes,
                &Budget::new(allowed)
            ),
            Err(AnalysisError::Cancelled(AnalysisCancelled))
        ));
    }
}

#[test]
fn owned_names_builder_preserves_the_original_ranges() {
    let (parsed, index, classes) = named_text("class A { def value(): Int = 7 }");
    let expected = parsed
        .call_names
        .method_name(classes[0].methods().next().unwrap().tree)
        .unwrap();
    let calls = SourceFileCalls::new_controlled(
        parsed.call_names,
        &parsed.ast,
        &index,
        &classes,
        &CancellationToken::new(),
    )
    .unwrap();
    assert_eq!(
        calls
            .target(
                SourceId::from_index(3),
                classes[0].methods().next().unwrap().symbol
            )
            .unwrap()
            .name,
        expected
    );
}
