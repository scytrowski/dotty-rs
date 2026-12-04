use super::*;
use crate::{DetachedParse, ParserFeatures};
use dotty_core::{AnalysisCancelled, CancellationToken, NameInterner, SourceId, SourceText};
use dotty_lexer::ContextualScanner;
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
fn parse(text: &str, control: &dyn AnalysisControl) -> Result<DetachedParse, AnalysisCancelled> {
    DetachedParse::parse_controlled(
        SourceText::new(text).unwrap(),
        SourceId::from_index(7),
        ContextualScanner::new(text).unwrap(),
        ParserFeatures::default(),
        control,
    )
}
fn bind(result: DetachedParse) -> String {
    let mut names = NameInterner::new();
    names.intern("already in the session");
    format!("{:?}", result.into_session(&mut names))
}
#[test]
fn controlled_parses_keep_exact_ast_diagnostics_and_ranges_or_discard_every_partial_result() {
    for text in [
        "",
        "class Café { val hidden: Int 1; def f(x: Int): Int = { val n = x + 1; if n > 0 then n else 0 } }",
        "class C:\r\n  def f(x: Int): Int =\r\n    x match\r\n      case 0 => 7\r\n      case _ => x\r\nend C",
        "class Base(n: Int); class Box[T](val value: T); class Use(start: Int) extends Base(start) { def f(b: Box[Int]): Int = b.value }",
        "class Broken { def f(a: Int,b: Int,c: Boolean,d: Int): Int = a; def use(): Int = f(7,1,true,\n}",
        "import scala.language.postfixOps\nobject O { given Int = 7; extension (x: Int) def twice = x + x }",
        "class Broken { def f( = { val = ; ??? } /* 😀 */ }",
        "val x = s\"hello $name ${f(7)}\"; val xml = <a>{x}</a>",
        "val f = (a: Int, b: Int) => a; val g = (x: Int) => x",
    ] {
        let expected = bind(DetachedParse::parse(
            SourceText::new(text).unwrap(),
            SourceId::from_index(7),
            ContextualScanner::new(text).unwrap(),
            ParserFeatures::default(),
        ));
        let control = Budget::new(usize::MAX);
        assert_eq!(bind(parse(text, &control).unwrap()), expected);
        let count = control.calls.load(Ordering::Relaxed);
        assert!(count >= 2);
        for allowed in 0..count {
            assert!(
                matches!(parse(text, &Budget::new(allowed)), Err(AnalysisCancelled)),
                "source={text:?}, budget={allowed}"
            );
        }
        assert_eq!(
            bind(parse(text, &CancellationToken::new()).unwrap()),
            expected
        );
    }
}

#[test]
fn binding_interruptions_keep_old_names_and_retry_produces_the_exact_parse() {
    for text in [
        "",
        "import a.{b as c}; class Café[T](private val x: T) { def f = s\"😀 $x\" }",
        "class Broken { val hidden: Int 1; def bad( = ; }",
    ] {
        let detached = || parse(text, &CancellationToken::new()).unwrap();
        let seeded = || {
            let mut names = NameInterner::new();
            names.intern("already in the session");
            names
        };
        let mut expected_names = seeded();
        let expected = format!("{:?}", detached().into_session(&mut expected_names));
        let probe = Budget::new(usize::MAX);
        let mut names = seeded();
        let complete = detached()
            .into_session_controlled(&mut names, &probe)
            .unwrap();
        assert_eq!(format!("{complete:?}"), expected);
        for allowed in 0..probe.calls.load(Ordering::Relaxed) {
            let mut names = seeded();
            let old = names.get("already in the session").unwrap();
            assert!(matches!(
                detached().into_session_controlled(&mut names, &Budget::new(allowed)),
                Err(AnalysisCancelled)
            ));
            assert_eq!(names.resolve(old), "already in the session");
            let retained = names.spellings().collect::<Vec<_>>();
            assert!(
                expected_names
                    .spellings()
                    .collect::<Vec<_>>()
                    .starts_with(&retained)
            );
            let retry = detached()
                .into_session_controlled(&mut names, &CancellationToken::new())
                .unwrap();
            assert_eq!(format!("{retry:?}"), expected, "budget={allowed}");
            assert_eq!(
                names.spellings().collect::<Vec<_>>(),
                expected_names.spellings().collect::<Vec<_>>()
            );
        }
    }
}

struct RecordingSource {
    token: Token,
    calls: Cell<usize>,
}
impl TokenSource for &RecordingSource {
    fn current(&self) -> &Token {
        self.calls.set(self.calls.get() + 1);
        &self.token
    }
    fn position(&self) -> usize {
        self.calls.set(self.calls.get() + 1);
        7
    }
    fn advance(&mut self) {
        self.calls.set(self.calls.get() + 1);
    }
    fn lookahead(&mut self, _: usize) -> &Token {
        self.calls.set(self.calls.get() + 1);
        &self.token
    }
    fn observe(&mut self, _: ScannerEvent) {
        self.calls.set(self.calls.get() + 1);
    }
}
#[test]
fn cancelled_token_adapter_latches_eof_and_stable_progress_without_using_the_source_again() {
    let source = RecordingSource {
        token: Token::new(TokenKind::Identifier, TextRange::new(0, 1).unwrap()),
        calls: Cell::new(0),
    };
    let token = CancellationToken::new();
    let cancelled = Cell::new(false);
    let mut adapter = ControlledTokens::new(&source, &token, &cancelled);
    assert_eq!(adapter.position(), 7);
    token.cancel();
    assert_eq!(adapter.lookahead(1).kind, TokenKind::Identifier);
    assert_eq!(adapter.current().kind, TokenKind::Identifier);
    adapter.advance();
    let calls = source.calls.get();
    assert_eq!(adapter.current().kind, TokenKind::Eof);
    assert_eq!(adapter.position(), 8);
    adapter.advance();
    adapter.observe(ScannerEvent::Indented);
    adapter.observe_at(3, ScannerEvent::Outdented);
    assert_eq!(adapter.lookahead(99).kind, TokenKind::Eof);
    assert_eq!(adapter.position(), 8);
    assert_eq!(source.calls.get(), calls);
}
#[test]
fn a_precancelled_parse_does_not_read_its_token_source() {
    let source = RecordingSource {
        token: Token::new(TokenKind::Eof, TextRange::new(0, 0).unwrap()),
        calls: Cell::new(0),
    };
    let token = CancellationToken::new();
    token.cancel();
    assert!(matches!(
        DetachedParse::parse_controlled(
            SourceText::new("").unwrap(),
            SourceId::from_index(0),
            &source,
            Default::default(),
            &token
        ),
        Err(AnalysisCancelled)
    ));
    assert_eq!(source.calls.get(), 0);
}
