use core::fmt;

use dotty_core::diagnostics::DiagnosticSeverity;
use dotty_core::source::{SourceText, SourceTextError, TextRange, TextRangeError};

use crate::xml::XmlState;
use crate::{Cursor, CursorError, HardKeyword, Punctuation, RawItem, RawToken, RawTokenKind};
use crate::{
    EscapeIssue, InterpolationIssue, LexerDiagnostic, LexerIssue, LiteralIssue,
    NonIntegerLiteralKind, NumericComponent, NumericIssue,
};
use crate::{Trivia, TriviaKind};
use dotty_core::token::characters::{
    is_identifier_part, is_identifier_start, is_operator_character, is_scala_letter,
};

#[derive(Debug, Clone)]
enum LexMode {
    Normal,
    InterpolatedString(StringState),
    InterpolationExpression { brace_depth: u32 },
    SimpleSplice,
}

#[derive(Debug, Clone, Copy)]
struct StringState {
    part_start: u32,
    multiline: bool,
    started: bool,
}

/// The first-stage raw lexer for Scala source text.
#[derive(Debug)]
pub struct RawLexer<'source> {
    source: SourceText<'source>,
    cursor: Cursor<'source>,
    diagnostics: Vec<LexerDiagnostic>,
    emitted_eof: bool,
    modes: Vec<LexMode>,
    pending: Option<RawItem>,
    xml: XmlState,
    analysis_control: Option<crate::controlled::LexerControl>,
}

/// Failure of a raw-lexer operation that is not recoverable as a source
/// diagnostic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RawLexerError {
    /// Internal operational carrier for controlled scanning. Controlled public
    /// entry points expose `AnalysisError::Cancelled` instead of this variant;
    /// an uncontrolled raw lexer never generates it.
    AnalysisCancelled,
    /// Cursor construction or movement rejected the source offset.
    Cursor(CursorError),
    /// Source text validation or slicing failed.
    Source(SourceTextError),
    /// The requested source byte range is invalid.
    Range(TextRangeError),
}

impl fmt::Display for RawLexerError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AnalysisCancelled => formatter.write_str("analysis cancelled"),
            Self::Cursor(error) => write!(formatter, "cursor error: {error}"),
            Self::Source(error) => write!(formatter, "source error: {error}"),
            Self::Range(error) => write!(formatter, "range error: {error}"),
        }
    }
}

impl std::error::Error for RawLexerError {}

impl From<CursorError> for RawLexerError {
    fn from(error: CursorError) -> Self {
        Self::Cursor(error)
    }
}

impl From<SourceTextError> for RawLexerError {
    fn from(error: SourceTextError) -> Self {
        Self::Source(error)
    }
}

impl From<TextRangeError> for RawLexerError {
    fn from(error: TextRangeError) -> Self {
        Self::Range(error)
    }
}

impl<'source> RawLexer<'source> {
    /// Creates a raw lexer over UTF-8 source text.
    pub fn new(source: &'source str) -> Result<Self, RawLexerError> {
        let source = SourceText::new(source)?;
        let cursor = Cursor::from_source(&source);

        Ok(Self {
            source,
            cursor,
            diagnostics: Vec::new(),
            emitted_eof: false,
            modes: vec![LexMode::Normal],
            pending: None,
            xml: XmlState::default(),
            analysis_control: None,
        })
    }

    pub(crate) fn with_analysis_control(
        mut self,
        control: std::sync::Arc<dyn dotty_core::AnalysisControl>,
    ) -> Self {
        self.analysis_control = Some(crate::controlled::LexerControl::new(control));
        self
    }

    #[inline]
    fn poll_cancellation(&self, force: bool) -> Result<(), RawLexerError> {
        self.analysis_control.as_ref().map_or(Ok(()), |control| {
            control.check(self.cursor.position(), force)
        })
    }

    /// Returns diagnostics collected while recovering from malformed input.
    pub fn diagnostics(&self) -> &[LexerDiagnostic] {
        &self.diagnostics
    }

