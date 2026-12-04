use super::*;
use crate::core::{Definitions, Packages, SemanticStore};
use crate::{AnalysisCancelled, AnalysisControl, CancellationToken, ClassPreparation};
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
fn every_classification_checkpoint_discards_only_its_work_and_can_retry_the_same_parse() {
    for text in [
        "",
        "class C { def good(): Int = 7 }",
        "class Café {\r\n def one(): Int = /* 😀 */ add(1)(\r\n def two(): Int = { val n = 7; take(n, }\r\n def good(): Int = 40\r\n}",
        "class C { val n: Int 1; def bad(): Int = take( }",
        "class C { def bad(): Int = take( } /*",
    ] {
        let (names, parsed) = parsed(text);
        let before = format!("{parsed:?};{names:?}");
        let expected = parsed.supports_call_recovery();
        let probe = Budget::new(usize::MAX);
        assert_eq!(
            parsed.supports_call_recovery_controlled(&probe),
            Ok(expected)
        );
        for allowed in 0..probe.calls.load(Ordering::Relaxed) {
            assert_eq!(
                parsed.supports_call_recovery_controlled(&Budget::new(allowed)),
                Err(AnalysisCancelled),
                "source={text:?} budget={allowed}"
            );
            assert_eq!(format!("{parsed:?};{names:?}"), before);
            assert_eq!(
                parsed.supports_call_recovery_controlled(&CancellationToken::new()),
                Ok(expected)
            );
        }
        let probe = Budget::new(usize::MAX);
        let expected = parsed.call_body_recovery();
        assert_eq!(
            parsed.call_body_recovery_controlled(&probe).unwrap(),
            expected
        );
        for allowed in 0..probe.calls.load(Ordering::Relaxed) {
            assert_eq!(
                parsed.call_body_recovery_controlled(&Budget::new(allowed)),
                Err(AnalysisCancelled)
            );
            assert_eq!(
                parsed
                    .call_body_recovery_controlled(&CancellationToken::new())
                    .unwrap(),
                expected
            );
        }
    }
}

#[test]
fn recovery_interruption_precedes_naming_and_keeps_an_earlier_unit_usable() {
    let mut store = SemanticStore::new();
    Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let earlier = crate::parse_source(
        SourceId::from_index(1),
        "class Earlier(val seed: Int)",
        Default::default(),
    )
    .unwrap()
    .bind(&mut store.names)
    .name("Earlier.scala", &mut store, &mut packages)
    .unwrap()
    .into_classes(&store)
    .unwrap();
    let text = "class Editing { def one(): Int = add(1)(\n def two(): Int = take(\n def good(): Int = 40\n}";
    let bound = |store: &mut SemanticStore| {
        crate::parse_source(SourceId::from_index(7), text, Default::default())
            .unwrap()
            .bind(&mut store.names)
    };
    let parsed = bound(&mut store);
    let before = store.checkpoint();
    let mark = packages.mark();
    let old = format!("{:?};{:?}", store.symbols, store.scopes);
    let probe = Budget::new(usize::MAX);
    assert!(parsed.supports_call_recovery_controlled(&probe).unwrap());
    assert!(matches!(
        parsed.prepare_classes_recovering_calls_controlled(
            "Editing.scala",
            &mut store,
            &mut packages,
            &Budget::new(probe.calls.load(Ordering::Relaxed) / 2)
        ),
        Err(AnalysisCancelled)
    ));
    assert_eq!(store.checkpoint(), before);
    assert_eq!(packages.mark(), mark);
    assert_eq!(format!("{:?};{:?}", store.symbols, store.scopes), old);
    assert!(crate::NamedClassSources::new([&earlier], &store).is_ok());
    let ClassPreparation::Prepared { file, diagnostics } = bound(&mut store)
        .prepare_classes_recovering_calls_controlled(
            "Editing.scala",
            &mut store,
            &mut packages,
            &CancellationToken::new(),
        )
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(file.recovered_bodies().len(), 2);
    assert!(
        diagnostics
            .iter()
            .all(|d| matches!(d, crate::PreparationDiagnostic::Syntax(_)))
    );
}
