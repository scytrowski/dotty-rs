//! Wind down infallible grammar productions through a private EOF after interruption.
//! No result from this private stream may be published after its latch is set.
use dotty_core::{AnalysisControl, ScannerEvent, TextRange, Token, TokenKind, TokenSource};
use std::cell::Cell;

pub(crate) struct ControlledTokens<'a, S> {
    source: S,
    control: &'a dyn AnalysisControl,
    cancelled: &'a Cell<bool>,
    eof: Token,
    stopped_position: Cell<usize>,
    last_real_end: u32,
}
impl<'a, S: TokenSource> ControlledTokens<'a, S> {
    pub(crate) fn new(
        source: S,
        control: &'a dyn AnalysisControl,
        cancelled: &'a Cell<bool>,
    ) -> Self {
        let first = source.current();
        let last_real_end = if matches!(
            first.kind,
            TokenKind::Indent | TokenKind::Outdent | TokenKind::Newline | TokenKind::Newlines
        ) {
            first.span.start()
        } else {
            0
        };
        Self {
            source,
            last_real_end,
            control,
            cancelled,
            stopped_position: Cell::new(0),
            eof: Token::new(
                TokenKind::Eof,
                TextRange::new(0, 0).expect("zero-width source EOF"),
            ),
        }
    }
    fn poll(&mut self) -> bool {
        if !self.cancelled.get() && self.control.check().is_err() {
            self.stopped_position
                .set(self.source.position().wrapping_add(1));
            self.eof.span = TextRange::new(self.last_real_end, self.last_real_end)
                .expect("zero-width consumed-token boundary");
            self.cancelled.set(true);
        }
        self.cancelled.get()
    }
}
impl<S: TokenSource> TokenSource for ControlledTokens<'_, S> {
    fn current(&self) -> &Token {
        if self.cancelled.get() {
            &self.eof
        } else {
            self.source.current()
        }
    }
    fn position(&self) -> usize {
        // A stopped source remains stopped, but cancellation counts as progress
        // once even when the underlying source reuses its current token slot.
        if self.cancelled.get() {
            self.stopped_position.get()
        } else {
            self.source.position()
        }
    }
    fn advance(&mut self) {
        if self.cancelled.get() {
            return;
        }
        // Parser::advance has already consumed and recorded this token. Only
        // replace its successor, preserving spans cached before consumption.
        let token = self.source.current();
        if !matches!(
            token.kind,
            TokenKind::Indent
                | TokenKind::Outdent
                | TokenKind::Newline
                | TokenKind::Newlines
                | TokenKind::Eof
        ) {
            self.last_real_end = token.span.end();
        }
        if !self.poll() {
            self.source.advance();
            self.poll();
        }
    }
    fn lookahead(&mut self, n: usize) -> &Token {
        if self.cancelled.get() {
            &self.eof
        } else {
            self.source.lookahead(n)
        }
    }
    fn observe(&mut self, event: ScannerEvent) {
        if !self.cancelled.get() {
            self.source.observe(event);
        }
    }
    fn observe_at(&mut self, offset: usize, event: ScannerEvent) {
        if !self.cancelled.get() {
            self.source.observe_at(offset, event);
        }
    }
}

#[cfg(test)]
mod tests;