    /// Emits the next raw token or trivia item.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Result<Option<RawItem>, RawLexerError> {
        if self.analysis_control.is_none() {
            return self.next_item();
        }
        self.poll_cancellation(true)?;
        let result = self.next_item();
        self.poll_cancellation(true).and(result)
    }

    fn next_item(&mut self) -> Result<Option<RawItem>, RawLexerError> {
        if let Some(item) = self.pending.take() {
            return Ok(Some(item));
        }
        match self.modes.last().cloned() {
            Some(LexMode::Normal) => self.next_normal(),
            Some(LexMode::InterpolatedString(_)) => self.next_string_part(),
            Some(LexMode::InterpolationExpression { .. }) => self.next_expression(),
            Some(LexMode::SimpleSplice) => self.next_simple_splice(),
            None => Ok(None),
        }
    }

    fn next_normal(&mut self) -> Result<Option<RawItem>, RawLexerError> {
        if self.emitted_eof {
            return Ok(None);
        }

        let start = self.cursor.position();
        let Some(character) = self.cursor.peek() else {
            if let Some(issue) = self.xml.eof_issue() {
                self.report_issue(start, LexerIssue::Xml(issue))?;
            }
            self.emitted_eof = true;
            return Ok(Some(RawItem::Token(RawToken {
                kind: RawTokenKind::Eof,
                span: self.span(start)?,
            })));
        };

        if character == ' ' {
            return Ok(Some(RawItem::Trivia(self.scan_whitespace(
                start,
                TriviaKind::Spaces,
                |character| character == ' ',
            )?)));
        }
        if character == '\t' {
            return Ok(Some(RawItem::Trivia(self.scan_whitespace(
                start,
                TriviaKind::Tabs,
                |character| character == '\t',
            )?)));
        }
        if is_lexical_line_break_char(character) {
            return Ok(Some(RawItem::Trivia(self.scan_newline(start)?)));
        }
        if character == '/' && self.cursor.peek_nth(1) == Some('/') {
            return Ok(Some(RawItem::Trivia(self.scan_line_comment(start)?)));
        }
        if character == '/' && self.cursor.peek_nth(1) == Some('*') {
            return Ok(Some(RawItem::Trivia(self.scan_block_comment(start)?)));
        }
        if character.is_ascii_digit()
            || (character == '.'
                && self
                    .cursor
                    .peek_nth(1)
                    .is_some_and(|next| next.is_ascii_digit()))
        {
            let token = self.scan_number(start)?;
            self.update_xml_token(token.kind, token.span)?;
            return Ok(Some(RawItem::Token(token)));
        }
        if character == '\'' {
            if matches!(self.cursor.peek_nth(1), Some('{' | '['))
                && self.cursor.peek_nth(2) != Some('\'')
            {
                return Ok(Some(RawItem::Token(self.scan_quote(start)?)));
            }
            if self.looks_like_quote_id() {
                return Ok(Some(RawItem::Token(self.scan_quote_id(start)?)));
            }
            if !self.looks_like_char_literal() {
                let _ = self.cursor.bump();
                return Ok(Some(RawItem::Token(RawToken {
                    kind: RawTokenKind::Quote,
                    span: self.span(start)?,
                })));
            }
            let token = self.scan_char_literal(start)?;
            self.update_xml_token(token.kind, token.span)?;
            return Ok(Some(RawItem::Token(token)));
        }
        if character == '"' {
            let token = self.scan_string_literal(start)?;
            self.update_xml_token(token.kind, token.span)?;
            return Ok(Some(RawItem::Token(token)));
        }
        if self.can_start_xml_literal(character) {
            let _ = self.cursor.bump();
            let span = self.span(start)?;
            self.update_xml_token(RawTokenKind::XmlStart, span)?;
            return Ok(Some(RawItem::Token(RawToken {
                kind: RawTokenKind::XmlStart,
                span,
            })));
        }
        if is_identifier_start(character) {
            return Ok(Some(RawItem::Token(self.scan_identifier(start)?)));
        }
        if character == '`' {
            return Ok(Some(RawItem::Token(
                self.scan_backquoted_identifier(start)?,
            )));
        }
        if character == ':' {
            return Ok(Some(RawItem::Token(self.scan_operator(start)?)));
        }
        if let Some(punctuation) = punctuation(character) {
            let _ = self.cursor.bump();
            let kind = RawTokenKind::Punctuation(punctuation);
            let span = self.span(start)?;
            self.update_xml_token(kind, span)?;
            return Ok(Some(RawItem::Token(RawToken { kind, span })));
        }
        if is_operator_character(character) {
            return Ok(Some(RawItem::Token(self.scan_operator(start)?)));
        }

        let _ = self.cursor.bump();
        let span = self.span(start)?;
        self.report_issue(start, LexerIssue::UnsupportedSourceCharacter { character })?;
        Ok(Some(RawItem::Token(RawToken {
            kind: RawTokenKind::Error,
            span,
        })))
    }

    fn can_start_xml_literal(&self, character: char) -> bool {
        if !self.xml.can_start_literal() || character != '<' {
            return false;
        }

        let offset = self.cursor.position() as usize;
        let previous = self.source.as_str()[..offset].chars().next_back();
        let valid_context = previous
            .is_none_or(|character| matches!(character, ' ' | '\t' | '\n' | '{' | '(' | '>'));

        valid_context
            && self.cursor.peek_nth(1).is_some_and(|next| {
                // Scala's XML Utility.isNameStart tests one UTF-16 Char and excludes '$'.
                matches!(next, '!' | '?')
                    || (next.len_utf16() == 1 && next != '$' && is_scala_letter(next))
            })
    }

    fn next_expression(&mut self) -> Result<Option<RawItem>, RawLexerError> {
        if self.cursor.is_eof() {
            let start = self.cursor.position();
            self.modes.clear();
            self.modes.push(LexMode::Normal);
            self.report_issue(
                start,
                LexerIssue::Interpolation(InterpolationIssue::UnterminatedExpression),
            )?;
            return Ok(Some(RawItem::Token(RawToken {
                kind: RawTokenKind::Error,
                span: self.span(start)?,
            })));
        }

        if self.cursor.peek() == Some('}')
            && matches!(
                self.modes.last(),
                Some(LexMode::InterpolationExpression { brace_depth: 1 })
            )
        {
            let start = self.cursor.position();
            let _ = self.cursor.bump();
            let _ = self.modes.pop();
            self.resume_string_after_expression();
            return Ok(Some(RawItem::Token(RawToken {
                kind: RawTokenKind::Punctuation(Punctuation::RightBrace),
                span: self.span(start)?,
            })));
        }

        let Some(item) = self.next_normal()? else {
            return Ok(None);
        };
        if let RawItem::Token(token) = &item {
            if token.kind == RawTokenKind::Error && self.cursor.is_eof() {
                self.modes.clear();
                self.modes.push(LexMode::Normal);
            }
            match token.kind {
                RawTokenKind::Punctuation(Punctuation::LeftBrace) => {
                    if let Some(LexMode::InterpolationExpression { brace_depth }) = self
                        .modes
                        .iter_mut()
                        .rev()
                        .find(|mode| matches!(mode, LexMode::InterpolationExpression { .. }))
                    {
                        *brace_depth = brace_depth.saturating_add(1);
                    }
                }
                RawTokenKind::Punctuation(Punctuation::RightBrace) => {
                    if let Some(LexMode::InterpolationExpression { brace_depth }) = self
                        .modes
                        .iter_mut()
                        .rev()
                        .find(|mode| matches!(mode, LexMode::InterpolationExpression { .. }))
                    {
                        *brace_depth = brace_depth.saturating_sub(1);
                    }
                }
                _ => {}
            }
        }

        Ok(Some(item))
    }

    fn next_string_part(&mut self) -> Result<Option<RawItem>, RawLexerError> {
        let Some(LexMode::InterpolatedString(state)) = self.modes.last().cloned() else {
            return Ok(None);
        };

        if !state.started {
            let _ = self.cursor.bump();
            if state.multiline {
                let _ = self.cursor.bump();
                let _ = self.cursor.bump();
            }
            if let Some(LexMode::InterpolatedString(current)) = self.modes.last_mut() {
                current.started = true;
            }
        }

        let mut final_kind = RawTokenKind::StringPart;
        loop {
            self.poll_cancellation(false)?;
            if self.cursor.is_eof() {
                let start = state.part_start;
                let _ = self.modes.pop();
                self.report_issue(
                    start,
                    LexerIssue::Interpolation(InterpolationIssue::UnclosedString {
                        multiline: state.multiline,
                    }),
                )?;
                return Ok(Some(RawItem::Token(RawToken {
                    kind: RawTokenKind::Error,
                    span: self.span(start)?,
                })));
            }

            if self.cursor.peek().is_some_and(|character| {
                is_substitute(character)
                    || (!state.multiline && is_literal_line_terminator(character))
            }) {
                let start = state.part_start;
                let _ = self.modes.pop();
                self.report_issue(
                    start,
                    LexerIssue::Interpolation(InterpolationIssue::UnclosedString {
                        multiline: state.multiline,
                    }),
                )?;
                return Ok(Some(RawItem::Token(RawToken {
                    kind: RawTokenKind::Error,
                    span: self.span(start)?,
                })));
            }

            if (state.multiline
                && self.cursor.peek() == Some('"')
                && self.cursor.peek_nth(1) == Some('"')
                && self.cursor.peek_nth(2) == Some('"'))
                || (!state.multiline && self.cursor.peek() == Some('"'))
            {
                if state.multiline {
                    self.consume_multiline_terminator()?;
                } else {
                    let _ = self.cursor.bump();
                }
                let _ = self.modes.pop();
                return Ok(Some(RawItem::Token(RawToken {
                    kind: final_kind,
                    span: self.span(state.part_start)?,
                })));
            }

            if self.cursor.peek() == Some('$') {
                match self.cursor.peek_nth(1) {
                    Some('$' | '"') => {
                        let _ = self.cursor.bump();
                        let _ = self.cursor.bump();
                    }
                    Some('{') => {
                        let _ = self.cursor.bump();
                        let brace_start = self.cursor.position();
                        let _ = self.cursor.bump();
                        self.modes
                            .push(LexMode::InterpolationExpression { brace_depth: 1 });
                        self.pending = Some(RawItem::Token(RawToken {
                            kind: RawTokenKind::Punctuation(Punctuation::LeftBrace),
                            span: self.span(brace_start)?,
                        }));
                        return Ok(Some(RawItem::Token(RawToken {
                            kind: RawTokenKind::StringPart,
                            span: TextRange::new(state.part_start, brace_start)?,
                        })));
                    }
                    Some(character) if is_identifier_start(character) => {
                        let _ = self.cursor.bump();
                        self.modes.push(LexMode::SimpleSplice);
                        return Ok(Some(RawItem::Token(RawToken {
                            kind: RawTokenKind::StringPart,
                            span: self.span(state.part_start)?,
                        })));
                    }
                    _ => {
                        let _ = self.cursor.bump();
                        if self.cursor.is_eof()
                            || (!state.multiline
                                && self.cursor.peek().is_some_and(is_literal_line_terminator))
                        {
                            continue;
                        }
                        self.report_issue(
                            state.part_start,
                            LexerIssue::Interpolation(InterpolationIssue::InvalidSplice {
                                following_character: self.cursor.peek(),
                            }),
                        )?;
                        final_kind = RawTokenKind::StringLiteral;
                    }
                }
                continue;
            }

            self.consume_interpolated_character(state.multiline);
        }
    }

    fn consume_interpolated_character(&mut self, multiline: bool) {
        // Backslashes protect delimiters in single-line interpolation. The
        // interpolator receives the original spelling and interprets escapes.
        let ch = self.cursor.bump();
        if !multiline && ch == Some('\\') && matches!(self.cursor.peek(), Some('"' | '\\')) {
            let _ = self.cursor.bump();
        }
    }

    fn next_simple_splice(&mut self) -> Result<Option<RawItem>, RawLexerError> {
        let start = self.cursor.position();
        if !self.cursor.peek().is_some_and(is_identifier_start) {
            let _ = self.modes.pop();
            self.report_issue(
                start,
                LexerIssue::Interpolation(InterpolationIssue::IdentifierExpectedAfterDollar),
            )?;
            return Ok(Some(RawItem::Token(RawToken {
                kind: RawTokenKind::Error,
                span: self.span(start)?,
            })));
        }

        let _ = self.cursor.bump();
        while self
            .cursor
            .peek()
            .is_some_and(|ch| ch != '$' && is_identifier_part(ch))
        {
            self.poll_cancellation(false)?;
            let _ = self.cursor.bump();
        }
        let span = self.span(start)?;
        let kind = classify_keyword(self.source.slice(span)?)
            .filter(|keyword| *keyword != HardKeyword::End)
            .map_or(RawTokenKind::Identifier, RawTokenKind::Keyword);
        let token = RawToken { kind, span };
        let _ = self.modes.pop();
        self.resume_string_after_expression();
        Ok(Some(RawItem::Token(token)))
    }

    fn resume_string_after_expression(&mut self) {
        if let Some(LexMode::InterpolatedString(state)) = self.modes.last_mut() {
            state.part_start = self.cursor.position();
        }
    }

    fn scan_whitespace(
        &mut self,
        start: u32,
        kind: TriviaKind,
        accepts: impl Fn(char) -> bool,
    ) -> Result<Trivia, RawLexerError> {
        while self.cursor.peek().is_some_and(&accepts) {
            self.poll_cancellation(false)?;
            let _ = self.cursor.bump();
        }

        Ok(Trivia {
            kind,
            span: self.span(start)?,
        })
    }

    fn scan_newline(&mut self, start: u32) -> Result<Trivia, RawLexerError> {
        match self.cursor.bump() {
            Some('\r') => {
                let _ = self.cursor.eat_if('\n');
            }
            Some('\n' | '\u{000c}') => {}
            Some(_) | None => {
                return Err(RawLexerError::Cursor(CursorError::InvalidOffset {
                    offset: start,
                    byte_len: self.cursor.len_bytes(),
                }));
            }
        }

        Ok(Trivia {
            kind: TriviaKind::Newline,
            span: self.span(start)?,
        })
    }

    fn scan_line_comment(&mut self, start: u32) -> Result<Trivia, RawLexerError> {
        let _ = self.cursor.bump();
        let _ = self.cursor.bump();
        while self.cursor.peek().is_some_and(|character| {
            character != '\n' && character != '\r' && !is_substitute(character)
        }) {
            self.poll_cancellation(false)?;
            let _ = self.cursor.bump();
        }

        Ok(Trivia {
            kind: TriviaKind::LineComment,
            span: self.span(start)?,
        })
    }

    fn scan_block_comment(&mut self, start: u32) -> Result<Trivia, RawLexerError> {
        if self.analysis_control.is_some() {
            self.scan_block_comment_inner::<true>(start)
        } else {
            self.scan_block_comment_inner::<false>(start)
        }
    }

    fn scan_block_comment_inner<const CONTROLLED: bool>(
        &mut self,
        start: u32,
    ) -> Result<Trivia, RawLexerError> {
        let _ = self.cursor.bump();
        let _ = self.cursor.bump();
        let mut depth = 1u32;

        while depth > 0 {
            if CONTROLLED {
                self.poll_cancellation(false)?;
            }
            match self.cursor.peek() {
                None => {
                    let span = self.span(start)?;
                    self.diagnostics.push(LexerDiagnostic::with_issue(
                        DiagnosticSeverity::Error,
                        span,
                        LexerIssue::UnterminatedBlockComment,
                    ));
                    break;
                }
                Some('/') if self.cursor.peek_nth(1) == Some('*') => {
                    let _ = self.cursor.bump();
                    let _ = self.cursor.bump();
                    depth = depth.saturating_add(1);
                }
                Some('*') if self.cursor.peek_nth(1) == Some('/') => {
                    let _ = self.cursor.bump();
                    let _ = self.cursor.bump();
                    depth -= 1;
                }
                Some(_) => {
                    let _ = self.cursor.bump();
                }
            }
        }

        Ok(Trivia {
            kind: TriviaKind::BlockComment,
            span: self.span(start)?,
        })
    }

    fn scan_identifier(&mut self, start: u32) -> Result<RawToken, RawLexerError> {
        let _ = self.cursor.bump();
        self.consume_identifier_rest()?;
        let span = self.span(start)?;
        let text = self.source.slice(span)?;
        let kind = classify_keyword(text)
            .map(RawTokenKind::Keyword)
            .unwrap_or(RawTokenKind::Identifier);
        let kind = if kind == RawTokenKind::Identifier && self.cursor.peek() == Some('"') {
            let multiline =
                self.cursor.peek_nth(1) == Some('"') && self.cursor.peek_nth(2) == Some('"');
            self.modes.push(LexMode::InterpolatedString(StringState {
                part_start: self.cursor.position(),
                multiline,
                started: false,
            }));
            RawTokenKind::InterpolationId
        } else {
            kind
        };
        self.update_xml_token(kind, span)?;
        Ok(RawToken { kind, span })
    }

    fn consume_identifier_rest(&mut self) -> Result<(), RawLexerError> {
        while let Some(character) = self.cursor.peek() {
            self.poll_cancellation(false)?;
            if character == '_'
                && self
                    .cursor
                    .peek_nth(1)
                    .is_some_and(|next| !is_identifier_part(next) && is_operator_character(next))
            {
                let _ = self.cursor.bump();
                self.consume_operator_chars()?;
                break;
            }
            if is_identifier_part(character) {
                let _ = self.cursor.bump();
            } else {
                break;
            }
        }
        Ok(())
    }

    fn scan_backquoted_identifier(&mut self, start: u32) -> Result<RawToken, RawLexerError> {
        let _ = self.cursor.bump();
        let content_start = self.cursor.position();
        while let Some(character) = self.cursor.peek() {
            self.poll_cancellation(false)?;
            if character == '`' || is_literal_line_terminator(character) {
                break;
            }
            if character == '\\' {
                self.scan_escape(self.cursor.position())?;
            } else {
                let _ = self.cursor.bump();
            }
        }

        let closed = self.cursor.eat_if('`');
        let span = self.span(start)?;
        let content = self.source.slice(TextRange::new(
            content_start,
            if closed {
                self.cursor.position() - 1
            } else {
                self.cursor.position()
            },
        )?)?;

        if !closed {
            self.diagnostics.push(LexerDiagnostic::with_issue(
                DiagnosticSeverity::Error,
                span,
                LexerIssue::UnterminatedBackquotedIdentifier,
            ));
            return Ok(RawToken {
                kind: RawTokenKind::Error,
                span,
            });
        }
        let issue = match dotty_core::source::decode_identifier_body(content).as_deref() {
            Some("" | "_") => Some(LexerIssue::EmptyOrUnderscoreBackquotedIdentifier),
            None => Some(LexerIssue::NonScalarBackquotedIdentifier),
            Some(_) => None,
        };
        let kind = if let Some(issue) = issue {
            self.report_issue(start, issue)?;
            RawTokenKind::Error
        } else {
            RawTokenKind::BackquotedIdentifier
        };
        Ok(RawToken { kind, span })
    }

    fn scan_operator(&mut self, start: u32) -> Result<RawToken, RawLexerError> {
        if matches!(self.cursor.peek(), Some('⇒' | '←')) {
            let _ = self.cursor.bump();
        } else {
            self.consume_operator_chars()?;
        }
        let span = self.span(start)?;
        let kind = if self.source.slice(span)? == ":" && !self.xml.is_xml_name_separator() {
            RawTokenKind::Punctuation(Punctuation::Colon)
        } else {
            RawTokenKind::Operator
        };
        self.update_xml_token(kind, span)?;
        Ok(RawToken { kind, span })
    }

    fn consume_operator_chars(&mut self) -> Result<(), RawLexerError> {
        while let Some(character) = self.cursor.peek() {
            self.poll_cancellation(false)?;
            if character == '/' && matches!(self.cursor.peek_nth(1), Some('/') | Some('*')) {
                break;
            }
            if !is_operator_character(character) {
                break;
            }
            let _ = self.cursor.bump();
        }
        Ok(())
    }

    fn update_xml_token(
        &mut self,
        kind: RawTokenKind,
        span: TextRange,
    ) -> Result<(), RawLexerError> {
        let spelling = self.source.slice(span)?;
        self.xml.update_token(kind, spelling);
        if let Some(issue) = self.xml.take_error() {
            self.report_issue(span.start(), LexerIssue::Xml(issue))?;
        }
        Ok(())
    }

    fn looks_like_quote_id(&self) -> bool {
        self.cursor.peek_nth(1).is_some_and(|first| {
            is_identifier_start(first) || (first != '\\' && is_operator_character(first))
        }) && self.cursor.peek_nth(2) != Some('\'')
    }

    fn looks_like_char_literal(&self) -> bool {
        match self.cursor.peek_nth(1) {
            Some('\\' | '\'') => true,
            Some(character) if is_identifier_start(character) => true,
            Some('\n' | '\r') => true,
            Some(character) if character.is_whitespace() => self.cursor.peek_nth(2) == Some('\''),
            Some(character) if is_operator_character(character) => {
                self.cursor.peek_nth(2) == Some('\'')
            }
            Some(_) => self.cursor.peek_nth(2) == Some('\''),
            None => true,
        }
    }

    fn scan_quote(&mut self, start: u32) -> Result<RawToken, RawLexerError> {
        let _ = self.cursor.bump();
        Ok(RawToken {
            kind: RawTokenKind::Quote,
            span: self.span(start)?,
        })
    }

    fn scan_quote_id(&mut self, start: u32) -> Result<RawToken, RawLexerError> {
        let _ = self.cursor.bump(); // apostrophe
        let first = self.cursor.bump().expect("quote-id start was checked");
        if is_identifier_start(first) {
            self.consume_identifier_rest()?;
        } else {
            self.consume_operator_chars()?;
        }
        Ok(RawToken {
            kind: RawTokenKind::QuoteId,
            span: self.span(start)?,
        })
    }

    fn scan_number(&mut self, start: u32) -> Result<RawToken, RawLexerError> {
        let mut kind = RawTokenKind::IntegerLiteral;
        let mut base = 10;
        let mut invalid_suffix = false;

        if self.cursor.peek() == Some('.') {
            let _ = self.cursor.bump();
            kind = RawTokenKind::DecimalLiteral;
            self.consume_digits(start, 10)?;
        } else {
            if self.cursor.peek() == Some('0')
                && matches!(self.cursor.peek_nth(1), Some('x' | 'X' | 'b' | 'B'))
            {
                let _ = self.cursor.bump();
                match self.cursor.peek() {
                    Some('x' | 'X') => {
                        base = 16;
                        let _ = self.cursor.bump();
                    }
                    Some('b' | 'B') => {
                        base = 2;
                        let _ = self.cursor.bump();
                    }
                    _ => {}
                }
            }

            self.scan_based_digits(start, base)?;

            if base == 10
                && self.cursor.peek() == Some('.')
                && self
                    .cursor
                    .peek_nth(1)
                    .is_some_and(|character| character.is_ascii_digit())
            {
                let _ = self.cursor.bump();
                kind = RawTokenKind::DecimalLiteral;
                self.consume_digits(start, 10)?;
            }
        }

        if base == 10 && matches!(self.cursor.peek(), Some('e' | 'E')) {
            let _ = self.cursor.bump();
            kind = RawTokenKind::ExponentLiteral;
            if matches!(self.cursor.peek(), Some('+' | '-')) {
                let _ = self.cursor.bump();
            }
            if !self
                .cursor
                .peek()
                .is_some_and(|character| character.is_ascii_digit())
            {
                self.report_issue(
                    start,
                    LexerIssue::Numeric(NumericIssue::MissingDigits {
                        component: NumericComponent::Exponent,
                    }),
                )?;
            } else {
                self.consume_digits(start, 10)?;
            }
        }

        match self.cursor.peek() {
            Some('l' | 'L') if matches!(kind, RawTokenKind::IntegerLiteral) => {
                let _ = self.cursor.bump();
                kind = RawTokenKind::LongLiteral;
            }
            Some('f' | 'F') if base == 10 => {
                let _ = self.cursor.bump();
                kind = RawTokenKind::FloatLiteral;
            }
            Some('d' | 'D') if base == 10 => {
                let _ = self.cursor.bump();
                kind = RawTokenKind::DoubleLiteral;
            }
            Some('l' | 'L') => {
                let literal_kind = match kind {
                    RawTokenKind::DecimalLiteral => NonIntegerLiteralKind::Decimal,
                    RawTokenKind::ExponentLiteral => NonIntegerLiteralKind::Exponent,
                    _ => NonIntegerLiteralKind::Other,
                };
                self.report_issue(
                    start,
                    LexerIssue::Numeric(NumericIssue::LongSuffixOnNonInteger { literal_kind }),
                )?;
                kind = RawTokenKind::Error;
                invalid_suffix = true;
            }
            _ => {}
        }

        let invalid_non_decimal_digit = base != 10
            && self
                .cursor
                .peek()
                .is_some_and(|character| character.is_ascii_alphanumeric());
        if self.cursor.peek().is_some_and(is_identifier_part)
            && !invalid_non_decimal_digit
            && !invalid_suffix
        {
            self.report_issue(start, LexerIssue::Numeric(NumericIssue::InvalidNumber))?;
        }

        Ok(RawToken {
            kind,
            span: self.span(start)?,
        })
    }

    fn scan_based_digits(&mut self, start: u32, base: u32) -> Result<(), RawLexerError> {
        let saw_digit = self.consume_digits(start, base)?;
        let invalid_non_decimal_digit = base != 10
            && self.cursor.peek().is_some_and(|character| {
                character.is_ascii_alphanumeric() && !(saw_digit && matches!(character, 'l' | 'L'))
            });
        if invalid_non_decimal_digit {
            if let Some(digit) = self.cursor.peek() {
                self.report_issue(
                    start,
                    LexerIssue::Numeric(NumericIssue::InvalidDigitForBase { digit, base }),
                )?;
            }
        } else if !saw_digit {
            self.report_issue(
                start,
                LexerIssue::Numeric(NumericIssue::MissingDigits {
                    component: NumericComponent::BasePrefix { base },
                }),
            )?;
        }

        Ok(())
    }

    fn consume_digits(&mut self, start: u32, base: u32) -> Result<bool, RawLexerError> {
        let mut saw_digit = false;
        let mut trailing_separator = false;

        while let Some(character) = self.cursor.peek() {
            self.poll_cancellation(false)?;
            if digit_value(character).is_some_and(|digit| digit < base) {
                saw_digit = true;
                trailing_separator = false;
                let _ = self.cursor.bump();
            } else if character == '_' {
                trailing_separator = true;
                let _ = self.cursor.bump();
            } else {
                break;
            }
        }

        if trailing_separator {
            self.report_issue(start, LexerIssue::Numeric(NumericIssue::TrailingSeparator))?;
        }
        Ok(saw_digit)
    }

    fn scan_char_literal(&mut self, start: u32) -> Result<RawToken, RawLexerError> {
        let _ = self.cursor.bump();
        let mut valid = true;

        match self.cursor.peek() {
            None | Some('\n' | '\r' | '\u{001a}') => {
                self.report_issue(
                    start,
                    LexerIssue::Literal(LiteralIssue::UnterminatedCharacter),
                )?;
                return Ok(RawToken {
                    kind: RawTokenKind::Error,
                    span: self.span(start)?,
                });
            }
            Some('\'') => {
                let _ = self.cursor.bump();
                self.report_issue(start, LexerIssue::Literal(LiteralIssue::EmptyCharacter))?;
                return Ok(RawToken {
                    kind: RawTokenKind::Error,
                    span: self.span(start)?,
                });
            }
            Some('\\') => {
                valid &= self.scan_escape(start)?;
            }
            Some(character) => {
                let _ = self.cursor.bump();
                if character.len_utf16() != 1 {
                    self.report_issue(
                        start,
                        LexerIssue::Literal(LiteralIssue::CharacterOutsideUtf16CodeUnit {
                            character,
                        }),
                    )?;
                    valid = false;
                }
            }
        }

        if self.cursor.peek() == Some('\'') {
            let _ = self.cursor.bump();
        } else if !self.cursor.is_eof()
            && !self.cursor.peek().is_some_and(is_literal_line_terminator)
        {
            valid = false;
            self.report_issue(start, LexerIssue::Literal(LiteralIssue::MultipleCharacters))?;
            while let Some(character) = self.cursor.peek() {
                self.poll_cancellation(false)?;
                let _ = self.cursor.bump();
                if character == '\'' || is_literal_line_terminator(character) {
                    break;
                }
            }
        } else if !self.cursor.is_eof() {
            valid = false;
            self.report_issue(
                start,
                LexerIssue::Literal(LiteralIssue::UnterminatedCharacter),
            )?;
        }

        Ok(RawToken {
            kind: if valid {
                RawTokenKind::CharLiteral
            } else {
                RawTokenKind::Error
            },
            span: self.span(start)?,
        })
    }

    fn scan_string_literal(&mut self, start: u32) -> Result<RawToken, RawLexerError> {
        let multiline =
            self.cursor.peek_nth(1) == Some('"') && self.cursor.peek_nth(2) == Some('"');
        if multiline {
            let _ = self.cursor.bump();
            let _ = self.cursor.bump();
            let _ = self.cursor.bump();
            return self.scan_multiline_string(start);
        }

        let _ = self.cursor.bump();
        loop {
            self.poll_cancellation(false)?;
            match self.cursor.peek() {
                Some('"') => {
                    let _ = self.cursor.bump();
                    return Ok(RawToken {
                        kind: RawTokenKind::StringLiteral,
                        span: self.span(start)?,
                    });
                }
                Some('\n' | '\r' | '\u{001a}') => {
                    self.report_issue(
                        start,
                        LexerIssue::Literal(LiteralIssue::UnclosedString { multiline: false }),
                    )?;
                    return Ok(RawToken {
                        kind: RawTokenKind::Error,
                        span: self.span(start)?,
                    });
                }
                Some('\\') => {
                    let _ = self.scan_escape(start)?;
                }
                Some(_) => {
                    let _ = self.cursor.bump();
                }
                None => {
                    self.report_issue(
                        start,
                        LexerIssue::Literal(LiteralIssue::UnclosedString { multiline: false }),
                    )?;
                    return Ok(RawToken {
                        kind: RawTokenKind::Error,
                        span: self.span(start)?,
                    });
                }
            }
        }
    }

    fn scan_multiline_string(&mut self, start: u32) -> Result<RawToken, RawLexerError> {
        loop {
            self.poll_cancellation(false)?;
            if self.cursor.peek() == Some('"')
                && self.cursor.peek_nth(1) == Some('"')
                && self.cursor.peek_nth(2) == Some('"')
            {
                self.consume_multiline_terminator()?;
                return Ok(RawToken {
                    kind: RawTokenKind::StringLiteral,
                    span: self.span(start)?,
                });
            }
            if self.cursor.peek().is_some_and(is_substitute) {
                self.report_issue(
                    start,
                    LexerIssue::Literal(LiteralIssue::UnclosedString { multiline: true }),
                )?;
                return Ok(RawToken {
                    kind: RawTokenKind::Error,
                    span: self.span(start)?,
                });
            }
            if self.cursor.bump().is_none() {
                self.report_issue(
                    start,
                    LexerIssue::Literal(LiteralIssue::UnclosedString { multiline: true }),
                )?;
                return Ok(RawToken {
                    kind: RawTokenKind::Error,
                    span: self.span(start)?,
                });
            }
        }
    }

    fn consume_multiline_terminator(&mut self) -> Result<(), RawLexerError> {
        while self.cursor.peek() == Some('"') {
            self.poll_cancellation(false)?;
            let _ = self.cursor.bump();
        }
        Ok(())
    }

    fn scan_escape(&mut self, start: u32) -> Result<bool, RawLexerError> {
        let _ = self.cursor.bump();
        let valid = match self.cursor.peek() {
            Some('b' | 't' | 'n' | 'f' | 'r' | '"' | '\'' | '\\') => {
                let _ = self.cursor.bump();
                true
            }
            Some('u' | 'U') => self.scan_unicode_escape(start)?,
            Some('0'..='7') => self.scan_octal_escape(start)?,
            Some(character) => {
                let _ = self.cursor.bump();
                self.report_issue(
                    start,
                    LexerIssue::Escape(EscapeIssue::InvalidEscapeCharacter { character }),
                )?;
                false
            }
            None => {
                self.report_issue(start, LexerIssue::Escape(EscapeIssue::UnterminatedEscape))?;
                false
            }
        };

        Ok(valid)
    }

    fn scan_unicode_escape(&mut self, start: u32) -> Result<bool, RawLexerError> {
        while matches!(self.cursor.peek(), Some('u' | 'U')) {
            self.poll_cancellation(false)?;
            let _ = self.cursor.bump();
        }

        for _ in 0..4 {
            self.poll_cancellation(false)?;
            match self.cursor.peek() {
                Some(character) if character.is_ascii_hexdigit() => {
                    let _ = self.cursor.bump();
                }
                Some(character) => {
                    self.report_issue(
                        start,
                        LexerIssue::Escape(EscapeIssue::InvalidUnicodeEscapeCharacter {
                            character,
                        }),
                    )?;
                    return Ok(false);
                }
                None => {
                    self.report_issue(
                        start,
                        LexerIssue::Escape(EscapeIssue::IncompleteUnicodeEscape),
                    )?;
                    return Ok(false);
                }
            }
        }

        Ok(true)
    }

    fn scan_octal_escape(&mut self, start: u32) -> Result<bool, RawLexerError> {
        let mut digits = String::new();
        let max_digits = if matches!(self.cursor.peek(), Some('0'..='3')) {
            3
        } else {
            2
        };
        while digits.len() < max_digits {
            self.poll_cancellation(false)?;
            let Some(character @ '0'..='7') = self.cursor.peek() else {
                break;
            };
            digits.push(character);
            let _ = self.cursor.bump();
        }
        self.report_issue(
            start,
            LexerIssue::Escape(EscapeIssue::UnsupportedOctalEscape { digits }),
        )?;
        Ok(true)
    }

    fn report_issue(&mut self, start: u32, issue: LexerIssue) -> Result<(), RawLexerError> {
        self.diagnostics.push(LexerDiagnostic::with_issue(
            DiagnosticSeverity::Error,
            self.span(start)?,
            issue,
        ));
        Ok(())
    }

    fn span(&self, start: u32) -> Result<TextRange, RawLexerError> {
        TextRange::new(start, self.cursor.position()).map_err(Into::into)
    }
}

