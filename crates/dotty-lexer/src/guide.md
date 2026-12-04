## Read the lossless raw stream

Keep the source buffer to interpret token and trivia ranges. Raw token kinds
classify spellings; later scanning, parsing, and typing interpret their values.
A recovered stream can contain diagnostics even when every call succeeds.

```rust
use dotty_lexer::{RawItem, RawLexer};

let source = "val ż = 42 // answer";
let mut lexer = RawLexer::new(source)?;
let mut reconstructed = String::new();
while let Some(item) = lexer.next()? {
    let range = match item {
        RawItem::Token(token) => token.span,
        RawItem::Trivia(trivia) => trivia.span,
    };
    reconstructed.push_str(&source[range.start() as usize..range.end() as usize]);
}
assert_eq!(reconstructed, source);
assert!(lexer.diagnostics().is_empty());

let mut broken = RawLexer::new("/* unfinished")?;
while broken.next()?.is_some() {}
assert!(!broken.diagnostics().is_empty());
# Ok::<(), Box<dyn std::error::Error>>(())
```

Use [`ContextualScanner`] for the parser-facing [`dotty_core::TokenSource`]
contract. Parser feedback controls context-sensitive layout; pre-tokenizing a
raw stream is not equivalent to driving that contract. Inspect both scanner
construction errors and its collected diagnostics. Source ranges count UTF-8
bytes, and cursors reject offsets inside encoded scalars.


## Cancel a scan without publishing a partial file

[`RawLexer::controlled`] separates `AnalysisError::Cancelled` from fatal raw
errors. Long comments, identifiers, operators, numbers and strings contain
cooperative checks; an interrupted item is never returned. Earlier items and
possibly diagnostics from the interrupted item can remain available. Discard
that driver and retry with a fresh control; it cannot resume a partial token.

```rust
use std::sync::Arc;
use dotty_core::{AnalysisCancelled, AnalysisError, CancellationToken};
use dotty_lexer::RawLexer;
let token = Arc::new(CancellationToken::new());
let mut raw = RawLexer::new("val answer = 40")?.controlled(token.clone());
assert!(raw.next()?.is_some());
token.cancel();
assert!(matches!(raw.next(), Err(AnalysisError::Cancelled(AnalysisCancelled))));
# Ok::<(), Box<dyn std::error::Error>>(())
```

[`ContextualScanner::new_controlled`] also checks during contextual stream
construction and returns no partial scanner/diagnostics on interruption.
Successful tokens and typed issues match ordinary construction. It does not
retain control in the returned scanner: use a controlled parser when consuming
it. Line-index, allocation and individual layout helpers must return before
the next surrounding check. No poll count or cancellation deadline is promised.
`RawLexerError::AnalysisCancelled` is an internal propagation carrier; these
controlled boundaries classify it as operational control, without a source
code/range. Ordinary raw lexers do not generate it.
