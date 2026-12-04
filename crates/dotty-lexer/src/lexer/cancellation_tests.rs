use super::*;
use dotty_core::{AnalysisCancelled, AnalysisControl, AnalysisError, CancellationToken};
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
type ScanResult = Result<(Vec<RawItem>, Vec<LexerDiagnostic>), AnalysisError<RawLexerError>>;
fn scan(source: &str, allowed: usize) -> (ScanResult, usize) {
    let budget = Arc::new(Budget::new(allowed));
    let mut driver = RawLexer::new(source).unwrap().controlled(budget.clone());
    let result = (|| {
        let mut items = Vec::new();
        while let Some(item) = driver.next()? {
            items.push(item);
        }
        Ok((items, driver.diagnostics().to_vec()))
    })();
    if matches!(result, Err(AnalysisError::Cancelled(_))) {
        assert_eq!(
            driver.next(),
            Err(AnalysisError::Cancelled(AnalysisCancelled))
        );
    }
    (result, budget.calls.load(Ordering::Relaxed))
}
#[test]
fn raw_scans_keep_exact_items_and_issues_and_cancel_at_every_observed_checkpoint() {
    for source in [
        "",
        "class Café { val x: Int 0x } /* unclosed",
        "s\"hello $name ${f(7)}\"",
        "val xml = <a x='1'>{x}</a>",
        "val x = \"bad\\q\"\r\nval y = 1e+",
    ] {
        let mut ordinary = RawLexer::new(source).unwrap();
        let mut items = Vec::new();
        while let Some(item) = ordinary.next().unwrap() {
            items.push(item);
        }
        let expected = (items, ordinary.diagnostics().to_vec());
        let (actual, count) = scan(source, usize::MAX);
        assert_eq!(actual.unwrap(), expected);
        for allowed in 0..count {
            assert_eq!(
                scan(source, allowed).0,
                Err(AnalysisError::Cancelled(AnalysisCancelled))
            );
        }
        assert_eq!(scan(source, usize::MAX).0.unwrap(), expected);
    }
}
#[test]
fn cancellation_stops_inside_long_runs_without_returning_a_truncated_item() {
    let body = "a".repeat(4096);
    for source in [
        format!("/* {body} */"),
        format!("//{body}"),
        body.clone(),
        format!("`{body}`"),
        "+".repeat(4096),
        "1".repeat(4096),
        format!("\"{body}\""),
        format!("\"\"\"{body}\"\"\""),
        " ".repeat(4096),
        format!("s\"{body}\""),
        format!("\"\"\"x{}", "\"".repeat(4096)),
        format!("\"\\{}0041\"", "u".repeat(4096)),
    ] {
        let budget = Arc::new(Budget::new(if source.starts_with("s\"") { 4 } else { 2 }));
        let mut raw = RawLexer::new(&source)
            .unwrap()
            .with_analysis_control(budget);
        loop {
            match raw.next() {
                Ok(Some(_)) => {}
                Err(RawLexerError::AnalysisCancelled) => break,
                other => panic!("expected interruption within a run: {other:?}"),
            }
        }
        assert!(
            raw.cursor.position() < source.len() as u32,
            "source starts {:?}, cursor {}",
            &source[..source.len().min(12)],
            raw.cursor.position()
        );
        let position = raw.cursor.position();
        assert_eq!(raw.next(), Err(RawLexerError::AnalysisCancelled));
        assert_eq!(raw.cursor.position(), position);
        assert!(scan(&source, usize::MAX).0.is_ok());
    }
}
#[test]
fn a_precancelled_driver_never_returns_eof_or_a_source_diagnostic() {
    let token = Arc::new(CancellationToken::new());
    token.cancel();
    let mut driver = RawLexer::new("/* broken").unwrap().controlled(token);
    assert_eq!(
        driver.next(),
        Err(AnalysisError::Cancelled(AnalysisCancelled))
    );
    assert!(driver.diagnostics().is_empty());
}