const fn is_substitute(character: char) -> bool {
    character == '\u{001a}'
}

const fn is_lexical_line_break_char(character: char) -> bool {
    matches!(character, '\n' | '\u{000c}' | '\r')
}

const fn is_literal_line_terminator(character: char) -> bool {
    matches!(character, '\n' | '\r') || is_substitute(character)
}

fn digit_value(character: char) -> Option<u32> {
    match character {
        '0'..='9' => Some(character as u32 - '0' as u32),
        'a'..='f' => Some(character as u32 - 'a' as u32 + 10),
        'A'..='F' => Some(character as u32 - 'A' as u32 + 10),
        _ => None,
    }
}

fn punctuation(character: char) -> Option<Punctuation> {
    Some(match character {
        ',' => Punctuation::Comma,
        ';' => Punctuation::Semicolon,
        '.' => Punctuation::Dot,
        ':' => Punctuation::Colon,
        '(' => Punctuation::LeftParen,
        ')' => Punctuation::RightParen,
        '[' => Punctuation::LeftBracket,
        ']' => Punctuation::RightBracket,
        '{' => Punctuation::LeftBrace,
        '}' => Punctuation::RightBrace,
        _ => return None,
    })
}

fn classify_keyword(text: &str) -> Option<HardKeyword> {
    Some(match text {
        "if" => HardKeyword::If,
        "for" => HardKeyword::For,
        "else" => HardKeyword::Else,
        "this" => HardKeyword::This,
        "null" => HardKeyword::Null,
        "new" => HardKeyword::New,
        "super" => HardKeyword::Super,
        "abstract" => HardKeyword::Abstract,
        "final" => HardKeyword::Final,
        "private" => HardKeyword::Private,
        "protected" => HardKeyword::Protected,
        "override" => HardKeyword::Override,
        "extends" => HardKeyword::Extends,
        "true" => HardKeyword::True,
        "false" => HardKeyword::False,
        "class" => HardKeyword::Class,
        "import" => HardKeyword::Import,
        "package" => HardKeyword::Package,
        "do" => HardKeyword::Do,
        "sealed" => HardKeyword::Sealed,
        "throw" => HardKeyword::Throw,
        "try" => HardKeyword::Try,
        "catch" => HardKeyword::Catch,
        "finally" => HardKeyword::Finally,
        "while" => HardKeyword::While,
        "return" => HardKeyword::Return,
        "with" => HardKeyword::With,
        "case" => HardKeyword::Case,
        "val" => HardKeyword::Val,
        "implicit" => HardKeyword::Implicit,
        "var" => HardKeyword::Var,
        "def" => HardKeyword::Def,
        "type" => HardKeyword::Type,
        "object" => HardKeyword::Object,
        "yield" => HardKeyword::Yield,
        "trait" => HardKeyword::Trait,
        "match" => HardKeyword::Match,
        "lazy" => HardKeyword::Lazy,
        "then" => HardKeyword::Then,
        "forSome" => HardKeyword::ForSome,
        "enum" => HardKeyword::Enum,
        "given" => HardKeyword::Given,
        "export" => HardKeyword::Export,
        "macro" => HardKeyword::Macro,
        "end" => HardKeyword::End,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use crate::XmlIssue;
    use dotty_core::token::TokenKind;

    use super::*;

    fn xml_issue(diagnostic: &LexerDiagnostic) -> &XmlIssue {
        match diagnostic.issue() {
            LexerIssue::Xml(issue) => issue,
            other => panic!("expected XML diagnostic, got {other:?}"),
        }
    }

    fn visit_short_ascii_inputs(
        alphabet: &[char],
        current: &mut String,
        remaining: usize,
        visit: &mut impl FnMut(&str),
    ) {
        visit(current);
        if remaining == 0 {
            return;
        }
        for character in alphabet {
            current.push(*character);
            visit_short_ascii_inputs(alphabet, current, remaining - 1, visit);
            current.pop();
        }
    }

    fn visit_short_unicode_inputs(
        alphabet: &[char],
        current: &mut String,
        remaining: usize,
        visit: &mut impl FnMut(&str),
    ) {
        visit(current);
        if remaining == 0 {
            return;
        }
        for character in alphabet {
            current.push(*character);
            visit_short_unicode_inputs(alphabet, current, remaining - 1, visit);
            current.pop();
        }
    }

    fn next_generated_value(seed: &mut u64) -> u64 {
        *seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        *seed
    }

    fn generated_source(seed: &mut u64) -> String {
        const ALPHABET: &[char] = &[
            ' ', '\t', '\n', '\r', '\u{000c}', 'a', 'Z', '0', '_', '$', '\'', '"', '`', '\\', '/',
            '*', ':', '=', '<', '>', '+', '-', '!', '?', '|', '&', '^', '~', '@', '%', ';', ',',
            '.', '{', '}', '[', ']', '(', ')', '#', 'é', '𐐀', '\u{0301}', '⇒', '©', '🂡',
        ];
        let length = (next_generated_value(seed) % 128) as usize;
        (0..length)
            .map(|_| {
                let index = (next_generated_value(seed) as usize) % ALPHABET.len();
                ALPHABET[index]
            })
            .collect()
    }

    fn for_seeded_mixed_source(mut assertion: impl FnMut(usize, &str)) {
        let mut seed = 0xD077_7E57_u64;

        for case in 0..8_192 {
            let source = generated_source(&mut seed);
            assertion(case, &source);
        }
    }

    fn scan(source: &str) -> (Vec<RawItem>, Vec<LexerDiagnostic>) {
        let mut lexer = RawLexer::new(source).expect("valid source");
        let mut items = Vec::new();
        while let Some(item) = lexer.next().expect("lexing succeeds") {
            items.push(item);
        }
        (items, lexer.diagnostics().to_vec())
    }

    fn assert_raw_recovery_is_bounded(source: &str) {
        let (items, diagnostics) = scan(source);
        let mut offset = 0;

        for item in &items {
            let span = match item {
                RawItem::Token(token) => token.span,
                RawItem::Trivia(trivia) => trivia.span,
            };
            assert_eq!(span.start(), offset, "raw recovery span gap for {source:?}");
            assert!(
                span.end() <= source.len() as u32,
                "raw recovery span exceeds source for {source:?}"
            );
            offset = span.end();
        }

        assert_eq!(
            items.last().and_then(|item| match item {
                RawItem::Token(token) => Some(token.kind),
                RawItem::Trivia(_) => None,
            }),
            Some(RawTokenKind::Eof),
            "raw recovery did not reach EOF for {source:?}"
        );
        assert_eq!(
            offset,
            source.len() as u32,
            "raw recovery spans did not cover {source:?}"
        );
        assert!(
            diagnostics
                .iter()
                .all(|diagnostic| diagnostic.span().end() <= source.len() as u32),
            "raw recovery diagnostic exceeded source for {source:?}"
        );
        assert!(
            !diagnostics.is_empty(),
            "truncated source produced no recovery diagnostic for {source:?}"
        );
    }

    fn assert_scanner_recovery_is_bounded(source: &str) {
        let scanner = crate::ContextualScanner::new(source)
            .unwrap_or_else(|error| panic!("scanner rejected {source:?}: {error}"));

        assert_eq!(
            scanner.tokens().last().map(|token| token.kind),
            Some(TokenKind::Eof),
            "scanner recovery did not reach EOF for {source:?}"
        );
        for token in scanner.tokens() {
            assert!(
                token.span.start() <= token.span.end() && token.span.end() <= source.len() as u32,
                "scanner recovery span exceeded source for {source:?}"
            );
        }
        assert!(
            !scanner.diagnostics().is_empty(),
            "truncated source produced no scanner recovery diagnostic for {source:?}"
        );
    }

    fn token(kind: RawTokenKind, start: u32, end: u32) -> RawItem {
        RawItem::Token(RawToken {
            kind,
            span: TextRange::new(start, end).expect("valid range"),
        })
    }

    macro_rules! hard_keyword_tests {
        ($(($name:ident, $spelling:literal, $keyword:expr)),+ $(,)?) => {
            $(
                #[test]
                fn $name() {
                    let (items, diagnostics) = scan($spelling);

                    assert_eq!(
                        items,
                        vec![
                            token(
                                RawTokenKind::Keyword($keyword),
                                0,
                                $spelling.len() as u32,
                            ),
                            token(
                                RawTokenKind::Eof,
                                $spelling.len() as u32,
                                $spelling.len() as u32,
                            ),
                        ]
                    );
                    assert!(diagnostics.is_empty());
                }
            )+
        };
    }

    hard_keyword_tests!(
        (classifies_if_as_a_hard_keyword, "if", HardKeyword::If),
        (classifies_for_as_a_hard_keyword, "for", HardKeyword::For),
        (classifies_else_as_a_hard_keyword, "else", HardKeyword::Else),
        (classifies_this_as_a_hard_keyword, "this", HardKeyword::This),
        (classifies_null_as_a_hard_keyword, "null", HardKeyword::Null),
        (classifies_new_as_a_hard_keyword, "new", HardKeyword::New),
        (
            classifies_super_as_a_hard_keyword,
            "super",
            HardKeyword::Super
        ),
        (
            classifies_abstract_as_a_hard_keyword,
            "abstract",
            HardKeyword::Abstract
        ),
        (
            classifies_final_as_a_hard_keyword,
            "final",
            HardKeyword::Final
        ),
        (
            classifies_private_as_a_hard_keyword,
            "private",
            HardKeyword::Private
        ),
        (
            classifies_protected_as_a_hard_keyword,
            "protected",
            HardKeyword::Protected
        ),
        (
            classifies_override_as_a_hard_keyword,
            "override",
            HardKeyword::Override
        ),
        (
            classifies_extends_as_a_hard_keyword,
            "extends",
            HardKeyword::Extends
        ),
        (classifies_true_as_a_hard_keyword, "true", HardKeyword::True),
        (
            classifies_false_as_a_hard_keyword,
            "false",
            HardKeyword::False
        ),
        (
            classifies_class_as_a_hard_keyword,
            "class",
            HardKeyword::Class
        ),
        (
            classifies_import_as_a_hard_keyword,
            "import",
            HardKeyword::Import
        ),
        (
            classifies_package_as_a_hard_keyword,
            "package",
            HardKeyword::Package
        ),
        (classifies_do_as_a_hard_keyword, "do", HardKeyword::Do),
        (
            classifies_sealed_as_a_hard_keyword,
            "sealed",
            HardKeyword::Sealed
        ),
        (
            classifies_throw_as_a_hard_keyword,
            "throw",
            HardKeyword::Throw
        ),
        (classifies_try_as_a_hard_keyword, "try", HardKeyword::Try),
        (
            classifies_catch_as_a_hard_keyword,
            "catch",
            HardKeyword::Catch
        ),
        (
            classifies_finally_as_a_hard_keyword,
            "finally",
            HardKeyword::Finally
        ),
        (
            classifies_while_as_a_hard_keyword,
            "while",
            HardKeyword::While
        ),
        (
            classifies_return_as_a_hard_keyword,
            "return",
            HardKeyword::Return
        ),
        (classifies_with_as_a_hard_keyword, "with", HardKeyword::With),
        (classifies_case_as_a_hard_keyword, "case", HardKeyword::Case),
        (classifies_val_as_a_hard_keyword, "val", HardKeyword::Val),
        (
            classifies_implicit_as_a_hard_keyword,
            "implicit",
            HardKeyword::Implicit
        ),
        (classifies_var_as_a_hard_keyword, "var", HardKeyword::Var),
        (classifies_def_as_a_hard_keyword, "def", HardKeyword::Def),
        (classifies_type_as_a_hard_keyword, "type", HardKeyword::Type),
        (
            classifies_object_as_a_hard_keyword,
            "object",
            HardKeyword::Object
        ),
        (
            classifies_yield_as_a_hard_keyword,
            "yield",
            HardKeyword::Yield
        ),
        (
            classifies_trait_as_a_hard_keyword,
            "trait",
            HardKeyword::Trait
        ),
        (
            classifies_match_as_a_hard_keyword,
            "match",
            HardKeyword::Match
        ),
        (classifies_lazy_as_a_hard_keyword, "lazy", HardKeyword::Lazy),
        (classifies_then_as_a_hard_keyword, "then", HardKeyword::Then),
        (
            classifies_for_some_as_a_hard_keyword,
            "forSome",
            HardKeyword::ForSome
        ),
        (classifies_enum_as_a_hard_keyword, "enum", HardKeyword::Enum),
        (
            classifies_given_as_a_hard_keyword,
            "given",
            HardKeyword::Given
        ),
        (
            classifies_export_as_a_hard_keyword,
            "export",
            HardKeyword::Export
        ),
        (
            classifies_macro_as_a_hard_keyword,
            "macro",
            HardKeyword::Macro
        ),
        (classifies_end_as_a_hard_keyword, "end", HardKeyword::End),
    );

    macro_rules! punctuation_tests {
        ($(($name:ident, $spelling:literal, $punctuation:expr)),+ $(,)?) => {
            $(
                #[test]
                fn $name() {
                    let (items, diagnostics) = scan($spelling);

                    assert_eq!(
                        items,
                        vec![
                            token(
                                RawTokenKind::Punctuation($punctuation),
                                0,
                                $spelling.len() as u32,
                            ),
                            token(
                                RawTokenKind::Eof,
                                $spelling.len() as u32,
                                $spelling.len() as u32,
                            ),
                        ]
                    );
                    assert!(diagnostics.is_empty());
                }
            )+
        };
    }

    punctuation_tests!(
        (classifies_comma_as_punctuation, ",", Punctuation::Comma),
        (
            classifies_semicolon_as_punctuation,
            ";",
            Punctuation::Semicolon
        ),
        (classifies_dot_as_punctuation, ".", Punctuation::Dot),
        (classifies_colon_as_punctuation, ":", Punctuation::Colon),
        (
            classifies_left_paren_as_punctuation,
            "(",
            Punctuation::LeftParen
        ),
        (
            classifies_right_paren_as_punctuation,
            ")",
            Punctuation::RightParen
        ),
        (
            classifies_left_bracket_as_punctuation,
            "[",
            Punctuation::LeftBracket
        ),
        (
            classifies_right_bracket_as_punctuation,
            "]",
            Punctuation::RightBracket
        ),
        (
            classifies_left_brace_as_punctuation,
            "{",
            Punctuation::LeftBrace
        ),
        (
            classifies_right_brace_as_punctuation,
            "}",
            Punctuation::RightBrace
        ),
    );

    macro_rules! trivia_tests {
        ($(($name:ident, $spelling:literal, $trivia:expr)),+ $(,)?) => {
            $(
                #[test]
                fn $name() {
                    let (items, diagnostics) = scan($spelling);

                    assert_eq!(
                        items,
                        vec![
                            trivia($trivia, 0, $spelling.len() as u32),
                            token(
                                RawTokenKind::Eof,
                                $spelling.len() as u32,
                                $spelling.len() as u32,
                            ),
                        ]
                    );
                    assert!(diagnostics.is_empty());
                }
            )+
        };
    }

    trivia_tests!(
        (classifies_spaces_as_trivia, " ", TriviaKind::Spaces),
        (classifies_tabs_as_trivia, "\t", TriviaKind::Tabs),
        (
            classifies_crlf_as_one_newline_trivia,
            "\r\n",
            TriviaKind::Newline
        ),
        (
            classifies_form_feed_as_newline_trivia,
            "\u{000c}",
            TriviaKind::Newline
        ),
        (
            classifies_line_comment_as_trivia,
            "// comment",
            TriviaKind::LineComment
        ),
        (
            classifies_block_comment_as_trivia,
            "/* comment */",
            TriviaKind::BlockComment
        ),
    );

    macro_rules! literal_tests {
        ($(($name:ident, $spelling:literal, $literal:expr)),+ $(,)?) => {
            $(
                #[test]
                fn $name() {
                    let (items, diagnostics) = scan($spelling);

                    assert_eq!(
                        items,
                        vec![
                            token(
                                $literal,
                                0,
                                $spelling.len() as u32,
                            ),
                            token(
                                RawTokenKind::Eof,
                                $spelling.len() as u32,
                                $spelling.len() as u32,
                            ),
                        ]
                    );
                    assert!(diagnostics.is_empty());
                }
            )+
        };
    }

    literal_tests!(
        (
            classifies_a_character_literal,
            "'a'",
            RawTokenKind::CharLiteral
        ),
        (
            classifies_an_open_bracket_character_literal,
            "'['",
            RawTokenKind::CharLiteral
        ),
        (
            classifies_a_close_bracket_character_literal,
            "']'",
            RawTokenKind::CharLiteral
        ),
        (
            classifies_an_open_brace_character_literal,
            "'{'",
            RawTokenKind::CharLiteral
        ),
        (
            classifies_a_close_brace_character_literal,
            "'}'",
            RawTokenKind::CharLiteral
        ),
        (
            classifies_an_integer_literal,
            "42",
            RawTokenKind::IntegerLiteral
        ),
        (
            classifies_a_decimal_literal,
            "1.0",
            RawTokenKind::DecimalLiteral
        ),
        (
            classifies_an_exponent_literal,
            "1e2",
            RawTokenKind::ExponentLiteral
        ),
        (classifies_a_long_literal, "42L", RawTokenKind::LongLiteral),
        (
            classifies_a_float_literal,
            "1.0F",
            RawTokenKind::FloatLiteral
        ),
        (
            classifies_a_double_literal,
            "1.0D",
            RawTokenKind::DoubleLiteral
        ),
        (
            classifies_a_string_literal,
            "\"text\"",
            RawTokenKind::StringLiteral
        ),
    );

    #[test]
    fn emits_a_plain_identifier_with_exact_span() {
        let (items, diagnostics) = scan("alpha");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::Identifier, 0, 5),
                token(RawTokenKind::Eof, 5, 5),
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn emits_a_backquoted_identifier_with_exact_span() {
        let (items, diagnostics) = scan("`a-b`");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::BackquotedIdentifier, 0, 5),
                token(RawTokenKind::Eof, 5, 5),
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn emits_an_ascii_operator_with_exact_span() {
        let (items, diagnostics) = scan("++");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::Operator, 0, 2),
                token(RawTokenKind::Eof, 2, 2),
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn unicode_arrows_at_token_start_leave_an_adjacent_prefix_operator() {
        for arrow in ["⇒", "←"] {
            let (items, diagnostics) = scan(&format!("{arrow}-x"));
            assert_eq!(items[0], token(RawTokenKind::Operator, 0, 3));
            assert_eq!(items[1], token(RawTokenKind::Operator, 3, 4));
            assert_eq!(
                scan(&format!("+{arrow}")).0[0],
                token(RawTokenKind::Operator, 0, 4)
            );
            assert!(diagnostics.is_empty());
        }
    }

    #[test]
    fn emits_a_unicode_operator_with_exact_span() {
        let (items, diagnostics) = scan("©");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::Operator, 0, 2),
                token(RawTokenKind::Eof, 2, 2),
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn emits_a_quote_marker_with_exact_span() {
        let (items, diagnostics) = scan("'{");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::Quote, 0, 1),
                token(RawTokenKind::Punctuation(Punctuation::LeftBrace), 1, 2),
                token(RawTokenKind::Eof, 2, 2),
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn emits_a_legacy_quote_id_with_exact_span() {
        let (items, diagnostics) = scan("'name");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::QuoteId, 0, 5),
                token(RawTokenKind::Eof, 5, 5),
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn emits_xml_start_with_exact_span() {
        let (items, diagnostics) = scan("<tag/>");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::XmlStart, 0, 1),
                token(RawTokenKind::Identifier, 1, 4),
                token(RawTokenKind::Operator, 4, 6),
                token(RawTokenKind::Eof, 6, 6),
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn keeps_a_less_than_after_an_identifier_as_an_operator() {
        let (items, diagnostics) = scan("a<b");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::Identifier, 0, 1),
                token(RawTokenKind::Operator, 1, 2),
                token(RawTokenKind::Identifier, 2, 3),
                token(RawTokenKind::Eof, 3, 3),
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn comparisons_with_scala_only_name_starts_do_not_open_xml_literals() {
        for source in ["x <$limit", "x <ʰ", "x <𐐀"] {
            let (items, diagnostics) = scan(source);
            assert_eq!(items[2], token(RawTokenKind::Operator, 2, 3));
            assert!(diagnostics.is_empty(), "{source}");
        }
        assert_eq!(scan("<_x/>").0[0], token(RawTokenKind::XmlStart, 0, 1));
    }

    #[test]
    fn recognizes_an_xml_processing_instruction_start() {
        let (items, _) = scan("<?xml version=\"1.0\"?>");

        assert_eq!(items.first(), Some(&token(RawTokenKind::XmlStart, 0, 1)));
    }

    #[test]
    fn emits_an_error_token_for_an_unsupported_character() {
        let (items, diagnostics) = scan("\0");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::Error, 0, 1),
                token(RawTokenKind::Eof, 1, 1),
            ]
        );
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].span(), TextRange::new(0, 1).unwrap());
        assert_eq!(diagnostics[0].severity(), DiagnosticSeverity::Error);
        assert_eq!(
            diagnostics[0].issue(),
            &LexerIssue::UnsupportedSourceCharacter { character: '\0' }
        );
    }

    fn trivia(kind: TriviaKind, start: u32, end: u32) -> RawItem {
        RawItem::Trivia(Trivia {
            kind,
            span: TextRange::new(start, end).expect("valid range"),
        })
    }

    #[test]
    fn emits_identifiers_hard_keywords_and_eof() {
        let (items, diagnostics) = scan("class Foo");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::Keyword(HardKeyword::Class), 0, 5),
                trivia(TriviaKind::Spaces, 5, 6),
                token(RawTokenKind::Identifier, 6, 9),
                token(RawTokenKind::Eof, 9, 9),
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn hard_keywords_before_quotes_are_not_interpolator_prefixes() {
        let (items, diagnostics) = scan("then\"\" else\"other\" do\"body\"");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::Keyword(HardKeyword::Then), 0, 4),
                token(RawTokenKind::StringLiteral, 4, 6),
                trivia(TriviaKind::Spaces, 6, 7),
                token(RawTokenKind::Keyword(HardKeyword::Else), 7, 11),
                token(RawTokenKind::StringLiteral, 11, 18),
                trivia(TriviaKind::Spaces, 18, 19),
                token(RawTokenKind::Keyword(HardKeyword::Do), 19, 21),
                token(RawTokenKind::StringLiteral, 21, 27),
                token(RawTokenKind::Eof, 27, 27),
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn applies_jdk_identifier_rules_at_token_boundaries() {
        let (items, diagnostics) = scan("℘x x²");
        assert_eq!(
            items,
            [
                token(RawTokenKind::Identifier, 0, 4),
                trivia(TriviaKind::Spaces, 4, 5),
                token(RawTokenKind::Identifier, 5, 6),
                token(RawTokenKind::Error, 6, 8),
                token(RawTokenKind::Eof, 8, 8),
            ]
        );
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            diagnostics[0].issue(),
            &LexerIssue::UnsupportedSourceCharacter { character: '²' }
        );
        assert_eq!(diagnostics[0].span(), TextRange::new(6, 8).unwrap());
        let (items, diagnostics) = scan("x_℘y");
        assert_eq!(
            items,
            [
                token(RawTokenKind::Identifier, 0, 6),
                token(RawTokenKind::Eof, 6, 6)
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn reports_non_scala_whitespace_as_source_characters() {
        for ch in ['\u{000b}', '\u{00a0}', '\u{2028}'] {
            let source = format!("{ch}x");
            let end = ch.len_utf8() as u32;
            let (items, diagnostics) = scan(&source);
            assert_eq!(
                items,
                [
                    token(RawTokenKind::Error, 0, end),
                    token(RawTokenKind::Identifier, end, end + 1),
                    token(RawTokenKind::Eof, end + 1, end + 1)
                ]
            );
            assert_eq!(diagnostics.len(), 1);
            assert_eq!(
                diagnostics[0].issue(),
                &LexerIssue::UnsupportedSourceCharacter { character: ch }
            );
            assert_eq!(diagnostics[0].span(), TextRange::new(0, end).unwrap());
        }
    }

    #[test]
    fn accepts_combining_marks_in_identifier_parts() {
        let source = "val a\u{0301} = 1";
        let (items, diagnostics) = scan(source);

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::Keyword(HardKeyword::Val), 0, 3),
                trivia(TriviaKind::Spaces, 3, 4),
                token(RawTokenKind::Identifier, 4, 7),
                trivia(TriviaKind::Spaces, 7, 8),
                token(RawTokenKind::Operator, 8, 9),
                trivia(TriviaKind::Spaces, 9, 10),
                token(RawTokenKind::IntegerLiteral, 10, 11),
                token(RawTokenKind::Eof, 11, 11),
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn accepts_supplementary_unicode_identifier_starts() {
        let source = "val 𐐀 = 1";
        let (items, diagnostics) = scan(source);

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::Keyword(HardKeyword::Val), 0, 3),
                trivia(TriviaKind::Spaces, 3, 4),
                token(RawTokenKind::Identifier, 4, 8),
                trivia(TriviaKind::Spaces, 8, 9),
                token(RawTokenKind::Operator, 9, 10),
                trivia(TriviaKind::Spaces, 10, 11),
                token(RawTokenKind::IntegerLiteral, 11, 12),
                token(RawTokenKind::Eof, 12, 12),
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn keeps_soft_keywords_as_identifiers() {
        let (items, diagnostics) = scan("using inline extension end");
        let kinds: Vec<_> = items
            .iter()
            .filter_map(|item| match item {
                RawItem::Token(token) if token.kind != RawTokenKind::Eof => Some(token.kind),
                _ => None,
            })
            .collect();

        assert_eq!(
            kinds,
            vec![
                RawTokenKind::Identifier,
                RawTokenKind::Identifier,
                RawTokenKind::Identifier,
                RawTokenKind::Keyword(HardKeyword::End),
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn keeps_soft_modifier_words_as_identifiers() {
        let (items, diagnostics) = scan("using extension inline");
        let kinds: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token.kind),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            kinds,
            vec![
                RawTokenKind::Identifier,
                RawTokenKind::Identifier,
                RawTokenKind::Identifier,
                RawTokenKind::Eof,
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn keeps_soft_type_modifier_words_as_identifiers() {
        let (items, diagnostics) = scan("opaque open transparent");
        let kinds: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token.kind),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            kinds,
            vec![
                RawTokenKind::Identifier,
                RawTokenKind::Identifier,
                RawTokenKind::Identifier,
                RawTokenKind::Eof,
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn keeps_soft_context_words_as_identifiers() {
        let (items, diagnostics) = scan("as derives infix");
        let kinds: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token.kind),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            kinds,
            vec![
                RawTokenKind::Identifier,
                RawTokenKind::Identifier,
                RawTokenKind::Identifier,
                RawTokenKind::Eof,
            ]
        );
        assert!(diagnostics.is_empty());
    }

    macro_rules! soft_keyword_tests {
        ($(($name:ident, $spelling:literal)),+ $(,)?) => {
            $(
                #[test]
                fn $name() {
                    let (items, diagnostics) = scan($spelling);

                    assert_eq!(
                        items,
                        vec![
                            token(
                                RawTokenKind::Identifier,
                                0,
                                $spelling.len() as u32,
                            ),
                            token(
                                RawTokenKind::Eof,
                                $spelling.len() as u32,
                                $spelling.len() as u32,
                            ),
                        ]
                    );
                    assert!(diagnostics.is_empty());
                }
            )+
        };
    }

    soft_keyword_tests!(
        (keeps_using_as_a_raw_identifier, "using"),
        (keeps_extension_as_a_raw_identifier, "extension"),
        (keeps_inline_as_a_raw_identifier, "inline"),
        (keeps_opaque_as_a_raw_identifier, "opaque"),
        (keeps_open_as_a_raw_identifier, "open"),
        (keeps_transparent_as_a_raw_identifier, "transparent"),
        (keeps_as_as_a_raw_identifier, "as"),
        (keeps_derives_as_a_raw_identifier, "derives"),
        (keeps_infix_as_a_raw_identifier, "infix"),
    );

    #[test]
    fn emits_a_valid_backquoted_identifier() {
        let (items, diagnostics) = scan("`foo-bar`");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::BackquotedIdentifier, 0, 9),
                token(RawTokenKind::Eof, 9, 9),
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn emits_structural_punctuation_and_greedy_operators() {
        let (items, diagnostics) = scan("(x ++ y)::z");
        let tokens: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token.kind),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            tokens,
            vec![
                RawTokenKind::Punctuation(Punctuation::LeftParen),
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Identifier,
                RawTokenKind::Punctuation(Punctuation::RightParen),
                RawTokenKind::Operator,
                RawTokenKind::Identifier,
                RawTokenKind::Eof,
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn emits_a_supplementary_unicode_symbol_as_an_operator() {
        let (items, diagnostics) = scan("left 🂡 right");
        let kinds: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token.kind),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            kinds,
            vec![
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Identifier,
                RawTokenKind::Eof,
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn emits_a_non_ascii_symbol_as_an_operator() {
        let (items, diagnostics) = scan("left © right");
        let kinds: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token.kind),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            kinds,
            vec![
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Identifier,
                RawTokenKind::Eof,
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn preserves_spaces_tabs_and_physical_newlines() {
        let (items, diagnostics) = scan("a \t\r\nb");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::Identifier, 0, 1),
                trivia(TriviaKind::Spaces, 1, 2),
                trivia(TriviaKind::Tabs, 2, 3),
                trivia(TriviaKind::Newline, 3, 5),
                token(RawTokenKind::Identifier, 5, 6),
                token(RawTokenKind::Eof, 6, 6),
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn preserves_form_feed_as_newline_trivia() {
        let (items, diagnostics) = scan("a\u{000c}b");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::Identifier, 0, 1),
                trivia(TriviaKind::Newline, 1, 2),
                token(RawTokenKind::Identifier, 2, 3),
                token(RawTokenKind::Eof, 3, 3),
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn reports_substitute_as_an_illegal_character() {
        let (items, diagnostics) = scan("a\u{001a}b");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::Identifier, 0, 1),
                token(RawTokenKind::Error, 1, 2),
                token(RawTokenKind::Identifier, 2, 3),
                token(RawTokenKind::Eof, 3, 3),
            ]
        );
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].span(), TextRange::new(1, 2).unwrap());
        assert_eq!(
            diagnostics[0].issue(),
            &LexerIssue::UnsupportedSourceCharacter {
                character: '\u{001a}'
            }
        );
    }

    #[test]
    fn stops_a_line_comment_before_substitute() {
        let (items, diagnostics) = scan("a // comment\u{001a}b");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::Identifier, 0, 1),
                trivia(TriviaKind::Spaces, 1, 2),
                trivia(TriviaKind::LineComment, 2, 12),
                token(RawTokenKind::Error, 12, 13),
                token(RawTokenKind::Identifier, 13, 14),
                token(RawTokenKind::Eof, 14, 14),
            ]
        );
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].span(), TextRange::new(12, 13).unwrap());
    }

    #[test]
    fn reports_substitute_as_unclosed_simple_string_content() {
        let (items, diagnostics) = scan("\"a\u{001a}b");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::Error, 0, 2),
                token(RawTokenKind::Error, 2, 3),
                token(RawTokenKind::Identifier, 3, 4),
                token(RawTokenKind::Eof, 4, 4),
            ]
        );
        assert_eq!(diagnostics.len(), 2);
        assert_eq!(diagnostics[0].span(), TextRange::new(0, 2).unwrap());
        assert_eq!(
            diagnostics[0].issue(),
            &LexerIssue::Literal(LiteralIssue::UnclosedString { multiline: false })
        );
        assert_eq!(diagnostics[1].span(), TextRange::new(2, 3).unwrap());
    }

    #[test]
    fn reports_substitute_as_unclosed_multiline_string_content() {
        let (items, diagnostics) = scan("\"\"\"a\u{001a}b");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::Error, 0, 4),
                token(RawTokenKind::Error, 4, 5),
                token(RawTokenKind::Identifier, 5, 6),
                token(RawTokenKind::Eof, 6, 6),
            ]
        );
        assert_eq!(diagnostics.len(), 2);
        assert_eq!(diagnostics[0].span(), TextRange::new(0, 4).unwrap());
        assert_eq!(
            diagnostics[0].issue(),
            &LexerIssue::Literal(LiteralIssue::UnclosedString { multiline: true })
        );
        assert_eq!(diagnostics[1].span(), TextRange::new(4, 5).unwrap());
    }

    #[test]
    fn preserves_line_comments_without_consuming_the_newline() {
        let (items, diagnostics) = scan("a // comment\nb");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::Identifier, 0, 1),
                trivia(TriviaKind::Spaces, 1, 2),
                trivia(TriviaKind::LineComment, 2, 12),
                trivia(TriviaKind::Newline, 12, 13),
                token(RawTokenKind::Identifier, 13, 14),
                token(RawTokenKind::Eof, 14, 14),
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn supports_nested_block_comments() {
        let (items, diagnostics) = scan("a/* outer /* inner */ outer */b");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::Identifier, 0, 1),
                trivia(TriviaKind::BlockComment, 1, 30),
                token(RawTokenKind::Identifier, 30, 31),
                token(RawTokenKind::Eof, 31, 31),
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn reports_an_unterminated_block_comment_and_recovers_at_eof() {
        let (items, diagnostics) = scan("/* comment");

        assert_eq!(
            items,
            vec![
                trivia(TriviaKind::BlockComment, 0, 10),
                token(RawTokenKind::Eof, 10, 10),
            ]
        );
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            diagnostics[0].span(),
            TextRange::new(0, 10).expect("valid range")
        );
        assert_eq!(diagnostics[0].severity(), DiagnosticSeverity::Error);
        assert_eq!(
            diagnostics[0].issue(),
            &LexerIssue::UnterminatedBlockComment
        );
    }

    #[test]
    fn keeps_a_closed_backquoted_name_after_an_invalid_escape() {
        let (items, diagnostics) = scan(r#"`a\q`"#);
        assert_eq!(items[0], token(RawTokenKind::BackquotedIdentifier, 0, 5));
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].span(), TextRange::new(2, 4).unwrap());
        assert_eq!(
            diagnostics[0].issue(),
            &LexerIssue::Escape(EscapeIssue::InvalidEscapeCharacter { character: 'q' })
        );
    }

    #[test]
    fn validates_the_decoded_spelling_of_backquoted_names() {
        let (items, diagnostics) = scan(r#"`\u005f`"#);
        assert_eq!(items[0], token(RawTokenKind::Error, 0, 8));
        assert_eq!(
            diagnostics[0].issue(),
            &LexerIssue::EmptyOrUnderscoreBackquotedIdentifier
        );
        assert_eq!(
            scan(r#"`\uD83D\uDE00`"#).0[0],
            token(RawTokenKind::BackquotedIdentifier, 0, 14)
        );
        let (items, diagnostics) = scan(r#"`\uD800`"#);
        assert_eq!(items[0], token(RawTokenKind::Error, 0, 8));
        assert_eq!(
            diagnostics[0].issue().code(),
            "lexer.non_scalar_backquoted_identifier"
        );
    }

    #[test]
    fn rejects_empty_and_underscore_backquoted_identifiers() {
        let (items, diagnostics) = scan("`` `_`");
        let errors: Vec<_> = items
            .iter()
            .filter_map(|item| match item {
                RawItem::Token(token) if token.kind == RawTokenKind::Error => Some(token.span),
                _ => None,
            })
            .collect();

        assert_eq!(
            errors,
            vec![TextRange::new(0, 2).unwrap(), TextRange::new(3, 6).unwrap()]
        );
        assert_eq!(diagnostics.len(), 2);
        assert_eq!(
            diagnostics
                .iter()
                .map(|diagnostic| diagnostic.issue())
                .collect::<Vec<_>>(),
            vec![
                &LexerIssue::EmptyOrUnderscoreBackquotedIdentifier,
                &LexerIssue::EmptyOrUnderscoreBackquotedIdentifier,
            ]
        );
        assert_eq!(
            diagnostics
                .iter()
                .map(|diagnostic| diagnostic.span())
                .collect::<Vec<_>>(),
            vec![TextRange::new(0, 2).unwrap(), TextRange::new(3, 6).unwrap()]
        );
        assert!(
            diagnostics
                .iter()
                .all(|diagnostic| diagnostic.severity() == DiagnosticSeverity::Error)
        );
    }

    #[test]
    fn reports_an_unterminated_backquoted_identifier_with_a_typed_issue() {
        let (items, diagnostics) = scan("`name");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::Error, 0, 5),
                token(RawTokenKind::Eof, 5, 5)
            ]
        );
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].severity(), DiagnosticSeverity::Error);
        assert_eq!(diagnostics[0].span(), TextRange::new(0, 5).unwrap());
        assert_eq!(
            diagnostics[0].issue(),
            &LexerIssue::UnterminatedBackquotedIdentifier
        );
    }

    #[test]
    fn keeps_identifier_operator_suffixes_together() {
        let (items, diagnostics) = scan("foo_::");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::Identifier, 0, 6),
                token(RawTokenKind::Eof, 6, 6),
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn standalone_colons_before_comments_keep_the_parser_colon_protocol() {
        for source in ["x:/*doc*/T", "x://doc\n  y"] {
            let (items, diagnostics) = scan(source);
            assert_eq!(
                items[1],
                token(RawTokenKind::Punctuation(Punctuation::Colon), 1, 2)
            );
            assert!(diagnostics.is_empty());
        }
        assert_eq!(scan("x:/y").0[1], token(RawTokenKind::Operator, 1, 3));
    }

    #[test]
    fn identifier_suffix_stops_before_comment_trivia() {
        for (source, end, kind) in [
            ("name_+/* msg */", 6, TriviaKind::BlockComment),
            ("name_// msg", 5, TriviaKind::LineComment),
        ] {
            let (items, diagnostics) = scan(source);
            let len = source.len() as u32;
            assert_eq!(
                items,
                [
                    token(RawTokenKind::Identifier, 0, end),
                    trivia(kind, end, len),
                    token(RawTokenKind::Eof, len, len),
                ]
            );
            assert!(diagnostics.is_empty());
        }
    }

    #[test]
    fn simple_splices_stop_before_dollars_and_operator_suffixes() {
        let (items, diagnostics) = scan(r#"s"$a$b_+""#);
        assert_eq!(
            items,
            [
                token(RawTokenKind::InterpolationId, 0, 1),
                token(RawTokenKind::StringPart, 1, 3),
                token(RawTokenKind::Identifier, 3, 4),
                token(RawTokenKind::StringPart, 4, 5),
                token(RawTokenKind::Identifier, 5, 7),
                token(RawTokenKind::StringPart, 7, 9),
                token(RawTokenKind::Eof, 9, 9),
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn stops_an_operator_before_a_comment() {
        let (items, diagnostics) = scan("+/* comment */+");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::Operator, 0, 1),
                trivia(TriviaKind::BlockComment, 1, 14),
                token(RawTokenKind::Operator, 14, 15),
                token(RawTokenKind::Eof, 15, 15),
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn raw_items_cover_the_source_without_gaps() {
        let source = "class Foo/* comment */\r\nfoo_+";
        let (items, diagnostics) = scan(source);
        let mut offset = 0;

        for item in items {
            let span = match item {
                RawItem::Token(token) if token.kind == RawTokenKind::Eof => token.span,
                RawItem::Token(token) => token.span,
                RawItem::Trivia(trivia) => trivia.span,
            };
            assert_eq!(span.start(), offset);
            offset = span.end();
        }

        assert_eq!(offset, source.len() as u32);
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn recognizes_integer_bases_and_numeric_separators() {
        let (items, diagnostics) = scan("0 42 1_000 0xff 0b1010");
        let kinds: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) if token.kind != RawTokenKind::Eof => Some(token.kind),
                _ => None,
            })
            .collect();

        assert_eq!(
            kinds,
            vec![
                RawTokenKind::IntegerLiteral,
                RawTokenKind::IntegerLiteral,
                RawTokenKind::IntegerLiteral,
                RawTokenKind::IntegerLiteral,
                RawTokenKind::IntegerLiteral,
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn recognizes_decimal_exponent_and_suffix_forms() {
        let (items, diagnostics) = scan("1.0 .5 1e10 1e-10 1f 1d 1L 1.");
        let kinds: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token.kind),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            kinds,
            vec![
                RawTokenKind::DecimalLiteral,
                RawTokenKind::DecimalLiteral,
                RawTokenKind::ExponentLiteral,
                RawTokenKind::ExponentLiteral,
                RawTokenKind::FloatLiteral,
                RawTokenKind::DoubleLiteral,
                RawTokenKind::LongLiteral,
                RawTokenKind::IntegerLiteral,
                RawTokenKind::Punctuation(Punctuation::Dot),
                RawTokenKind::Eof,
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn recognizes_case_variants_of_numeric_suffixes_and_exponent_separators() {
        let (items, diagnostics) = scan("1l 1F 1D 1.0e1_0");
        let kinds: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token.kind),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            kinds,
            vec![
                RawTokenKind::LongLiteral,
                RawTokenKind::FloatLiteral,
                RawTokenKind::DoubleLiteral,
                RawTokenKind::ExponentLiteral,
                RawTokenKind::Eof,
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn keeps_unary_minus_outside_the_numeric_literal() {
        let (items, diagnostics) = scan("-123");
        let kinds: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token.kind),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            kinds,
            vec![
                RawTokenKind::Operator,
                RawTokenKind::IntegerLiteral,
                RawTokenKind::Eof
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn scans_leading_dot_exponents_and_permitted_digit_separators() {
        for (source, kind) in [
            (".5e2", RawTokenKind::ExponentLiteral),
            (".5E-1f", RawTokenKind::FloatLiteral),
            ("1__000", RawTokenKind::IntegerLiteral),
            ("0x_FF", RawTokenKind::IntegerLiteral),
            ("0b__10L", RawTokenKind::LongLiteral),
            ("1.2__3e4__5", RawTokenKind::ExponentLiteral),
        ] {
            let end = source.len() as u32;
            let (items, diagnostics) = scan(source);
            assert_eq!(
                items,
                [token(kind, 0, end), token(RawTokenKind::Eof, end, end)],
                "{source}"
            );
            assert!(diagnostics.is_empty(), "{source}: {diagnostics:?}");
        }
    }

    #[test]
    fn diagnoses_malformed_numeric_separators() {
        let (items, diagnostics) = scan("1_ 0x_1 1.0_");

        assert!(items.iter().all(|item| !matches!(
            item,
            RawItem::Token(RawToken {
                kind: RawTokenKind::Error,
                ..
            })
        )));
        assert_eq!(diagnostics.len(), 2);
        assert_eq!(
            diagnostics
                .iter()
                .map(|diagnostic| diagnostic.issue())
                .collect::<Vec<_>>(),
            vec![
                &LexerIssue::Numeric(NumericIssue::TrailingSeparator),
                &LexerIssue::Numeric(NumericIssue::TrailingSeparator),
            ]
        );
        assert_eq!(
            diagnostics
                .iter()
                .map(|diagnostic| diagnostic.span())
                .collect::<Vec<_>>(),
            vec![
                TextRange::new(0, 2).unwrap(),
                TextRange::new(8, 12).unwrap(),
            ]
        );
    }

    #[test]
    fn reports_an_invalid_numeric_identifier_suffix_as_a_typed_issue() {
        let (items, diagnostics) = scan("123abc");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::IntegerLiteral, 0, 3),
                token(RawTokenKind::Identifier, 3, 6),
                token(RawTokenKind::Eof, 6, 6),
            ]
        );
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].span(), TextRange::new(0, 3).unwrap());
        assert_eq!(
            diagnostics[0].issue(),
            &LexerIssue::Numeric(NumericIssue::InvalidNumber)
        );
    }

    #[test]
    fn reports_missing_exponent_digits_and_keeps_the_numeric_token() {
        let (items, diagnostics) = scan("1e+ next");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::ExponentLiteral, 0, 3),
                trivia(TriviaKind::Spaces, 3, 4),
                token(RawTokenKind::Identifier, 4, 8),
                token(RawTokenKind::Eof, 8, 8),
            ]
        );
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            diagnostics[0].span(),
            TextRange::new(0, 3).expect("valid range")
        );
        assert_eq!(diagnostics[0].severity(), DiagnosticSeverity::Error);
        assert_eq!(
            diagnostics[0].issue(),
            &LexerIssue::Numeric(NumericIssue::MissingDigits {
                component: NumericComponent::Exponent,
            })
        );
    }

    #[test]
    fn reports_missing_digits_after_hex_and_binary_prefixes() {
        let (items, diagnostics) = scan("0x 0b");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::IntegerLiteral, 0, 2),
                trivia(TriviaKind::Spaces, 2, 3),
                token(RawTokenKind::IntegerLiteral, 3, 5),
                token(RawTokenKind::Eof, 5, 5),
            ]
        );
        assert_eq!(diagnostics.len(), 2);
        assert_eq!(
            diagnostics
                .iter()
                .map(|diagnostic| diagnostic.issue())
                .collect::<Vec<_>>(),
            vec![
                &LexerIssue::Numeric(NumericIssue::MissingDigits {
                    component: NumericComponent::BasePrefix { base: 16 },
                }),
                &LexerIssue::Numeric(NumericIssue::MissingDigits {
                    component: NumericComponent::BasePrefix { base: 2 },
                }),
            ]
        );
        assert_eq!(
            diagnostics
                .iter()
                .map(|diagnostic| diagnostic.span())
                .collect::<Vec<_>>(),
            vec![TextRange::new(0, 2).unwrap(), TextRange::new(3, 5).unwrap(),]
        );
        assert_eq!(
            diagnostics
                .iter()
                .map(|diagnostic| diagnostic.severity())
                .collect::<Vec<_>>(),
            vec![DiagnosticSeverity::Error; 2]
        );
    }

    #[test]
    fn reports_invalid_digits_after_hex_and_binary_prefixes() {
        let (items, diagnostics) = scan("0xg 0b2");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::IntegerLiteral, 0, 2),
                token(RawTokenKind::Identifier, 2, 3),
                trivia(TriviaKind::Spaces, 3, 4),
                token(RawTokenKind::IntegerLiteral, 4, 6),
                token(RawTokenKind::IntegerLiteral, 6, 7),
                token(RawTokenKind::Eof, 7, 7),
            ]
        );
        assert_eq!(diagnostics.len(), 2);
        assert_eq!(
            diagnostics
                .iter()
                .map(|diagnostic| diagnostic.issue())
                .collect::<Vec<_>>(),
            vec![
                &LexerIssue::Numeric(NumericIssue::InvalidDigitForBase {
                    digit: 'g',
                    base: 16,
                }),
                &LexerIssue::Numeric(NumericIssue::InvalidDigitForBase {
                    digit: '2',
                    base: 2,
                }),
            ]
        );
        assert_eq!(
            diagnostics
                .iter()
                .map(|diagnostic| diagnostic.span())
                .collect::<Vec<_>>(),
            vec![TextRange::new(0, 2).unwrap(), TextRange::new(4, 6).unwrap(),]
        );
        assert_eq!(
            diagnostics
                .iter()
                .map(|diagnostic| diagnostic.severity())
                .collect::<Vec<_>>(),
            vec![DiagnosticSeverity::Error; 2]
        );
    }

    #[test]
    fn does_not_accept_decimal_suffixes_on_non_decimal_literals() {
        let (items, diagnostics) = scan("0b1010f 0xffd");
        let kinds: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token.kind),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            kinds,
            vec![
                RawTokenKind::IntegerLiteral,
                RawTokenKind::Identifier,
                RawTokenKind::IntegerLiteral,
                RawTokenKind::Eof,
            ]
        );
        assert!(!diagnostics.is_empty());
    }

    #[test]
    fn recognizes_float_suffix_after_an_exponent() {
        let (items, diagnostics) = scan("1e2f");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::FloatLiteral, 0, 4),
                token(RawTokenKind::Eof, 4, 4),
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn recognizes_double_suffix_after_an_exponent() {
        let (items, diagnostics) = scan("1e2d");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::DoubleLiteral, 0, 4),
                token(RawTokenKind::Eof, 4, 4),
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn recognizes_a_long_suffix_after_an_uppercase_hex_literal() {
        let (items, diagnostics) = scan("0XFFL");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::LongLiteral, 0, 5),
                token(RawTokenKind::Eof, 5, 5),
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn reports_a_long_suffix_on_a_decimal_literal_as_an_error_token() {
        let (items, diagnostics) = scan("1.0L");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::Error, 0, 3),
                token(RawTokenKind::Identifier, 3, 4),
                token(RawTokenKind::Eof, 4, 4),
            ]
        );
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            diagnostics[0].issue(),
            &LexerIssue::Numeric(NumericIssue::LongSuffixOnNonInteger {
                literal_kind: NonIntegerLiteralKind::Decimal,
            })
        );
        assert_eq!(diagnostics[0].span(), TextRange::new(0, 3).unwrap());
    }

    #[test]
    fn reports_a_long_suffix_on_an_exponent_literal_as_an_error_token() {
        let (items, diagnostics) = scan("1e2L");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::Error, 0, 3),
                token(RawTokenKind::Identifier, 3, 4),
                token(RawTokenKind::Eof, 4, 4),
            ]
        );
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            diagnostics[0].issue(),
            &LexerIssue::Numeric(NumericIssue::LongSuffixOnNonInteger {
                literal_kind: NonIntegerLiteralKind::Exponent,
            })
        );
        assert_eq!(diagnostics[0].span(), TextRange::new(0, 3).unwrap());
    }

    #[test]
    fn recognizes_character_literals_and_unicode_escapes() {
        let (items, diagnostics) = scan(r#"'a' '\n' '\t' '\'' '\\' '\u0041'"#);
        let kinds: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token.kind),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            kinds,
            vec![
                RawTokenKind::CharLiteral,
                RawTokenKind::CharLiteral,
                RawTokenKind::CharLiteral,
                RawTokenKind::CharLiteral,
                RawTokenKind::CharLiteral,
                RawTokenKind::CharLiteral,
                RawTokenKind::Eof,
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn recognizes_a_space_character_literal() {
        let source = "' '";
        let (items, diagnostics) = scan(source);

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::CharLiteral, 0, source.len() as u32),
                token(RawTokenKind::Eof, source.len() as u32, source.len() as u32),
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn recognizes_a_tab_character_literal() {
        let source = "'\t'";
        let (items, diagnostics) = scan(source);

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::CharLiteral, 0, source.len() as u32),
                token(RawTokenKind::Eof, source.len() as u32, source.len() as u32),
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn accepts_repeated_unicode_escape_prefixes_in_strings() {
        let source = r#""\uuuu0041""#;
        let (items, diagnostics) = scan(source);

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::StringLiteral, 0, source.len() as u32),
                token(RawTokenKind::Eof, source.len() as u32, source.len() as u32),
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn accepts_uppercase_unicode_escape_prefixes_in_strings() {
        let source = r#""\U0041""#;
        let (items, diagnostics) = scan(source);

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::StringLiteral, 0, source.len() as u32),
                token(RawTokenKind::Eof, source.len() as u32, source.len() as u32),
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn recognizes_term_and_type_quote_markers() {
        let (items, diagnostics) = scan("'{ x }; '[List[Int]]");
        let kinds: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token.kind),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            kinds,
            vec![
                RawTokenKind::Quote,
                RawTokenKind::Punctuation(Punctuation::LeftBrace),
                RawTokenKind::Identifier,
                RawTokenKind::Punctuation(Punctuation::RightBrace),
                RawTokenKind::Punctuation(Punctuation::Semicolon),
                RawTokenKind::Quote,
                RawTokenKind::Punctuation(Punctuation::LeftBracket),
                RawTokenKind::Identifier,
                RawTokenKind::Punctuation(Punctuation::LeftBracket),
                RawTokenKind::Identifier,
                RawTokenKind::Punctuation(Punctuation::RightBracket),
                RawTokenKind::Punctuation(Punctuation::RightBracket),
                RawTokenKind::Eof,
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn distinguishes_quoted_operators_from_single_character_literals() {
        for (source, kind) in [
            ("'++", RawTokenKind::QuoteId),
            ("'+", RawTokenKind::QuoteId),
            ("'foo_+", RawTokenKind::QuoteId),
            ("'+'", RawTokenKind::CharLiteral),
        ] {
            let end = source.len() as u32;
            let (items, diagnostics) = scan(source);
            assert_eq!(
                items,
                [token(kind, 0, end), token(RawTokenKind::Eof, end, end)]
            );
            assert!(diagnostics.is_empty());
        }
    }

    #[test]
    fn recognizes_a_legacy_quoted_identifier() {
        let (items, diagnostics) = scan("'foo");
        let kinds: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token.kind),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(kinds, vec![RawTokenKind::QuoteId, RawTokenKind::Eof]);
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn keeps_a_legacy_quoted_identifier_bounded_by_a_line_break() {
        let (items, diagnostics) = scan("'foo\nbar");
        let kinds: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token.kind),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            kinds,
            vec![
                RawTokenKind::QuoteId,
                RawTokenKind::Identifier,
                RawTokenKind::Eof
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn recognizes_multiple_legacy_quoted_identifiers_on_one_line() {
        let (items, diagnostics) = scan("'foo + 'bar");
        let kinds: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token.kind),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            kinds,
            vec![
                RawTokenKind::QuoteId,
                RawTokenKind::Operator,
                RawTokenKind::QuoteId,
                RawTokenKind::Eof,
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn recognizes_a_legacy_quoted_identifier_before_a_character_literal() {
        let (items, diagnostics) = scan("'foo 'a'");
        let kinds: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token.kind),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            kinds,
            vec![
                RawTokenKind::QuoteId,
                RawTokenKind::CharLiteral,
                RawTokenKind::Eof,
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn recognizes_a_legacy_quoted_identifier_with_a_trailing_quote() {
        let (items, diagnostics) = scan("'name'");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::QuoteId, 0, 5),
                token(RawTokenKind::Error, 5, 6),
                token(RawTokenKind::Eof, 6, 6),
            ]
        );
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].span(), TextRange::new(5, 6).unwrap());
        assert_eq!(
            diagnostics[0].issue(),
            &LexerIssue::Literal(LiteralIssue::UnterminatedCharacter)
        );
    }

    #[test]
    fn recognizes_a_bare_quote_after_an_identifier() {
        let (items, diagnostics) = scan("x' = 1");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::Identifier, 0, 1),
                token(RawTokenKind::Quote, 1, 2),
                trivia(TriviaKind::Spaces, 2, 3),
                token(RawTokenKind::Operator, 3, 4),
                trivia(TriviaKind::Spaces, 4, 5),
                token(RawTokenKind::IntegerLiteral, 5, 6),
                token(RawTokenKind::Eof, 6, 6),
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn recovers_an_unclosed_character_literal_after_an_identifier_at_line_end() {
        let source = "value'\nnext";
        let (items, diagnostics) = scan(source);

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::Identifier, 0, 5),
                token(RawTokenKind::Error, 5, 6),
                trivia(TriviaKind::Newline, 6, 7),
                token(RawTokenKind::Identifier, 7, 11),
                token(RawTokenKind::Eof, 11, 11),
            ]
        );
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].span(), TextRange::new(5, 6).unwrap());
        assert_eq!(
            diagnostics[0].issue(),
            &LexerIssue::Literal(LiteralIssue::UnterminatedCharacter)
        );
    }

    #[test]
    fn recovers_an_unclosed_character_literal_after_an_operator_at_line_end() {
        let source = "+'\nnext";
        let (items, diagnostics) = scan(source);

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::Operator, 0, 1),
                token(RawTokenKind::Error, 1, 2),
                trivia(TriviaKind::Newline, 2, 3),
                token(RawTokenKind::Identifier, 3, 7),
                token(RawTokenKind::Eof, 7, 7),
            ]
        );
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].span(), TextRange::new(1, 2).unwrap());
        assert_eq!(
            diagnostics[0].issue(),
            &LexerIssue::Literal(LiteralIssue::UnterminatedCharacter)
        );
    }

    #[test]
    fn recovers_a_trailing_quote_after_a_legacy_identifier_at_line_end() {
        let source = "'name'\nnext";
        let (items, diagnostics) = scan(source);

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::QuoteId, 0, 5),
                token(RawTokenKind::Error, 5, 6),
                trivia(TriviaKind::Newline, 6, 7),
                token(RawTokenKind::Identifier, 7, 11),
                token(RawTokenKind::Eof, 11, 11),
            ]
        );
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].span(), TextRange::new(5, 6).unwrap());
        assert_eq!(
            diagnostics[0].issue(),
            &LexerIssue::Literal(LiteralIssue::UnterminatedCharacter)
        );
    }

    #[test]
    fn keeps_splice_syntax_as_identifier_and_brace_tokens() {
        let (items, diagnostics) = scan("${value}");
        let kinds: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token.kind),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            kinds,
            vec![
                RawTokenKind::Identifier,
                RawTokenKind::Punctuation(Punctuation::LeftBrace),
                RawTokenKind::Identifier,
                RawTokenKind::Punctuation(Punctuation::RightBrace),
                RawTokenKind::Eof,
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn recognizes_xml_start_before_a_closed_tag() {
        let (items, diagnostics) = scan("<tag></tag>");
        let kinds: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token.kind),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            kinds,
            vec![
                RawTokenKind::XmlStart,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Eof
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn recognizes_xml_start_before_a_bang_declaration() {
        let (items, diagnostics) = scan("<!DOCTYPE note><note />");
        let tokens: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            tokens.iter().map(|token| token.kind).collect::<Vec<_>>(),
            vec![
                RawTokenKind::XmlStart,
                RawTokenKind::Operator,
                RawTokenKind::Identifier,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Eof,
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn closes_a_standalone_cdata_declaration_before_the_next_literal() {
        let source = "<![CDATA[text]]>\n<ok/>";
        let (items, diagnostics) = scan(source);
        let xml_starts: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) if token.kind == RawTokenKind::XmlStart => {
                    Some(token.span.start())
                }
                _ => None,
            })
            .collect();

        assert_eq!(
            xml_starts,
            vec![
                0,
                source.find("<ok/>").expect("following XML literal") as u32
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn accepts_matching_nested_xml_tag_names() {
        let (_, diagnostics) = scan("<root><child/></root>");

        assert!(diagnostics.is_empty());
    }

    #[test]
    fn recovers_after_a_bare_less_than_in_xml_text() {
        let source = "<root>text < nested </root>\n<next/>";
        let (items, diagnostics) = scan(source);
        let tokens: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            tokens.iter().map(|token| token.kind).collect::<Vec<_>>(),
            vec![
                RawTokenKind::XmlStart,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::XmlStart,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Eof,
            ]
        );
        assert_eq!(
            tokens
                .iter()
                .map(|token| &source[token.span.start() as usize..token.span.end() as usize])
                .collect::<Vec<_>>(),
            vec![
                "<", "root", ">", "text", "<", "nested", "</", "root", ">", "<", "next", "/>", ""
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn recognizes_a_nested_xml_start_inside_a_comment_for_lexical_compatibility() {
        let source = "<root><!-- <nested/> --></root>";
        let (items, diagnostics) = scan(source);
        let tokens: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token),
                RawItem::Trivia(_) => None,
            })
            .collect();
        assert_eq!(
            tokens.iter().map(|token| token.kind).collect::<Vec<_>>(),
            vec![
                RawTokenKind::XmlStart,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::XmlStart,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Operator,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Eof,
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn diagnoses_a_mismatched_xml_closing_tag_name() {
        let source = "<root></wrong>";
        let (_, diagnostics) = scan(source);

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            xml_issue(&diagnostics[0]),
            &XmlIssue::MismatchedClosingTag {
                expected: "root".to_owned(),
                found: "wrong".to_owned(),
            }
        );
        assert_eq!(
            diagnostics[0].span(),
            TextRange::new((source.len() - 1) as u32, source.len() as u32).expect("valid range")
        );
    }

    #[test]
    fn diagnoses_an_xml_closing_tag_without_a_name() {
        let source = "<root></>";
        let (_, diagnostics) = scan(source);

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            xml_issue(&diagnostics[0]),
            &XmlIssue::ClosingTagNameExpected
        );
        assert_eq!(
            diagnostics[0].span(),
            TextRange::new((source.len() - 4) as u32, source.len() as u32).expect("valid range")
        );
    }

    #[test]
    fn diagnoses_an_attribute_name_on_an_xml_closing_tag() {
        let source = "<root></root id>";
        let (_, diagnostics) = scan(source);

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            xml_issue(&diagnostics[0]),
            &XmlIssue::ClosingTagCannotContainAttributes
        );
        assert_eq!(
            diagnostics[0].span(),
            TextRange::new(13, 15).expect("valid range")
        );
    }

    #[test]
    fn diagnoses_a_string_value_on_an_xml_closing_tag() {
        let source = r#"<root></root "value">"#;
        let (_, diagnostics) = scan(source);

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            xml_issue(&diagnostics[0]),
            &XmlIssue::ClosingTagCannotContainAttributes
        );
        assert_eq!(
            diagnostics[0].span(),
            TextRange::new(13, 20).expect("valid range")
        );
    }

    #[test]
    fn accepts_hard_keywords_as_xml_tag_names() {
        let (_, diagnostics) = scan("<if></if>");

        assert!(diagnostics.is_empty());
    }

    #[test]
    fn accepts_hyphenated_xml_tag_names() {
        let (_, diagnostics) = scan("<data-item></data-item>");

        assert!(diagnostics.is_empty());
    }

    #[test]
    fn accepts_namespaced_xml_attribute_names() {
        let (_, diagnostics) = scan(r#"<item xml:lang="en"/>"#);

        assert!(diagnostics.is_empty());
    }

    #[test]
    fn emits_xml_namespace_separators_as_operators() {
        let (items, diagnostics) = scan(r#"<ns:item xml:lang="en"/>"#);
        let kinds: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token.kind),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            kinds,
            vec![
                RawTokenKind::XmlStart,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Identifier,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::StringLiteral,
                RawTokenKind::Operator,
                RawTokenKind::Eof,
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn accepts_hyphenated_xml_attribute_names() {
        let (_, diagnostics) = scan("<item data-id={id}/>");

        assert!(diagnostics.is_empty());
    }

    #[test]
    fn accepts_a_string_literal_inside_an_expression_xml_attribute_value() {
        let (_, diagnostics) = scan(r#"<item title={"hello"}/>"#);

        assert!(diagnostics.is_empty());
    }

    #[test]
    fn accepts_a_character_literal_inside_an_expression_xml_attribute_value() {
        let (_, diagnostics) = scan("<item marker={'x'}/>");

        assert!(diagnostics.is_empty());
    }

    #[test]
    fn accepts_a_number_inside_an_expression_xml_attribute_value() {
        let (_, diagnostics) = scan("<item count={42}/>");

        assert!(diagnostics.is_empty());
    }

    #[test]
    fn diagnoses_an_unterminated_simple_xml_tag_at_eof() {
        let source = "<item";
        let (_, diagnostics) = scan(source);

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(xml_issue(&diagnostics[0]), &XmlIssue::UnterminatedTag);
        assert_eq!(
            diagnostics[0].span(),
            TextRange::new(source.len() as u32, source.len() as u32).expect("valid range")
        );
    }

    #[test]
    fn diagnoses_an_unterminated_xml_closing_tag_at_eof() {
        let source = "<item></item";
        let (_, diagnostics) = scan(source);

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(xml_issue(&diagnostics[0]), &XmlIssue::UnterminatedTag);
        assert_eq!(
            diagnostics[0].span(),
            TextRange::new(source.len() as u32, source.len() as u32).expect("valid range")
        );
    }

    #[test]
    fn diagnoses_an_unterminated_xml_closing_tag_without_a_name_at_eof() {
        let source = "<item></";
        let (_, diagnostics) = scan(source);

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(xml_issue(&diagnostics[0]), &XmlIssue::UnterminatedTag);
        assert_eq!(
            diagnostics[0].span(),
            TextRange::new(source.len() as u32, source.len() as u32).expect("valid range")
        );
    }

    #[test]
    fn diagnoses_an_unterminated_xml_attribute_expression_at_eof() {
        let source = "<item enabled={flag";
        let (_, diagnostics) = scan(source);

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            xml_issue(&diagnostics[0]),
            &XmlIssue::AttributeExpressionMustBeClosed
        );
        assert_eq!(
            diagnostics[0].span(),
            TextRange::new(source.len() as u32, source.len() as u32).expect("valid range")
        );
    }

    #[test]
    fn diagnoses_an_unterminated_nested_xml_attribute_expression_at_eof() {
        let source = "<item enabled={flag {nested}";
        let (_, diagnostics) = scan(source);

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            xml_issue(&diagnostics[0]),
            &XmlIssue::AttributeExpressionMustBeClosed
        );
        assert_eq!(
            diagnostics[0].span(),
            TextRange::new(source.len() as u32, source.len() as u32).expect("valid range")
        );
    }

    #[test]
    fn diagnoses_an_unterminated_empty_xml_element_at_eof() {
        let source = "<item>";
        let (_, diagnostics) = scan(source);

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(xml_issue(&diagnostics[0]), &XmlIssue::UnterminatedTag);
        assert_eq!(
            diagnostics[0].span(),
            TextRange::new(source.len() as u32, source.len() as u32).expect("valid range")
        );
    }

    #[test]
    fn diagnoses_an_unterminated_xml_element_with_text_at_eof() {
        let source = "<item>text";
        let (_, diagnostics) = scan(source);

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(xml_issue(&diagnostics[0]), &XmlIssue::UnterminatedTag);
        assert_eq!(
            diagnostics[0].span(),
            TextRange::new(source.len() as u32, source.len() as u32).expect("valid range")
        );
    }

    #[test]
    fn diagnoses_an_unterminated_nested_xml_element_at_eof() {
        let source = "<root><child/>";
        let (_, diagnostics) = scan(source);

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(xml_issue(&diagnostics[0]), &XmlIssue::UnterminatedTag);
        assert_eq!(
            diagnostics[0].span(),
            TextRange::new(source.len() as u32, source.len() as u32).expect("valid range")
        );
    }

    #[test]
    fn keeps_comparison_operators_inside_xml_expressions() {
        let (items, diagnostics) = scan("<root>{a < b}</root>");
        let kinds: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token.kind),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            kinds,
            vec![
                RawTokenKind::XmlStart,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Punctuation(Punctuation::LeftBrace),
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Identifier,
                RawTokenKind::Punctuation(Punctuation::RightBrace),
                RawTokenKind::Operator,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Eof,
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn recognizes_nested_xml_inside_an_xml_expression() {
        let (items, diagnostics) = scan("<root>{<inner/>}</root>");
        let kinds: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token.kind),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            kinds,
            vec![
                RawTokenKind::XmlStart,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Punctuation(Punctuation::LeftBrace),
                RawTokenKind::XmlStart,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Punctuation(Punctuation::RightBrace),
                RawTokenKind::Operator,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Eof,
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn diagnoses_an_unterminated_xml_comment_at_eof() {
        let source = "<root><!--";
        let (_, diagnostics) = scan(source);

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(xml_issue(&diagnostics[0]), &XmlIssue::UnterminatedComment);
        assert_eq!(
            diagnostics[0].span(),
            TextRange::new(source.len() as u32, source.len() as u32).expect("valid range")
        );
    }

    #[test]
    fn diagnoses_an_unterminated_xml_cdata_section_at_eof() {
        let source = "<root><![CDATA[text";
        let (_, diagnostics) = scan(source);

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(xml_issue(&diagnostics[0]), &XmlIssue::UnterminatedCdata);
        assert_eq!(
            diagnostics[0].span(),
            TextRange::new(source.len() as u32, source.len() as u32).expect("valid range")
        );
    }

    #[test]
    fn diagnoses_malformed_cdata_and_recovers_at_the_following_xml_literal() {
        let source = "<root><![CDATA[text]]x></root>\n<ok/>";
        let (items, diagnostics) = scan(source);
        let tokens: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token),
                RawItem::Trivia(_) => None,
            })
            .collect();
        let malformed_end = source.find("></").expect("malformed CDATA close") as u32;

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(xml_issue(&diagnostics[0]), &XmlIssue::UnterminatedCdata);
        assert_eq!(
            diagnostics[0].span(),
            TextRange::new(malformed_end, malformed_end + 3).expect("valid range")
        );
        assert_eq!(
            tokens.iter().map(|token| token.kind).collect::<Vec<_>>(),
            vec![
                RawTokenKind::XmlStart,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Punctuation(Punctuation::LeftBracket),
                RawTokenKind::Identifier,
                RawTokenKind::Punctuation(Punctuation::LeftBracket),
                RawTokenKind::Identifier,
                RawTokenKind::Punctuation(Punctuation::RightBracket),
                RawTokenKind::Punctuation(Punctuation::RightBracket),
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::XmlStart,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Eof,
            ]
        );
        assert_eq!(
            tokens[13].span.start(),
            source.find("<ok/>").expect("following XML literal") as u32
        );
    }

    #[test]
    fn diagnoses_an_invalid_xml_comment_and_recovers_at_the_following_xml_literal() {
        let source = "<root><!-- bad -- text --></root>\n<ok/>";
        let (items, diagnostics) = scan(source);
        let tokens: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            xml_issue(&diagnostics[0]),
            &XmlIssue::InvalidCommentDoubleHyphen
        );
        assert_eq!(
            tokens
                .iter()
                .filter(|token| token.kind == RawTokenKind::XmlStart)
                .map(|token| token.span.start())
                .collect::<Vec<_>>(),
            vec![
                0,
                source.find("<ok/>").expect("following XML literal") as u32
            ]
        );
    }

    #[test]
    fn diagnoses_an_unterminated_xml_expression_at_eof() {
        let source = "<root>{flag";
        let (_, diagnostics) = scan(source);

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            xml_issue(&diagnostics[0]),
            &XmlIssue::UnterminatedExpression
        );
        assert_eq!(
            diagnostics[0].span(),
            TextRange::new(source.len() as u32, source.len() as u32).expect("valid range")
        );
    }

    #[test]
    fn emits_xml_attribute_tokens_with_exact_spans() {
        let source = r#"<item id="x" enabled={flag}>text</item>"#;
        let (items, diagnostics) = scan(source);
        let tokens: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            tokens.iter().map(|token| token.kind).collect::<Vec<_>>(),
            vec![
                RawTokenKind::XmlStart,
                RawTokenKind::Identifier,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::StringLiteral,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Punctuation(Punctuation::LeftBrace),
                RawTokenKind::Identifier,
                RawTokenKind::Punctuation(Punctuation::RightBrace),
                RawTokenKind::Operator,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Eof,
            ]
        );
        assert_eq!(
            tokens
                .iter()
                .map(|token| &source[token.span.start() as usize..token.span.end() as usize])
                .collect::<Vec<_>>(),
            vec![
                "<", "item", "id", "=", "\"x\"", "enabled", "=", "{", "flag", "}", ">", "text",
                "</", "item", ">", ""
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn accepts_a_quoted_xml_attribute_value() {
        let (_, diagnostics) = scan(r#"<item id="x"/>"#);

        assert!(diagnostics.is_empty());
    }

    #[test]
    fn accepts_an_expression_xml_attribute_value() {
        let (_, diagnostics) = scan("<item enabled={flag}/>");

        assert!(diagnostics.is_empty());
    }

    #[test]
    fn accepts_multiple_xml_attributes() {
        let (_, diagnostics) = scan(r#"<item id="x" enabled={flag}/>"#);

        assert!(diagnostics.is_empty());
    }

    #[test]
    fn diagnoses_an_xml_attribute_without_equals() {
        let (_, diagnostics) = scan("<item id/>");

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            xml_issue(&diagnostics[0]),
            &XmlIssue::AttributeNameMustBeFollowedByEquals
        );
    }

    #[test]
    fn diagnoses_an_xml_attribute_without_a_value() {
        let (_, diagnostics) = scan("<item id=/>");

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            xml_issue(&diagnostics[0]),
            &XmlIssue::AttributeValueExpectedAfterEquals
        );
    }

    #[test]
    fn diagnoses_an_unexpected_equals_in_an_xml_attribute_list() {
        let source = "<item =/>";
        let (_, diagnostics) = scan(source);

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            xml_issue(&diagnostics[0]),
            &XmlIssue::UnexpectedAttributeEquals
        );
        assert_eq!(diagnostics[0].span(), TextRange::new(6, 9).unwrap());
        assert_eq!(diagnostics[0].severity(), DiagnosticSeverity::Error);
    }

    #[test]
    fn diagnoses_a_missing_xml_attribute_equals_at_eof() {
        let (_, diagnostics) = scan("<item id");

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            xml_issue(&diagnostics[0]),
            &XmlIssue::AttributeNameMustBeFollowedByEquals
        );
    }

    #[test]
    fn diagnoses_a_missing_xml_attribute_value_at_eof() {
        let (_, diagnostics) = scan("<item id=");

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            xml_issue(&diagnostics[0]),
            &XmlIssue::AttributeValueExpectedAfterEquals
        );
    }

    #[test]
    fn diagnoses_an_unexpected_xml_attribute_value() {
        let (_, diagnostics) = scan(r#"<item "x"/>"#);

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            xml_issue(&diagnostics[0]),
            &XmlIssue::AttributeValueMustFollowEquals
        );
    }

    #[test]
    fn diagnoses_an_xml_attribute_without_a_name() {
        let (_, diagnostics) = scan("<item 123/>");

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(xml_issue(&diagnostics[0]), &XmlIssue::AttributeNameExpected);
        assert_eq!(
            diagnostics[0].span(),
            TextRange::new(6, 9).expect("valid range")
        );
    }

    #[test]
    fn diagnoses_an_xml_attribute_expression_without_a_name() {
        let (_, diagnostics) = scan("<item {flag}/>");

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(xml_issue(&diagnostics[0]), &XmlIssue::AttributeNameExpected);
        assert_eq!(
            diagnostics[0].span(),
            TextRange::new(6, 7).expect("valid range")
        );
    }

    #[test]
    fn diagnoses_an_unexpected_operator_in_an_xml_attribute_list() {
        let (_, diagnostics) = scan("<item @ />");

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(xml_issue(&diagnostics[0]), &XmlIssue::AttributeNameExpected);
        assert_eq!(
            diagnostics[0].span(),
            TextRange::new(6, 7).expect("valid range")
        );
    }

    #[test]
    fn emits_xml_comment_tokens_with_exact_spans() {
        let source = "<root><!-- comment --><x></x></root>";
        let (items, diagnostics) = scan(source);
        let tokens: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            tokens.iter().map(|token| token.kind).collect::<Vec<_>>(),
            vec![
                RawTokenKind::XmlStart,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Eof,
            ]
        );
        assert_eq!(
            tokens
                .iter()
                .map(|token| &source[token.span.start() as usize..token.span.end() as usize])
                .collect::<Vec<_>>(),
            vec![
                "<", "root", "><!--", "comment", "--><", "x", "></", "x", "></", "root", ">", ""
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn emits_xml_cdata_tokens_with_exact_spans() {
        let source = "<root><![CDATA[text]]></root>";
        let (items, diagnostics) = scan(source);
        let tokens: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            tokens.iter().map(|token| token.kind).collect::<Vec<_>>(),
            vec![
                RawTokenKind::XmlStart,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Punctuation(Punctuation::LeftBracket),
                RawTokenKind::Identifier,
                RawTokenKind::Punctuation(Punctuation::LeftBracket),
                RawTokenKind::Identifier,
                RawTokenKind::Punctuation(Punctuation::RightBracket),
                RawTokenKind::Punctuation(Punctuation::RightBracket),
                RawTokenKind::Operator,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Eof,
            ]
        );
        assert_eq!(
            tokens
                .iter()
                .map(|token| &source[token.span.start() as usize..token.span.end() as usize])
                .collect::<Vec<_>>(),
            vec![
                "<", "root", "><!", "[", "CDATA", "[", "text", "]", "]", "></", "root", ">", ""
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn diagnoses_an_invalid_double_hyphen_inside_an_xml_comment() {
        let source = "<root><!-- bad -- text --></root>";
        let (_, diagnostics) = scan(source);
        let invalid_start = 10 + source[10..].find("--").expect("invalid sequence");

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            xml_issue(&diagnostics[0]),
            &XmlIssue::InvalidCommentDoubleHyphen
        );
        assert_eq!(
            diagnostics[0].span(),
            TextRange::new(invalid_start as u32, (invalid_start + 2) as u32).expect("valid range")
        );
    }

    #[test]
    fn keeps_spaced_less_than_as_an_operator() {
        let (items, diagnostics) = scan("a < b");
        let kinds: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token.kind),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            kinds,
            vec![
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Identifier,
                RawTokenKind::Eof,
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn preserves_xml_greedy_tag_operator_boundaries() {
        let (items, diagnostics) = scan("<tag></tag>");
        let tokens: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            tokens.iter().map(|token| token.kind).collect::<Vec<_>>(),
            vec![
                RawTokenKind::XmlStart,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Eof,
            ]
        );
        assert_eq!(
            tokens
                .iter()
                .map(|token| token.span)
                .map(|span| &"<tag></tag>"[span.start() as usize..span.end() as usize])
                .collect::<Vec<_>>(),
            vec!["<", "tag", "></", "tag", ">", ""]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn preserves_xml_self_closing_and_closing_tag_operators() {
        let (items, diagnostics) = scan("<root><child/></root>");
        let tokens: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            tokens.iter().map(|token| token.kind).collect::<Vec<_>>(),
            vec![
                RawTokenKind::XmlStart,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Eof,
            ]
        );
        assert_eq!(
            tokens
                .iter()
                .map(|token| token.span)
                .map(|span| &"<root><child/></root>"[span.start() as usize..span.end() as usize])
                .collect::<Vec<_>>(),
            vec!["<", "root", "><", "child", "/></", "root", ">", ""]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn diagnoses_empty_invalid_and_unterminated_character_literals() {
        let (items, diagnostics) = scan("'' '\\q' '");
        let error_count = items
            .iter()
            .filter(|item| {
                matches!(
                    item,
                    RawItem::Token(RawToken {
                        kind: RawTokenKind::Error,
                        ..
                    })
                )
            })
            .count();

        assert_eq!(error_count, 3);
        assert_eq!(diagnostics.len(), 3);
        assert_eq!(
            diagnostics
                .iter()
                .map(|diagnostic| diagnostic.issue())
                .collect::<Vec<_>>(),
            vec![
                &LexerIssue::Literal(LiteralIssue::EmptyCharacter),
                &LexerIssue::Escape(EscapeIssue::InvalidEscapeCharacter { character: 'q' }),
                &LexerIssue::Literal(LiteralIssue::UnterminatedCharacter),
            ]
        );
    }

    #[test]
    fn rejects_a_supplementary_codepoint_in_a_character_literal() {
        let source = "'𐐀'";
        let (items, diagnostics) = scan(source);

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::Error, 0, source.len() as u32),
                token(RawTokenKind::Eof, source.len() as u32, source.len() as u32),
            ]
        );
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            diagnostics[0].issue(),
            &LexerIssue::Literal(LiteralIssue::CharacterOutsideUtf16CodeUnit { character: '𐐀' })
        );
    }

    #[test]
    fn leaves_a_trailing_quote_after_an_identifier_with_digits_or_marks() {
        for source in ["'x1'", "'a\u{301}'"] {
            let end = source.len() as u32;
            let (items, diagnostics) = scan(source);
            assert_eq!(
                items,
                [
                    token(RawTokenKind::QuoteId, 0, end - 1),
                    token(RawTokenKind::Error, end - 1, end),
                    token(RawTokenKind::Eof, end, end),
                ]
            );
            assert_eq!(diagnostics.len(), 1);
            assert_eq!(
                diagnostics[0].issue(),
                &LexerIssue::Literal(LiteralIssue::UnterminatedCharacter)
            );
            assert_eq!(diagnostics[0].span(), TextRange::new(end - 1, end).unwrap());
        }
    }

    #[test]
    fn recognizes_ordinary_and_multiline_strings() {
        let (items, diagnostics) = scan("\"hello\\nworld\" \"\"\"hello\nworld\"\"\"");
        let kinds: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token.kind),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            kinds,
            vec![
                RawTokenKind::StringLiteral,
                RawTokenKind::StringLiteral,
                RawTokenKind::Eof,
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn keeps_multiline_string_backslashes_raw() {
        let (items, diagnostics) = scan("\"\"\"\\n\"\"\"");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::StringLiteral, 0, 8),
                token(RawTokenKind::Eof, 8, 8),
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn accepts_quotes_before_a_multiline_string_terminator() {
        let source = "\"\"\"text\"\"\"\"";
        let (items, diagnostics) = scan(source);

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::StringLiteral, 0, source.len() as u32),
                token(RawTokenKind::Eof, source.len() as u32, source.len() as u32),
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn accepts_quotes_before_an_interpolated_string_terminator() {
        let source = "s\"\"\"text $value\"\"\"\"";
        let (items, diagnostics) = scan(source);
        let kinds: Vec<_> = items
            .iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token.kind),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            kinds,
            vec![
                RawTokenKind::InterpolationId,
                RawTokenKind::StringPart,
                RawTokenKind::Identifier,
                RawTokenKind::StringPart,
                RawTokenKind::Eof,
            ]
        );
        assert_eq!(
            items.last(),
            Some(&token(
                RawTokenKind::Eof,
                source.len() as u32,
                source.len() as u32
            ))
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn diagnoses_invalid_escapes_and_unclosed_strings() {
        let (items, diagnostics) = scan("\"bad\\q\" \"unclosed\nnext");
        let error_count = items
            .iter()
            .filter(|item| {
                matches!(
                    item,
                    RawItem::Token(RawToken {
                        kind: RawTokenKind::Error,
                        ..
                    })
                )
            })
            .count();

        assert_eq!(error_count, 1);
        assert_eq!(diagnostics.len(), 2);
        assert_eq!(
            diagnostics
                .iter()
                .map(|diagnostic| diagnostic.issue())
                .collect::<Vec<_>>(),
            vec![
                &LexerIssue::Escape(EscapeIssue::InvalidEscapeCharacter { character: 'q' }),
                &LexerIssue::Literal(LiteralIssue::UnclosedString { multiline: false }),
            ]
        );
        assert_eq!(
            diagnostics
                .iter()
                .map(|diagnostic| diagnostic.severity())
                .collect::<Vec<_>>(),
            vec![DiagnosticSeverity::Error; 2]
        );
    }

    #[test]
    fn reports_an_incomplete_unicode_escape_without_losing_the_string() {
        let source = r#""\u12""#;
        let (items, diagnostics) = scan(source);

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::StringLiteral, 0, source.len() as u32),
                token(RawTokenKind::Eof, source.len() as u32, source.len() as u32),
            ]
        );
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            diagnostics[0].issue(),
            &LexerIssue::Escape(EscapeIssue::InvalidUnicodeEscapeCharacter { character: '"' })
        );
        assert_eq!(diagnostics[0].span(), TextRange::new(0, 5).unwrap());
        assert_eq!(diagnostics[0].severity(), DiagnosticSeverity::Error);
    }

    #[test]
    fn reports_incomplete_unicode_escape_at_eof_before_string_recovery() {
        let source = "\"\\u12";
        let (items, diagnostics) = scan(source);

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::Error, 0, source.len() as u32),
                token(RawTokenKind::Eof, source.len() as u32, source.len() as u32),
            ]
        );
        assert_eq!(diagnostics.len(), 2);
        assert_eq!(
            diagnostics
                .iter()
                .map(|diagnostic| diagnostic.issue())
                .collect::<Vec<_>>(),
            vec![
                &LexerIssue::Escape(EscapeIssue::IncompleteUnicodeEscape),
                &LexerIssue::Literal(LiteralIssue::UnclosedString { multiline: false }),
            ]
        );
        assert_eq!(
            diagnostics
                .iter()
                .map(|diagnostic| diagnostic.span())
                .collect::<Vec<_>>(),
            vec![
                TextRange::new(0, source.len() as u32).unwrap(),
                TextRange::new(0, source.len() as u32).unwrap(),
            ]
        );
    }

    #[test]
    fn reports_a_trailing_backslash_as_unterminated_before_string_recovery() {
        let source = "\"tail\\";
        let (items, diagnostics) = scan(source);

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::Error, 0, source.len() as u32),
                token(RawTokenKind::Eof, source.len() as u32, source.len() as u32),
            ]
        );
        assert_eq!(diagnostics.len(), 2);
        assert_eq!(
            diagnostics
                .iter()
                .map(|diagnostic| diagnostic.issue())
                .collect::<Vec<_>>(),
            vec![
                &LexerIssue::Escape(EscapeIssue::UnterminatedEscape),
                &LexerIssue::Literal(LiteralIssue::UnclosedString { multiline: false }),
            ]
        );
    }

    #[test]
    fn recovers_a_backslash_before_a_line_break_inside_a_string() {
        let source = "\"left\\\nright\"";
        let (items, diagnostics) = scan(source);

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::StringLiteral, 0, source.len() as u32),
                token(RawTokenKind::Eof, source.len() as u32, source.len() as u32),
            ]
        );
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            diagnostics[0].issue(),
            &LexerIssue::Escape(EscapeIssue::InvalidEscapeCharacter { character: '\n' })
        );
    }

    #[test]
    fn recovers_an_octal_character_escape_as_a_literal_with_a_diagnostic() {
        let (items, diagnostics) = scan(r#"'\101'"#);

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::CharLiteral, 0, 6),
                token(RawTokenKind::Eof, 6, 6),
            ]
        );
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            diagnostics[0].issue(),
            &LexerIssue::Escape(EscapeIssue::UnsupportedOctalEscape {
                digits: "101".to_owned(),
            })
        );
        assert_eq!(diagnostics[0].span(), TextRange::new(0, 5).unwrap());
        assert_eq!(diagnostics[0].severity(), DiagnosticSeverity::Error);
    }

    #[test]
    fn recovers_an_octal_string_escape_as_a_literal_with_a_diagnostic() {
        let (items, diagnostics) = scan(r#""\101""#);

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::StringLiteral, 0, 6),
                token(RawTokenKind::Eof, 6, 6),
            ]
        );
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            diagnostics[0].issue(),
            &LexerIssue::Escape(EscapeIssue::UnsupportedOctalEscape {
                digits: "101".to_owned(),
            })
        );
        assert_eq!(diagnostics[0].span(), TextRange::new(0, 5).unwrap());
        assert_eq!(diagnostics[0].severity(), DiagnosticSeverity::Error);
    }

    #[test]
    fn recognizes_simple_interpolation_and_preserves_part_spans() {
        let (items, diagnostics) = scan("s\"hello $name!\"");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::InterpolationId, 0, 1),
                token(RawTokenKind::StringPart, 1, 9),
                token(RawTokenKind::Identifier, 9, 13),
                token(RawTokenKind::StringPart, 13, 15),
                token(RawTokenKind::Eof, 15, 15),
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn raw_interpolator_accepts_regex_backslashes_as_string_content() {
        let source = r#"raw"([^=]+)=(.+)" raw"E?(\d+)""#;
        let (items, diagnostics) = scan(source);
        let kinds: Vec<_> = items
            .iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token.kind),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            kinds,
            vec![
                RawTokenKind::InterpolationId,
                RawTokenKind::StringPart,
                RawTokenKind::InterpolationId,
                RawTokenKind::StringPart,
                RawTokenKind::Eof,
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn interpolated_backslashes_preserve_delimiters_and_custom_content() {
        for (source, prefix_end) in [
            (r#"raw"say \"hi\"""#, 3),
            (r#"re"\d+""#, 2),
            (r#"s"tail\\""#, 1),
        ] {
            let (items, diagnostics) = scan(source);
            let end = source.len() as u32;
            assert_eq!(
                items,
                [
                    token(RawTokenKind::InterpolationId, 0, prefix_end),
                    token(RawTokenKind::StringPart, prefix_end, end),
                    token(RawTokenKind::Eof, end, end),
                ]
            );
            assert!(diagnostics.is_empty());
        }
    }

    #[test]
    fn recognizes_braced_interpolation_expressions() {
        let (items, diagnostics) = scan("s\"${foo + bar}\"");
        let kinds: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token.kind),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            kinds,
            vec![
                RawTokenKind::InterpolationId,
                RawTokenKind::StringPart,
                RawTokenKind::Punctuation(Punctuation::LeftBrace),
                RawTokenKind::Identifier,
                RawTokenKind::Operator,
                RawTokenKind::Identifier,
                RawTokenKind::Punctuation(Punctuation::RightBrace),
                RawTokenKind::StringPart,
                RawTokenKind::Eof,
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn keeps_braced_interpolation_spans_non_overlapping() {
        let source = "s\"${foo}\"";
        let (items, diagnostics) = scan(source);

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::InterpolationId, 0, 1),
                token(RawTokenKind::StringPart, 1, 3),
                token(RawTokenKind::Punctuation(Punctuation::LeftBrace), 3, 4),
                token(RawTokenKind::Identifier, 4, 7),
                token(RawTokenKind::Punctuation(Punctuation::RightBrace), 7, 8),
                token(RawTokenKind::StringPart, 8, 9),
                token(RawTokenKind::Eof, 9, 9),
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn treats_double_dollar_as_string_content() {
        let (items, diagnostics) = scan("s\"$$$x\"");
        let kinds: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token.kind),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            kinds,
            vec![
                RawTokenKind::InterpolationId,
                RawTokenKind::StringPart,
                RawTokenKind::Identifier,
                RawTokenKind::StringPart,
                RawTokenKind::Eof,
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn keeps_an_escaped_dollar_without_a_splice_as_string_content() {
        let (items, diagnostics) = scan("s\"cost $$5\"");
        let kinds: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token.kind),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            kinds,
            vec![
                RawTokenKind::InterpolationId,
                RawTokenKind::StringPart,
                RawTokenKind::Eof,
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn keeps_an_underscore_simple_splice_as_one_identifier() {
        let (items, diagnostics) = scan("s\"$_value\"");
        let kinds: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token.kind),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            kinds,
            vec![
                RawTokenKind::InterpolationId,
                RawTokenKind::StringPart,
                RawTokenKind::Identifier,
                RawTokenKind::StringPart,
                RawTokenKind::Eof,
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn keeps_a_unicode_simple_splice_as_one_identifier() {
        let (items, diagnostics) = scan("s\"$λ\"");
        let kinds: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token.kind),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            kinds,
            vec![
                RawTokenKind::InterpolationId,
                RawTokenKind::StringPart,
                RawTokenKind::Identifier,
                RawTokenKind::StringPart,
                RawTokenKind::Eof,
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn preserves_multiline_interpolation_parts_around_simple_and_braced_splices() {
        let source = "s\"\"\"first\n$name\n${value}\nlast\"\"\"";
        let (items, diagnostics) = scan(source);
        let kinds: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token.kind),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            kinds,
            vec![
                RawTokenKind::InterpolationId,
                RawTokenKind::StringPart,
                RawTokenKind::Identifier,
                RawTokenKind::StringPart,
                RawTokenKind::Punctuation(Punctuation::LeftBrace),
                RawTokenKind::Identifier,
                RawTokenKind::Punctuation(Punctuation::RightBrace),
                RawTokenKind::StringPart,
                RawTokenKind::Eof,
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn classifies_keywords_in_simple_splices_but_keeps_end_as_a_name() {
        let (items, diagnostics) = scan(r#"s"$if$this$end""#);
        assert_eq!(
            items[2],
            token(RawTokenKind::Keyword(HardKeyword::If), 3, 5)
        );
        assert_eq!(
            items[4],
            token(RawTokenKind::Keyword(HardKeyword::This), 6, 10)
        );
        assert_eq!(items[6], token(RawTokenKind::Identifier, 11, 14));
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn preserves_later_splices_after_an_invalid_dollar() {
        let (items, diagnostics) = scan(r#"s"$! $x""#);
        assert_eq!(
            items,
            vec![
                token(RawTokenKind::InterpolationId, 0, 1),
                token(RawTokenKind::StringPart, 1, 6),
                token(RawTokenKind::Identifier, 6, 7),
                token(RawTokenKind::StringPart, 7, 8),
                token(RawTokenKind::Eof, 8, 8),
            ]
        );
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            diagnostics[0].issue(),
            &LexerIssue::Interpolation(InterpolationIssue::InvalidSplice {
                following_character: Some('!'),
            })
        );
        assert_eq!(diagnostics[0].span(), TextRange::new(1, 3).unwrap());
    }

    #[test]
    fn recovers_an_invalid_splice_as_a_string_literal_when_whitespace_follows() {
        let (items, diagnostics) = scan("s\"$ name\"");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::InterpolationId, 0, 1),
                token(RawTokenKind::StringLiteral, 1, 9),
                token(RawTokenKind::Eof, 9, 9),
            ]
        );
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            diagnostics[0].issue(),
            &LexerIssue::Interpolation(InterpolationIssue::InvalidSplice {
                following_character: Some(' '),
            })
        );
        assert_eq!(diagnostics[0].span(), TextRange::new(1, 3).unwrap());
        assert_eq!(diagnostics[0].severity(), DiagnosticSeverity::Error);
    }

    #[test]
    fn recovers_an_invalid_splice_as_a_string_literal_when_a_digit_follows() {
        let (items, diagnostics) = scan("s\"$1\"");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::InterpolationId, 0, 1),
                token(RawTokenKind::StringLiteral, 1, 5),
                token(RawTokenKind::Eof, 5, 5),
            ]
        );
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            diagnostics[0].issue(),
            &LexerIssue::Interpolation(InterpolationIssue::InvalidSplice {
                following_character: Some('1'),
            })
        );
        assert_eq!(diagnostics[0].span(), TextRange::new(1, 3).unwrap());
        assert_eq!(diagnostics[0].severity(), DiagnosticSeverity::Error);
    }

    #[test]
    fn recovers_an_unclosed_simple_splice_at_eof() {
        let (items, diagnostics) = scan("s\"$\"");

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::InterpolationId, 0, 1),
                token(RawTokenKind::Error, 1, 4),
                token(RawTokenKind::Eof, 4, 4),
            ]
        );
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            diagnostics[0].issue(),
            &LexerIssue::Interpolation(InterpolationIssue::UnclosedString { multiline: false })
        );
        assert_eq!(diagnostics[0].span(), TextRange::new(1, 4).unwrap());
        assert_eq!(diagnostics[0].severity(), DiagnosticSeverity::Error);
    }

    #[test]
    fn supports_arbitrary_and_multiline_interpolator_names() {
        let (items, diagnostics) = scan("foo\"$x\" s\"\"\"$y\"\"\"");
        let interpolators = items
            .iter()
            .filter(|item| {
                matches!(
                    item,
                    RawItem::Token(RawToken {
                        kind: RawTokenKind::InterpolationId,
                        ..
                    })
                )
            })
            .count();

        assert_eq!(interpolators, 2);
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn supports_nested_interpolation_inside_a_braced_expression() {
        let (items, diagnostics) = scan("s\"${s\"$x\"}\"");
        let interpolation_count = items
            .iter()
            .filter(|item| {
                matches!(
                    item,
                    RawItem::Token(RawToken {
                        kind: RawTokenKind::InterpolationId,
                        ..
                    })
                )
            })
            .count();

        assert_eq!(interpolation_count, 2);
        assert!(items.iter().any(|item| {
            matches!(
                item,
                RawItem::Token(RawToken {
                    kind: RawTokenKind::Punctuation(Punctuation::RightBrace),
                    ..
                })
            )
        }));
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn separates_adjacent_simple_and_braced_interpolation_splices() {
        let source = "s\"$name${if description.isEmpty then \"\" else s\" :\\n\\t${description.replace(\"\\n\", \"\\n\\t\")}\"}\"";
        let (items, diagnostics) = scan(source);
        let interpolation_count = items
            .iter()
            .filter(|item| {
                matches!(
                    item,
                    RawItem::Token(RawToken {
                        kind: RawTokenKind::InterpolationId,
                        ..
                    })
                )
            })
            .count();

        assert_eq!(interpolation_count, 2);
        assert!(items.iter().any(|item| {
            matches!(
                item,
                RawItem::Token(RawToken {
                    kind: RawTokenKind::Punctuation(Punctuation::RightBrace),
                    ..
                })
            )
        }));
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn does_not_start_interpolation_after_whitespace() {
        let (items, diagnostics) = scan("s \"text\"");
        let kinds: Vec<_> = items
            .into_iter()
            .filter_map(|item| match item {
                RawItem::Token(token) => Some(token.kind),
                RawItem::Trivia(_) => None,
            })
            .collect();

        assert_eq!(
            kinds,
            vec![
                RawTokenKind::Identifier,
                RawTokenKind::StringLiteral,
                RawTokenKind::Eof,
            ]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn recovers_from_an_unclosed_interpolation_expression() {
        let (items, diagnostics) = scan("s\"${foo\"");

        assert!(items.iter().any(|item| {
            matches!(
                item,
                RawItem::Token(RawToken {
                    kind: RawTokenKind::Error,
                    ..
                })
            )
        }));
        assert!(!diagnostics.is_empty());
    }

    #[test]
    fn keeps_unclosed_interpolation_recovery_after_expression_tokens_non_overlapping() {
        let source = "s\"${foo";
        let (items, diagnostics) = scan(source);

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::InterpolationId, 0, 1),
                token(RawTokenKind::StringPart, 1, 3),
                token(RawTokenKind::Punctuation(Punctuation::LeftBrace), 3, 4),
                token(RawTokenKind::Identifier, 4, 7),
                token(RawTokenKind::Error, 7, 7),
                token(RawTokenKind::Eof, 7, 7),
            ]
        );
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].span(), TextRange::new(7, 7).unwrap());
        assert_eq!(
            diagnostics[0].issue(),
            &LexerIssue::Interpolation(InterpolationIssue::UnterminatedExpression)
        );
    }

    #[test]
    fn stops_after_an_eof_consuming_error_inside_interpolation() {
        let source = "s\"${`foo";
        let (items, diagnostics) = scan(source);

        assert_eq!(
            items,
            vec![
                token(RawTokenKind::InterpolationId, 0, 1),
                token(RawTokenKind::StringPart, 1, 3),
                token(RawTokenKind::Punctuation(Punctuation::LeftBrace), 3, 4),
                token(RawTokenKind::Error, 4, 8),
                token(RawTokenKind::Eof, 8, 8),
            ]
        );
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            diagnostics[0].issue(),
            &LexerIssue::UnterminatedBackquotedIdentifier
        );
    }

    #[test]
    fn raw_lexer_preserves_contiguous_spans_for_short_ascii_inputs() {
        let alphabet = [
            ' ', '\t', '\n', '\r', 'a', '1', '\'', '"', '$', '{', '}', '/', '*',
        ];
        let mut input = String::new();
        let mut visited = 0;

        visit_short_ascii_inputs(&alphabet, &mut input, 3, &mut |source| {
            visited += 1;

            let (items, _) = scan(source);
            let mut offset = 0;
            for item in items {
                let span = match item {
                    RawItem::Token(token) => token.span,
                    RawItem::Trivia(trivia) => trivia.span,
                };
                assert_eq!(span.start(), offset, "raw span gap for {source:?}");
                offset = span.end();
            }
            assert_eq!(offset, source.len() as u32, "raw span gap for {source:?}");
        });

        let alphabet_size = alphabet.len();
        assert_eq!(
            visited,
            1 + alphabet_size + alphabet_size.pow(2) + alphabet_size.pow(3)
        );
    }

    #[test]
    fn contextual_scanner_reaches_eof_for_short_ascii_inputs() {
        let alphabet = [
            ' ', '\t', '\n', '\r', 'a', '1', '\'', '"', '$', '{', '}', '/', '*',
        ];
        let mut input = String::new();
        let mut visited = 0;

        visit_short_ascii_inputs(&alphabet, &mut input, 3, &mut |source| {
            visited += 1;

            let scanner = crate::ContextualScanner::new(source)
                .unwrap_or_else(|error| panic!("scanner rejected {source:?}: {error}"));
            assert_eq!(
                scanner.tokens().last().map(|token| token.kind),
                Some(TokenKind::Eof),
                "scanner did not reach EOF for {source:?}"
            );
        });

        let alphabet_size = alphabet.len();
        assert_eq!(
            visited,
            1 + alphabet_size + alphabet_size.pow(2) + alphabet_size.pow(3)
        );
    }

    #[test]
    fn contextual_scanner_keeps_token_spans_within_source_for_short_ascii_inputs() {
        let alphabet = [
            ' ', '\t', '\n', '\r', 'a', '1', '\'', '"', '$', '{', '}', '/', '*',
        ];
        let mut input = String::new();
        let mut visited = 0;

        visit_short_ascii_inputs(&alphabet, &mut input, 3, &mut |source| {
            visited += 1;
            let scanner = crate::ContextualScanner::new(source)
                .unwrap_or_else(|error| panic!("scanner rejected {source:?}: {error}"));

            for token in scanner.tokens() {
                assert!(
                    token.span.start() <= token.span.end(),
                    "invalid scanner span for {source:?}"
                );
                assert!(
                    token.span.end() <= source.len() as u32,
                    "scanner span exceeds source for {source:?}"
                );
            }
        });

        let alphabet_size = alphabet.len();
        assert_eq!(
            visited,
            1 + alphabet_size + alphabet_size.pow(2) + alphabet_size.pow(3)
        );
    }

    #[test]
    fn raw_lexer_preserves_contiguous_spans_for_short_unicode_inputs() {
        let alphabet = ['é', '𐐀', '\u{0301}', ' ', '\n', '\'', '"', '$', '{', '}'];
        let mut input = String::new();
        let mut visited = 0;

        visit_short_unicode_inputs(&alphabet, &mut input, 3, &mut |source| {
            visited += 1;

            let (items, _) = scan(source);
            let mut offset = 0;
            for item in items {
                let span = match item {
                    RawItem::Token(token) => token.span,
                    RawItem::Trivia(trivia) => trivia.span,
                };
                assert_eq!(span.start(), offset, "raw span gap for {source:?}");
                offset = span.end();
            }
            assert_eq!(offset, source.len() as u32, "raw span gap for {source:?}");
        });

        let alphabet_size = alphabet.len();
        assert_eq!(
            visited,
            1 + alphabet_size + alphabet_size.pow(2) + alphabet_size.pow(3)
        );
    }

    #[test]
    fn contextual_scanner_reaches_eof_for_short_unicode_inputs() {
        let alphabet = ['é', '𐐀', '\u{0301}', ' ', '\n', '\'', '"', '$', '{', '}'];
        let mut input = String::new();
        let mut visited = 0;

        visit_short_unicode_inputs(&alphabet, &mut input, 3, &mut |source| {
            visited += 1;

            let scanner = crate::ContextualScanner::new(source)
                .unwrap_or_else(|error| panic!("scanner rejected {source:?}: {error}"));
            assert_eq!(
                scanner.tokens().last().map(|token| token.kind),
                Some(TokenKind::Eof),
                "scanner did not reach EOF for {source:?}"
            );
        });

        let alphabet_size = alphabet.len();
        assert_eq!(
            visited,
            1 + alphabet_size + alphabet_size.pow(2) + alphabet_size.pow(3)
        );
    }

    #[test]
    fn contextual_scanner_keeps_token_spans_within_short_unicode_inputs() {
        let alphabet = ['é', '𐐀', '\u{0301}', ' ', '\n', '\'', '"', '$', '{', '}'];
        let mut input = String::new();
        let mut visited = 0;

        visit_short_unicode_inputs(&alphabet, &mut input, 3, &mut |source| {
            visited += 1;
            let scanner = crate::ContextualScanner::new(source)
                .unwrap_or_else(|error| panic!("scanner rejected {source:?}: {error}"));

            for token in scanner.tokens() {
                assert!(
                    token.span.start() <= token.span.end(),
                    "invalid scanner span for {source:?}"
                );
                assert!(
                    token.span.end() <= source.len() as u32,
                    "scanner span exceeds source for {source:?}"
                );
            }
        });

        let alphabet_size = alphabet.len();
        assert_eq!(
            visited,
            1 + alphabet_size + alphabet_size.pow(2) + alphabet_size.pow(3)
        );
    }

    #[test]
    fn raw_lexer_covers_seeded_mixed_inputs_without_gaps() {
        for_seeded_mixed_source(|case, source| {
            let mut lexer = RawLexer::new(source).expect("generated UTF-8 source is valid");
            let mut offset = 0;
            let mut reached_eof = false;
            let mut previous_item_debug = String::from("<start>");

            for step in 0..(source.len() * 4 + 32) {
                let Some(item) = lexer.next().expect("generated input must not fail") else {
                    reached_eof = true;
                    break;
                };
                let item_debug = format!("{item:?}");
                let span = match item {
                    RawItem::Token(token) => token.span,
                    RawItem::Trivia(trivia) => trivia.span,
                };
                assert_eq!(
                    span.start(),
                    offset,
                    "raw span gap for generated case {case}, step {step}, previous {previous_item_debug}, item {item_debug}, source {source:?}"
                );
                assert!(
                    span.end() <= source.len() as u32,
                    "raw span exceeds source for generated case {case}, source {source:?}"
                );
                offset = span.end();
                previous_item_debug = item_debug;
            }

            assert!(
                reached_eof,
                "raw lexer did not reach EOF for generated case {case}, source {source:?}"
            );
            assert_eq!(
                offset,
                source.len() as u32,
                "raw spans did not cover generated case {case}, source {source:?}"
            );
        });
    }

    #[test]
    fn contextual_scanner_reaches_eof_for_seeded_mixed_inputs() {
        for_seeded_mixed_source(|case, source| {
            let scanner = crate::ContextualScanner::new(source)
                .unwrap_or_else(|error| panic!("scanner rejected generated case {case}: {error}"));
            assert_eq!(
                scanner.tokens().last().map(|token| token.kind),
                Some(TokenKind::Eof),
                "scanner did not reach EOF for generated case {case}, source {source:?}"
            );
        });
    }

    #[test]
    fn contextual_scanner_keeps_seeded_mixed_spans_within_source() {
        for_seeded_mixed_source(|case, source| {
            let scanner = crate::ContextualScanner::new(source)
                .unwrap_or_else(|error| panic!("scanner rejected generated case {case}: {error}"));
            for token in scanner.tokens() {
                assert!(
                    token.span.start() <= token.span.end()
                        && token.span.end() <= source.len() as u32,
                    "scanner span exceeds source for generated case {case}, source {source:?}"
                );
            }
        });
    }

    #[test]
    fn recovers_truncated_interpolation_inputs_at_eof() {
        for source in ["s\"", "s\"$", "s\"${", "s\"${value", "s\"${value + other"] {
            assert_raw_recovery_is_bounded(source);
            let (items, diagnostics) = scan(source);
            assert_eq!(
                items.last().and_then(|item| match item {
                    RawItem::Token(token) => Some(token.kind),
                    RawItem::Trivia(_) => None,
                }),
                Some(RawTokenKind::Eof),
                "interpolation did not reach EOF for {source:?}"
            );
            assert!(
                !diagnostics.is_empty(),
                "truncated interpolation produced no diagnostic for {source:?}"
            );
        }
    }

    #[test]
    fn recovers_truncated_xml_inputs_at_eof() {
        for source in [
            "<root",
            "<root ",
            "<root attribute",
            "<root attribute=",
            "<root attribute=\"value",
            "<root>",
            "<root>text",
            "<root>{value",
            "<root><!--",
            "<root><![CDATA[text",
        ] {
            assert_scanner_recovery_is_bounded(source);
            let scanner = crate::ContextualScanner::new(source)
                .unwrap_or_else(|error| panic!("scanner rejected {source:?}: {error}"));
            assert_eq!(
                scanner.tokens().last().map(|token| token.kind),
                Some(TokenKind::Eof),
                "XML did not reach EOF for {source:?}"
            );
            assert!(
                !scanner.diagnostics().is_empty(),
                "truncated XML produced no diagnostic for {source:?}"
            );
        }
    }

    #[test]
    fn recovers_truncated_comments_and_literals_at_eof() {
        for source in ["/*", "/* outer /* inner", "`name", "\"hello", "\"\\", "'\\"] {
            assert_raw_recovery_is_bounded(source);
            let (items, diagnostics) = scan(source);
            assert_eq!(
                items.last().and_then(|item| match item {
                    RawItem::Token(token) => Some(token.kind),
                    RawItem::Trivia(_) => None,
                }),
                Some(RawTokenKind::Eof),
                "truncated input did not reach EOF for {source:?}"
            );
            assert!(
                !diagnostics.is_empty(),
                "truncated input produced no diagnostic for {source:?}"
            );
        }
    }

    #[test]
    fn accepts_empty_source_as_a_single_raw_eof_token() {
        let (items, diagnostics) = scan("");

        assert_eq!(items, vec![token(RawTokenKind::Eof, 0, 0)]);
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn accepts_empty_source_as_a_single_scanner_eof_token() {
        let scanner = crate::ContextualScanner::new("").expect("empty source is valid");

        assert_eq!(scanner.tokens().len(), 1);
        assert_eq!(scanner.tokens()[0].kind, TokenKind::Eof);
        assert_eq!(scanner.tokens()[0].span, TextRange::new(0, 0).unwrap());
        assert!(scanner.diagnostics().is_empty());
    }

    #[test]
    fn accepts_a_line_comment_ending_at_eof_without_a_diagnostic() {
        let (items, diagnostics) = scan("// comment");

        assert_eq!(items.len(), 2);
        assert!(matches!(items[0], RawItem::Trivia(_)));
        assert!(matches!(
            items[1],
            RawItem::Token(RawToken {
                kind: RawTokenKind::Eof,
                ..
            })
        ));
        assert!(diagnostics.is_empty());
    }
}

#[cfg(test)]
mod cancellation_tests;
