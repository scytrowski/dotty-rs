use super::*;
use crate::{AnalysisCancelled, AnalysisControl, CancellationToken};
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
fn cancelled_binding_discards_reports_but_retains_a_valid_name_prefix_for_retry() {
    let source = SourceId::from_index(7);
    for text in [
        "",
        "class Café { val hidden: Int 0x; def good(): Int = 7 } /* 😀 open",
    ] {
        let detached = || parse_source(source, text, Default::default()).unwrap();
        let seeded = || {
            let mut names = NameInterner::new();
            names.intern("owner");
            names
        };
        let mut expected_names = seeded();
        let expected = detached().bind(&mut expected_names);
        let probe = Budget::new(usize::MAX);
        let actual = detached().bind_controlled(&mut seeded(), &probe).unwrap();
        assert_eq!(format!("{actual:?}"), format!("{expected:?}"));
        if !text.is_empty() {
            assert!(matches!(
                actual.diagnostics[0],
                SyntaxDiagnostic::Lexer { .. }
            ));
            assert!(matches!(actual.diagnostics[1], SyntaxDiagnostic::Parser(_)));
            assert_eq!(
                actual.diagnostics[0].location(),
                actual.diagnostics[1].location()
            );
        }
        for allowed in 0..probe.calls.load(Ordering::Relaxed) {
            let mut names = seeded();
            let old = names.get("owner").unwrap();
            assert!(matches!(
                detached().bind_controlled(&mut names, &Budget::new(allowed)),
                Err(AnalysisCancelled)
            ));
            assert_eq!(names.resolve(old), "owner");
            let retained = names.spellings().collect::<Vec<_>>();
            assert!(
                expected_names
                    .spellings()
                    .collect::<Vec<_>>()
                    .starts_with(&retained)
            );
            let retry = detached()
                .bind_controlled(&mut names, &CancellationToken::new())
                .unwrap();
            assert_eq!(
                format!("{retry:?}"),
                format!("{expected:?}"),
                "budget={allowed}"
            );
        }
    }
}
