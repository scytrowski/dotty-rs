use std::sync::OnceLock;

use dotty_core::diagnostics::DiagnosticSeverity;
use dotty_core::source::{LineIndex, TextRange, TextRangeError, is_line_break_char};
use dotty_core::token::{HardKeyword, Punctuation, ScannerEvent, Token, TokenKind, TokenSource};

use crate::token_buffer::TokenBuffer;
use crate::xml::XmlState;
use crate::{
    LexerDiagnostic, LexerIssue, RawItem, RawLexer, RawLexerError, RawToken, RawTokenKind, Trivia,
};

/// The first parser-facing scanner stage.
///
/// This stage maps the lossless raw stream to shared token kinds and performs
/// the layout rules that do not require parser feedback. Colon-triggered
/// regions are enabled only after the parser sends the corresponding scanner
/// event.
#[derive(Debug)]
pub struct ContextualScanner {
    source: String,
    indentation: IndentationIndex,
    tokens: TokenBuffer,
    /// Depth after each source brace, keyed by its end offset. Layout feedback
    /// preserves source braces, so this lazy index survives token insertions.
    brace_depths: OnceLock<Vec<(u32, usize)>>,
    position: usize,
    diagnostics: Vec<LexerDiagnostic>,
    feedback_regions: Vec<FeedbackRegion>,
    /// Synthetic indent tokens whose regions ended at a delimiter. They stay
    /// in the consumed stream but must not be reused by a later outdent scan.
    delimiter_closed_indents: Vec<u32>,
    /// Regions already closed by a parser-inserted Outdent. Their eager
    /// matching Outdent is removed, and repeated feedback must not close them
    /// a second time.
    synthetic_closed_regions: Vec<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FeedbackRegionKind {
    Indented,
    MatchCases,
    CaseClause,
    CaseBody,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FeedbackRegion {
    kind: FeedbackRegionKind,
    indent_offset: u32,
    case_offset: Option<u32>,
}

impl ContextualScanner {
    /// Scans source text into parser-facing tokens.
    pub fn new(source: &str) -> Result<Self, RawLexerError> {
        Self::new_with_control(source, None)
    }

    /// Constructs the same parser-facing stream and typed lexer diagnostics as
    /// [`Self::new`], polling shared control during raw scanning, line-prefix
    /// indexing and token/layout construction, and before returning the stream.
    /// Interruption returns no partial scanner or syntax diagnostic. Restart
    /// from the source with a fresh control. The returned scanner does not
    /// retain this control; use the parser's controlled entry for token use.
    /// Individual line-index/projection/allocation helpers must return before
    /// the next checkpoint. No stable poll count or latency is promised.
    pub fn new_controlled(
        source: &str,
        control: std::sync::Arc<dyn dotty_core::AnalysisControl>,
    ) -> Result<Self, dotty_core::AnalysisError<RawLexerError>> {
        Self::new_with_control(source, Some(control)).map_err(crate::controlled::classify)
    }

    fn new_with_control(
        source: &str,
        control: Option<std::sync::Arc<dyn dotty_core::AnalysisControl>>,
    ) -> Result<Self, RawLexerError> {
        crate::controlled::check(control.as_deref())?;
        let mut raw_lexer = RawLexer::new(source)?;
        if let Some(control) = &control {
            raw_lexer = raw_lexer.with_analysis_control(control.clone());
        }
        let mut items = Vec::new();
        while let Some(item) = raw_lexer.next()? {
            let eof = matches!(
                item,
                RawItem::Token(RawToken {
                    kind: RawTokenKind::Eof,
                    ..
                })
            );
            items.push(item);
            if eof {
                break;
            }
        }

        let mut diagnostics = raw_lexer.diagnostics().to_vec();
        crate::controlled::check(control.as_deref())?;
        let indentation = IndentationIndex::new_with_control(source, control.as_deref())?;
        let tokens = build_tokens(
            source,
            &indentation,
            &items,
            &mut diagnostics,
            control.as_deref(),
        )?;
        let result = Self {
            source: source.to_owned(),
            indentation,
            tokens,
            brace_depths: OnceLock::new(),
            position: 0,
            diagnostics,
            feedback_regions: Vec::new(),
            delimiter_closed_indents: Vec::new(),
            synthetic_closed_regions: Vec::new(),
        };
        crate::controlled::check(control.as_deref())?;
        Ok(result)
    }

    /// Returns the diagnostics collected by the raw and contextual stages.
    pub fn diagnostics(&self) -> &[LexerDiagnostic] {
        &self.diagnostics
    }

    /// Transfers the collected diagnostics to the caller, leaving the token stream in place.
    pub fn take_diagnostics(&mut self) -> Vec<LexerDiagnostic> {
        std::mem::take(&mut self.diagnostics)
    }

    /// Returns all tokens produced by this scan.
    ///
    /// After parser feedback splits the buffer, the first call copies the full
    /// sequence into a contiguous snapshot. Further calls reuse that snapshot
    /// until feedback edits the tokens again.
    pub fn tokens(&self) -> &[Token] {
        self.tokens.as_slice()
    }

    /// Returns the next token and advances the scanner.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Option<&Token> {
        let token = self.tokens.get(self.position);
        if token.is_some() {
            self.position += 1;
        }
        token
    }

    fn indentation_at(&self, offset: u32) -> IndentWidth<'_> {
        self.indentation.at(&self.source, offset)
    }

    fn current_index(&self) -> usize {
        self.position.min(self.tokens.len().saturating_sub(1))
    }

    fn next_line_is_indented_from(&self, current_index: usize, reference_offset: u32) -> bool {
        let Some(current) = self.tokens.get(current_index) else {
            return false;
        };
        let Some(next) = self.tokens.get(current_index + 1) else {
            return false;
        };
        if next.kind == TokenKind::Eof {
            return false;
        }
        let current_end = if is_layout_token(current.kind) {
            current.span.start()
        } else {
            current.span.end()
        };
        if !has_source_line_break(&self.source, current_end, next.span.start()) {
            return false;
        }
        let current_indent = self.indentation_at(reference_offset);
        let next_indent = self.indentation_at(next.span.start());
        current_indent.is_prefix_of(&next_indent) && current_indent != next_indent
    }

    fn insert_indent_after_current(&mut self) -> bool {
        let index = self.current_index();
        let Some(current) = self.tokens.get(index) else {
            return false;
        };
        self.insert_indent_after_current_from(current.span.start())
    }

    fn insert_indent_after_current_from(&mut self, reference_offset: u32) -> bool {
        let index = self.current_index();
        if !self.next_line_is_indented_from(index, reference_offset)
            || self
                .tokens
                .get(index + 1)
                .is_some_and(|token| token.kind == TokenKind::Indent)
        {
            return false;
        }
        let offset = self.tokens[index + 1].span.start();
        self.tokens.insert(
            index + 1,
            Token::new(
                TokenKind::Indent,
                TextRange::new(offset, offset).expect("synthetic range is valid"),
            ),
        );
        true
    }

    fn insert_arrow_indent_after_current(&mut self) -> Option<u32> {
        let index = self.current_index();
        let current = self.tokens.get(index)?;
        let mut body_index = index + 1;
        while self
            .tokens
            .get(body_index)
            .is_some_and(|token| matches!(token.kind, TokenKind::Newline | TokenKind::Newlines))
        {
            body_index += 1;
        }
        let body = self.tokens.get(body_index)?;
        if body.kind == TokenKind::Indent
            || body.kind == TokenKind::Eof
            || !has_source_line_break(&self.source, current.span.end(), body.span.start())
        {
            return None;
        }

        let current_indent = self.indentation_at(current.span.start());
        let body_indent = self.indentation_at(body.span.start());
        if !current_indent.is_prefix_of(&body_indent) || current_indent == body_indent {
            return None;
        }

        let offset = body.span.start();
        self.tokens.insert(
            body_index,
            Token::new(
                TokenKind::Indent,
                TextRange::new(offset, offset).expect("synthetic range is valid"),
            ),
        );
        Some(offset)
    }

    fn insert_match_case_indent_after_current(&mut self) -> bool {
        let index = self.current_index();
        let mut insert_index = index + 1;
        while self
            .tokens
            .get(insert_index)
            .is_some_and(|token| matches!(token.kind, TokenKind::Newline | TokenKind::Newlines))
        {
            insert_index += 1;
        }
        if self
            .tokens
            .get(insert_index)
            .is_some_and(|token| token.kind == TokenKind::Indent)
        {
            return false;
        }
        // A directly following, deeper case opens the same region in both
        // paths below. Decide it locally before searching enclosing regions.
        if self
            .tokens
            .get(index + 1)
            .is_some_and(|next| next.kind == TokenKind::Keyword(HardKeyword::Case))
            && self.insert_indent_after_current()
        {
            return true;
        }
        if self.next_line_starts_same_indent_cases(index)
            || self.next_line_starts_cases_in_enclosing_region(index)
        {
            let next = next_real_token(&self.tokens, index).expect("same-indent case exists");
            let offset = next.span.start();
            self.tokens.insert(
                index + 1,
                Token::new(
                    TokenKind::Indent,
                    TextRange::new(offset, offset).expect("synthetic range is valid"),
                ),
            );
            true
        } else {
            let Some(next) = self.tokens.get(insert_index) else {
                return false;
            };
            let current = &self.tokens[index];
            let has_line_break =
                has_source_line_break(&self.source, current.span.end(), next.span.start());
            let current_indent = self.indentation_at(current.span.start());
            let next_indent = self.indentation_at(next.span.start());
            if next.kind == TokenKind::Indent
                || next.kind == TokenKind::Eof
                || !has_line_break
                || !current_indent.is_prefix_of(&next_indent)
                || current_indent == next_indent
            {
                return false;
            }
            let offset = next.span.start();
            self.tokens.insert(
                insert_index,
                Token::new(
                    TokenKind::Indent,
                    TextRange::new(offset, offset).expect("synthetic range is valid"),
                ),
            );
            true
        }
    }

    fn next_line_starts_cases_in_enclosing_region(&self, current_index: usize) -> bool {
        let Some(current) = self.tokens.get(current_index) else {
            return false;
        };
        let Some(next) = next_real_token(&self.tokens, current_index) else {
            return false;
        };
        if next.kind != TokenKind::Keyword(HardKeyword::Case)
            || !has_source_line_break(&self.source, current.span.end(), next.span.start())
        {
            return false;
        }

        let next_indent = self.indentation_at(next.span.start());
        self.active_layout_indent_before(current_index, &next_indent)
            .or_else(|| self.enclosing_brace_indent_before(current_index, &next_indent))
            .is_some_and(|outer_indent| outer_indent.ordering(&next_indent) == IndentOrdering::Less)
    }

    fn active_layout_indent_before(
        &self,
        index: usize,
        next_indent: &IndentWidth,
    ) -> Option<IndentWidth<'_>> {
        let mut indentations = Vec::new();
        for token in self.tokens.range(0..index) {
            match token.kind {
                TokenKind::Indent => {
                    if !self.delimiter_closed_indents.contains(&token.span.start()) {
                        indentations.push(self.indentation_at(token.span.start()));
                    }
                }
                TokenKind::Outdent => {
                    indentations.pop();
                }
                _ => {}
            }
        }
        indentations
            .into_iter()
            .rev()
            .find(|indent| indent.ordering(next_indent) == IndentOrdering::Less)
    }

    fn enclosing_brace_indent_before(
        &self,
        index: usize,
        next_indent: &IndentWidth,
    ) -> Option<IndentWidth<'_>> {
        let mut indentations = Vec::new();
        for token in self.tokens.range(0..index) {
            match token.kind {
                TokenKind::Punctuation(Punctuation::LeftBrace) => {
                    indentations.push(self.indentation_at(token.span.start()));
                }
                TokenKind::Punctuation(Punctuation::RightBrace) => {
                    indentations.pop();
                }
                _ => {}
            }
        }
        indentations
            .into_iter()
            .rev()
            .find(|indent| indent.ordering(next_indent) == IndentOrdering::Less)
    }

    fn feedback_case_indent_offset_after_current(&self) -> u32 {
        let mut index = self.current_index() + 1;
        while self
            .tokens
            .get(index)
            .is_some_and(|token| matches!(token.kind, TokenKind::Newline | TokenKind::Newlines))
        {
            index += 1;
        }
        self.tokens
            .get(index)
            .map_or_else(|| self.current().span.end(), |token| token.span.start())
    }

    fn close_match_cases_before_dedented_infix(&mut self) {
        let index = self.current_index();
        let Some((match_region_index, case_indent_offset)) = self
            .feedback_regions
            .iter()
            .enumerate()
            .rev()
            .find(|(_, region)| region.kind == FeedbackRegionKind::MatchCases)
            .map(|(index, region)| (index, region.indent_offset))
        else {
            return;
        };

        let Some(previous) = self.tokens.get(index) else {
            return;
        };
        let Some(current) = self.tokens.get(index + 1) else {
            return;
        };
        if !matches!(
            current.kind,
            TokenKind::Operator | TokenKind::BackquotedIdentifier
        ) || !can_end_statement(Some(previous.kind))
            || !has_source_line_break(&self.source, previous.span.end(), current.span.start())
            || has_blank_line(&self.source, previous.span.end(), current.span.start())
            || self
                .indentation_at(current.span.start())
                .ordering(&self.indentation_at(case_indent_offset))
                != IndentOrdering::Less
        {
            return;
        }

        let Some(next) = next_real_token(&self.tokens, index + 1) else {
            return;
        };
        if !can_start_statement_kind(next.kind)
            || !self.source[current.span.end() as usize..next.span.start() as usize]
                .chars()
                .next()
                .is_some_and(char::is_whitespace)
        {
            return;
        }

        let offset = current.span.start();
        let separator = Token::new(
            TokenKind::Newline,
            TextRange::new(previous.span.end(), current.span.start())
                .expect("source-ordered line break range is valid"),
        );
        let closed_regions = self.feedback_regions.len() - match_region_index;
        for outdent_index in 0..closed_regions {
            self.tokens.insert(
                index + 1 + outdent_index,
                Token::new(
                    TokenKind::Outdent,
                    TextRange::new(offset, offset).expect("synthetic range is valid"),
                ),
            );
        }
        self.tokens.insert(index + 1 + closed_regions, separator);
        self.feedback_regions.truncate(match_region_index);
    }

    fn preserve_case_guard_infix_newline(&mut self) {
        let Some(case_start) = self
            .feedback_regions
            .iter()
            .rev()
            .find(|region| region.kind == FeedbackRegionKind::CaseClause)
            .and_then(|region| region.case_offset)
        else {
            return;
        };

        let index = self.current_index();
        let Some(previous) = self.tokens.get(index) else {
            return;
        };
        let mut operator_index = index + 1;
        let mut outdent_index = None;
        while let Some(token) = self.tokens.get(operator_index) {
            match token.kind {
                TokenKind::Outdent if outdent_index.is_none() => {
                    outdent_index = Some(operator_index);
                    operator_index += 1;
                }
                TokenKind::Newline | TokenKind::Newlines => operator_index += 1,
                _ => break,
            }
        }
        let Some(outdent_index) = outdent_index else {
            return;
        };
        let Some(operator) = self.tokens.get(operator_index) else {
            return;
        };
        if !matches!(operator.kind, TokenKind::Operator | TokenKind::ColonOp)
            || !can_end_statement(Some(previous.kind))
            || !has_source_line_break(&self.source, previous.span.end(), operator.span.start())
            || has_blank_line(&self.source, previous.span.end(), operator.span.start())
            || self.indentation_at(operator.span.start()) != self.indentation_at(case_start)
            || !self.can_start_case_guard_infix_operand(operator_index)
        {
            return;
        }

        let spelling = &self.source[operator.span.start() as usize..operator.span.end() as usize];
        if matches!(spelling, "=" | "=>" | "⇒") {
            return;
        }

        self.tokens[outdent_index] = Token::new(
            TokenKind::Newline,
            TextRange::new(previous.span.end(), operator.span.start())
                .expect("source-ordered guard separator range is valid"),
        );
    }

    fn can_start_case_guard_infix_operand(&self, operator_index: usize) -> bool {
        let mut index = operator_index.saturating_add(1);
        let mut has_prefix_operator = false;
        while self
            .tokens
            .get(index)
            .is_some_and(|token| matches!(token.kind, TokenKind::Newline | TokenKind::Newlines))
        {
            index += 1;
        }
        loop {
            let Some(token) = self.tokens.get(index) else {
                return false;
            };
            if token.kind == TokenKind::Operator && is_prefix_operator(&self.source, token.span) {
                has_prefix_operator = true;
                let prefix = token;
                index += 1;
                while self
                    .tokens
                    .get(index)
                    .is_some_and(|token| is_layout_token(token.kind))
                {
                    if matches!(
                        self.tokens[index].kind,
                        TokenKind::Newline | TokenKind::Newlines
                    ) {
                        return false;
                    }
                    index += 1;
                }
                if self.tokens.get(index).is_none_or(|operand| {
                    has_source_line_break(&self.source, prefix.span.end(), operand.span.start())
                }) {
                    return false;
                }
                continue;
            }
            return if has_prefix_operator {
                can_start_simple_expr_kind(token.kind)
            } else {
                can_start_statement_kind(token.kind)
            };
        }
    }

    fn feedback_indent_offset_after_current(&self) -> u32 {
        let index = self.current_index();
        self.tokens[index + 1].span.start()
    }

    fn next_line_starts_same_indent_cases(&self, current_index: usize) -> bool {
        let Some(current) = self.tokens.get(current_index) else {
            return false;
        };
        if !matches!(
            current.kind,
            TokenKind::Keyword(HardKeyword::Match | HardKeyword::Catch)
        ) {
            return false;
        }
        let Some(next) = next_real_token(&self.tokens, current_index) else {
            return false;
        };
        next.kind == TokenKind::Keyword(HardKeyword::Case)
            && self.has_open_brace_before(current_index)
            && has_source_line_break(&self.source, current.span.end(), next.span.start())
            && self.indentation_at(current.span.start()) == self.indentation_at(next.span.start())
    }

    fn has_open_brace_before(&self, index: usize) -> bool {
        let depths = self.brace_depths.get_or_init(|| {
            let mut depth = 0usize;
            self.tokens
                .iter()
                .filter_map(|token| {
                    match token.kind {
                        TokenKind::Punctuation(Punctuation::LeftBrace) => depth += 1,
                        TokenKind::Punctuation(Punctuation::RightBrace) => {
                            depth = depth.saturating_sub(1);
                        }
                        _ => return None,
                    }
                    Some((token.span.end(), depth))
                })
                .collect()
        });
        let offset = self.tokens[index].span.start();
        let after = depths.partition_point(|(end, _)| *end <= offset);
        after
            .checked_sub(1)
            .is_some_and(|index| depths[index].1 > 0)
    }

    fn current_starts_match_case(&self) -> bool {
        let index = self.current_index();
        let kind = self.tokens[index].kind;
        let next_kind = if is_layout_token(kind) {
            next_real_token(&self.tokens, index).map(|token| token.kind)
        } else {
            Some(kind)
        };
        next_kind == Some(TokenKind::Keyword(HardKeyword::Case))
    }

    /// Restores statement separators inside a feedback-opened body when the
    /// ordinary layout pass suppressed them because it is nested in
    /// parentheses or brackets. Only peer statements at the body indentation
    /// are split; nested layout and the body-closing outdent remain feedback.
    fn insert_indented_body_separators(&mut self) {
        let introducer_index = self.current_index();
        let mut indent_index = introducer_index.saturating_add(1);
        while self
            .tokens
            .get(indent_index)
            .is_some_and(|token| matches!(token.kind, TokenKind::Newline | TokenKind::Newlines))
        {
            indent_index = indent_index.saturating_add(1);
        }
        if self.tokens.get(indent_index).map(|token| token.kind) != Some(TokenKind::Indent) {
            return;
        }
        let body_index = indent_index.saturating_add(1);
        let Some(first_body_token) = self.tokens.get(body_index) else {
            return;
        };
        let body_indent = self.indentation_at(first_body_token.span.start());
        let mut previous_index = body_index;
        let mut separators = Vec::new();

        for current_index in body_index.saturating_add(1)..self.tokens.len() {
            let previous = &self.tokens[previous_index];
            let current = &self.tokens[current_index];
            if is_layout_token(current.kind) {
                continue;
            }

            let current_indent = self.indentation_at(current.span.start());
            match current_indent.ordering(&body_indent) {
                IndentOrdering::Less => break,
                IndentOrdering::Equal => {}
                IndentOrdering::Greater | IndentOrdering::Incomparable => {
                    previous_index = current_index;
                    continue;
                }
            }

            let has_line_break =
                has_source_line_break(&self.source, previous.span.end(), current.span.start());
            let has_separator = self
                .tokens
                .range(previous_index + 1..current_index)
                .any(|token| matches!(token.kind, TokenKind::Newline | TokenKind::Newlines));
            let starts_unspaced_prefix_expr =
                is_unspaced_prefix_expr(&self.source, &self.tokens, current_index);
            let starts_annotation = current.kind == TokenKind::Operator
                && self
                    .source
                    .get(current.span.start() as usize..current.span.end() as usize)
                    == Some("@");
            let starts_symbolic_operator = current.kind == TokenKind::Operator
                && self
                    .source
                    .get(current.span.start() as usize..current.span.end() as usize)
                    != Some("@");
            if has_line_break
                && !has_separator
                && can_end_statement(Some(previous.kind))
                && (can_start_statement_kind(current.kind)
                    || starts_annotation
                    || starts_unspaced_prefix_expr
                    || starts_symbolic_operator)
                && !suppresses_statement_separator_kind(current.kind)
                && !is_leading_infix_tokens(
                    &self.source,
                    &self.indentation,
                    &self.tokens,
                    previous_index,
                    current_index,
                    &body_indent,
                )
            {
                let line_breaks = count_line_breaks(
                    &self.source[previous.span.end() as usize..current.span.start() as usize],
                );
                let kind = if line_breaks > 1 {
                    TokenKind::Newlines
                } else {
                    TokenKind::Newline
                };
                if let Ok(span) = TextRange::new(previous.span.end(), current.span.start()) {
                    separators.push((current_index, Token::new(kind, span)));
                }
            }
            previous_index = current_index;
        }

        for (index, separator) in separators.into_iter().rev() {
            self.tokens.insert(index, separator);
        }
    }

    fn insert_outdent_before_current(
        &mut self,
        allow_same_indent: bool,
        before_existing_outdent: bool,
        feedback_indent_offset: Option<u32>,
    ) -> bool {
        let index = self.current_index();
        if feedback_indent_offset
            .is_some_and(|offset| self.synthetic_closed_regions.contains(&offset))
        {
            return false;
        }
        // A parser-feedback indent is added after eager layout tokens already
        // exist. If one of those tokens is the current outdent, the feedback
        // region still needs its own delimiter in front of it.
        if self
            .tokens
            .get(index)
            .is_some_and(|token| token.kind == TokenKind::Outdent)
            && !before_existing_outdent
        {
            return false;
        }
        let mut matching_indent_index = None;
        let mut closed_region_offset = None;
        if self.tokens[index].kind != TokenKind::Eof {
            let Some(indent_index) = self.innermost_open_indent_index(index) else {
                return false;
            };
            let indent_offset = self.tokens[indent_index].span.start();
            matching_indent_index = Some(indent_index);
            let region_offset = feedback_indent_offset.unwrap_or_else(|| {
                self.feedback_regions
                    .iter()
                    .rev()
                    .find(|region| region.indent_offset == indent_offset)
                    .and_then(|region| region.case_offset)
                    .unwrap_or(indent_offset)
            });
            closed_region_offset = Some(region_offset);
            let region_indent = self.indentation_at(region_offset);
            let current_offset = if is_layout_token(self.tokens[index].kind) {
                next_real_token(&self.tokens, index)
                    .map_or(self.tokens[index].span.start(), |token| token.span.start())
            } else {
                self.tokens[index].span.start()
            };
            let current_indent = self.indentation_at(current_offset);
            let ordering = current_indent.ordering(&region_indent);
            if !matches!(ordering, IndentOrdering::Less)
                && !(allow_same_indent && ordering == IndentOrdering::Equal)
            {
                return false;
            }
        } else {
            // EOF can close any remaining physical indent, including one ended by
            // a delimiter. Elsewhere the reverse lookup already proved positive depth.
            let depth = self
                .tokens
                .range(0..index)
                .fold(0usize, |depth, token| match token.kind {
                    TokenKind::Indent => depth.saturating_add(1),
                    TokenKind::Outdent => depth.saturating_sub(1),
                    _ => depth,
                });
            if depth == 0 {
                return false;
            }
        }
        let offset = self.tokens[index].span.start();
        let closes_same_indent_else = self.current().kind == TokenKind::Keyword(HardKeyword::Else)
            || (self.current().kind == TokenKind::Punctuation(Punctuation::Semicolon)
                && next_real_token(&self.tokens, index)
                    .is_some_and(|token| token.kind == TokenKind::Keyword(HardKeyword::Else)));
        // Only an eager indent has a redundant eager outdent to discard.
        // After a feedback-opened body closes here, its next visible outdent
        // may belong to an enclosing definition (including its `end` marker).
        let closes_eager_indent = closes_same_indent_else
            && matching_indent_index.is_some_and(|indent_index| {
                let indent_offset = self.tokens[indent_index].span.start();
                !self
                    .feedback_regions
                    .iter()
                    .any(|region| region.indent_offset == indent_offset)
            });
        if closes_eager_indent
            && let Some(indent_index) = matching_indent_index
            && let Some(outdent_index) = self.matching_eager_outdent_index(indent_index)
            && outdent_index > index
        {
            self.tokens.remove(outdent_index);
        }
        self.tokens.insert(
            index,
            Token::new(
                TokenKind::Outdent,
                TextRange::new(offset, offset).expect("synthetic range is valid"),
            ),
        );
        if closes_same_indent_else
            && let Some(region_offset) = closed_region_offset
            && !self.synthetic_closed_regions.contains(&region_offset)
        {
            self.synthetic_closed_regions.push(region_offset);
        }
        true
    }

    fn matching_eager_outdent_index(&self, indent_index: usize) -> Option<usize> {
        let mut nested_indents = 0usize;
        for index in indent_index + 1..self.tokens.len() {
            match self.tokens[index].kind {
                TokenKind::Indent => nested_indents += 1,
                TokenKind::Outdent if nested_indents == 0 => {
                    return Some(index);
                }
                TokenKind::Outdent => nested_indents -= 1,
                _ => {}
            }
        }
        None
    }

    fn innermost_open_indent_offset(&self, before: usize) -> Option<u32> {
        self.innermost_open_indent_index(before)
            .map(|index| self.tokens[index].span.start())
    }

    fn innermost_open_indent_index(&self, before: usize) -> Option<usize> {
        let mut closed_regions = 0usize;
        for (index, token) in self.tokens.range(0..before).enumerate().rev() {
            match token.kind {
                TokenKind::Outdent => closed_regions = closed_regions.saturating_add(1),
                TokenKind::Indent
                    if self.delimiter_closed_indents.contains(&token.span.start()) => {}
                TokenKind::Indent if closed_regions > 0 => closed_regions -= 1,
                TokenKind::Indent => {
                    return Some(index);
                }
                _ => {}
            }
        }
        None
    }

    fn remove_pending_indent_after_current(&mut self) -> bool {
        let mut index = self.current_index().saturating_add(1);
        while self
            .tokens
            .get(index)
            .is_some_and(|token| matches!(token.kind, TokenKind::Newline | TokenKind::Newlines))
        {
            index += 1;
        }
        if self
            .tokens
            .get(index)
            .is_some_and(|token| token.kind == TokenKind::Indent)
        {
            self.tokens.remove(index);
            true
        } else {
            false
        }
    }

    fn current_is_arrow(&self) -> bool {
        let current = self.current();
        current.kind == TokenKind::Operator
            && self
                .source
                .get(current.span.start() as usize..current.span.end() as usize)
                .is_some_and(|spelling| matches!(spelling, "=>" | "⇒" | "?=>"))
    }

    fn is_at_line_end(&self, index: usize) -> bool {
        let Some(current) = self.tokens.get(index) else {
            return false;
        };
        match next_real_token(&self.tokens, index) {
            None => true,
            Some(next) if next.kind == TokenKind::Eof => true,
            Some(next) => {
                has_source_line_break(&self.source, current.span.end(), next.span.start())
            }
        }
    }
}

impl TokenSource for ContextualScanner {
    fn current(&self) -> &Token {
        &self.tokens[self.current_index()]
    }

    fn position(&self) -> usize {
        self.current_index()
    }

    fn advance(&mut self) {
        self.preserve_case_guard_infix_newline();
        self.close_match_cases_before_dedented_infix();
        if self.position + 1 < self.tokens.len() {
            self.position += 1;
        }
    }

    fn lookahead(&mut self, n: usize) -> &Token {
        let index = self
            .current_index()
            .saturating_add(n)
            .min(self.tokens.len().saturating_sub(1));
        &self.tokens[index]
    }

    fn observe(&mut self, event: ScannerEvent) {
        match event {
            ScannerEvent::ColonEol { in_template } => {
                let index = self.current_index();
                let enabled = match self.tokens[index].kind {
                    TokenKind::ColonFollow => true,
                    TokenKind::ColonOp => in_template,
                    _ => false,
                };
                if enabled && self.is_at_line_end(index) {
                    self.tokens[index].kind = TokenKind::ColonEol;
                }
            }
            ScannerEvent::Indented => {
                if self.insert_indent_after_current() {
                    self.feedback_regions.push(FeedbackRegion {
                        kind: FeedbackRegionKind::Indented,
                        indent_offset: self.feedback_indent_offset_after_current(),
                        case_offset: None,
                    });
                    self.insert_indented_body_separators();
                }
            }
            ScannerEvent::IndentedFrom { reference_offset } => {
                if self.insert_indent_after_current_from(reference_offset) {
                    self.feedback_regions.push(FeedbackRegion {
                        kind: FeedbackRegionKind::Indented,
                        indent_offset: self.feedback_indent_offset_after_current(),
                        case_offset: None,
                    });
                    self.insert_indented_body_separators();
                }
            }
            ScannerEvent::Outdented => match self.feedback_regions.last().map(|region| region.kind)
            {
                Some(FeedbackRegionKind::Indented)
                    if self.insert_outdent_before_current(false, false, None) =>
                {
                    self.feedback_regions.pop();
                }
                Some(FeedbackRegionKind::MatchCases)
                    if !self.current_starts_match_case()
                        && self.insert_outdent_before_current(true, false, None) =>
                {
                    self.feedback_regions.pop();
                }
                Some(FeedbackRegionKind::CaseBody)
                    if self.insert_outdent_before_current(true, false, None) =>
                {
                    self.feedback_regions.pop();
                }
                _ => {}
            },
            ScannerEvent::OutdentedRegion { indent_offset } => {
                let matches_top_region = self
                    .feedback_regions
                    .last()
                    .is_some_and(|region| region.indent_offset == indent_offset);
                let closes_at_same_indent_else = self.current().kind
                    == TokenKind::Keyword(HardKeyword::Else)
                    || (self.current().kind == TokenKind::Punctuation(Punctuation::Semicolon)
                        && next_real_token(&self.tokens, self.current_index()).is_some_and(
                            |token| token.kind == TokenKind::Keyword(HardKeyword::Else),
                        ));
                if matches_top_region
                    && self.insert_outdent_before_current(
                        closes_at_same_indent_else,
                        true,
                        Some(indent_offset),
                    )
                {
                    self.feedback_regions.pop();
                }
            }
            ScannerEvent::OutdentedLayoutRegion { indent_offset } => {
                let matches_top_feedback_region = self
                    .feedback_regions
                    .last()
                    .is_some_and(|region| region.indent_offset == indent_offset);
                // A Scala end marker explicitly closes its matching construct,
                // so a match-case region may end at the marker's own indentation
                // (as in legacy layouts where `case` and `end match` align).
                let closes_with_end_marker = self.current().kind == TokenKind::EndMarker;
                let closes_at_same_indent_else =
                    self.current().kind == TokenKind::Keyword(HardKeyword::Else);
                if self.innermost_open_indent_offset(self.current_index()) == Some(indent_offset)
                    && self.insert_outdent_before_current(
                        closes_with_end_marker || closes_at_same_indent_else,
                        false,
                        Some(indent_offset),
                    )
                    && matches_top_feedback_region
                {
                    self.feedback_regions.pop();
                }
            }
            ScannerEvent::MatchCasesIndented => {
                if self.insert_match_case_indent_after_current() {
                    self.feedback_regions.push(FeedbackRegion {
                        kind: FeedbackRegionKind::MatchCases,
                        indent_offset: self.feedback_case_indent_offset_after_current(),
                        case_offset: None,
                    });
                }
            }
            ScannerEvent::CaseClauseStarted { case_start } => {
                self.feedback_regions.push(FeedbackRegion {
                    kind: FeedbackRegionKind::CaseClause,
                    indent_offset: case_start,
                    case_offset: Some(case_start),
                });
            }
            ScannerEvent::CaseClauseEnded => {
                if self.feedback_regions.last().map(|region| region.kind)
                    == Some(FeedbackRegionKind::CaseClause)
                {
                    self.feedback_regions.pop();
                }
            }
            ScannerEvent::MatchCasesOutdented => {
                if self.feedback_regions.last().map(|region| region.kind)
                    == Some(FeedbackRegionKind::MatchCases)
                    && self.insert_outdent_before_current(true, false, None)
                {
                    self.feedback_regions.pop();
                }
            }
            ScannerEvent::MatchCasesClosed { indent_offset } => {
                let index = self.current_index();
                if self.current().kind == TokenKind::Outdent
                    && self.innermost_open_indent_offset(index) == Some(indent_offset)
                {
                    let mut operator_index = index + 1;
                    while self.tokens.get(operator_index).is_some_and(|token| {
                        matches!(
                            token.kind,
                            TokenKind::Outdent | TokenKind::Newline | TokenKind::Newlines
                        )
                    }) {
                        operator_index += 1;
                    }
                    let Some(operator) = self.tokens.get(operator_index) else {
                        return;
                    };
                    let previous = previous_real_token(&self.tokens, index);
                    let next = next_real_token(&self.tokens, operator_index);
                    let is_dedented_infix_continuation = matches!(
                        operator.kind,
                        TokenKind::Operator | TokenKind::BackquotedIdentifier
                    ) && previous.is_some_and(|previous| {
                        can_end_statement(Some(previous.kind))
                            && has_source_line_break(
                                &self.source,
                                previous.span.end(),
                                operator.span.start(),
                            )
                            && !has_blank_line(
                                &self.source,
                                previous.span.end(),
                                operator.span.start(),
                            )
                    }) && self
                        .indentation_at(operator.span.start())
                        .ordering(&self.indentation_at(indent_offset))
                        == IndentOrdering::Less
                        && next.is_some_and(|next| can_start_statement_kind(next.kind));

                    if is_dedented_infix_continuation {
                        let separator_offset = operator.span.end();
                        let separator = Token::new(
                            TokenKind::Newline,
                            TextRange::new(separator_offset, separator_offset)
                                .expect("empty separator range is valid"),
                        );
                        // The first outdent closes this match's cases. Any
                        // following outdents would prematurely end the case
                        // body before its infix continuation; move that
                        // boundary past the operator so its RHS stays in the
                        // same expression.
                        self.tokens.remove_range(index + 1..operator_index);
                        self.tokens.insert(index + 2, separator);
                    }

                    if self.feedback_regions.last().is_some_and(|region| {
                        region.kind == FeedbackRegionKind::MatchCases
                            && region.indent_offset == indent_offset
                    }) {
                        self.feedback_regions.pop();
                    }
                    return;
                }

                if !self.current_starts_match_case()
                    && self.innermost_open_indent_offset(self.current_index())
                        == Some(indent_offset)
                    && self.insert_outdent_before_current(true, true, Some(indent_offset))
                    && self.feedback_regions.last().is_some_and(|region| {
                        region.kind == FeedbackRegionKind::MatchCases
                            && region.indent_offset == indent_offset
                    })
                {
                    self.feedback_regions.pop();
                }
            }
            ScannerEvent::CaseBodyIndented { case_start } => {
                if self.insert_indent_after_current() {
                    self.feedback_regions.push(FeedbackRegion {
                        kind: FeedbackRegionKind::CaseBody,
                        indent_offset: self.feedback_indent_offset_after_current(),
                        case_offset: Some(case_start),
                    });
                    self.insert_indented_body_separators();
                }
            }
            ScannerEvent::OutdentedByDelimiter => {
                if let Some(region) = self.feedback_regions.pop() {
                    // No parser-visible Outdent is inserted at a grammar
                    // delimiter, so remember the indent token as logically closed.
                    self.delimiter_closed_indents.push(region.indent_offset);
                }
            }
            ScannerEvent::OutdentedByExistingOutdent { indent_offset } => {
                if self
                    .feedback_regions
                    .last()
                    .is_some_and(|region| region.indent_offset == indent_offset)
                {
                    self.feedback_regions.pop();
                }
            }
            ScannerEvent::ArrowIndented => {
                if self.current_is_arrow()
                    && let Some(indent_offset) = self.insert_arrow_indent_after_current()
                {
                    self.feedback_regions.push(FeedbackRegion {
                        kind: FeedbackRegionKind::Indented,
                        indent_offset,
                        case_offset: None,
                    });
                    self.insert_indented_body_separators();
                }
            }
            ScannerEvent::SelfArrow => {
                // A template self arrow is already inside the template's
                // layout region. Unlike a lambda arrow it must not open a
                // second synthetic indentation region. The eager scanner may
                // already have inserted that region based on the raw arrow,
                // so remove only that pending synthetic token here.
                self.remove_pending_indent_after_current();
            }
        }
    }

    fn observe_at(&mut self, offset: usize, event: ScannerEvent) {
        let current_position = self.position;
        self.position = current_position
            .saturating_add(offset)
            .min(self.tokens.len().saturating_sub(1));
        self.observe(event);
        self.position = current_position;
    }
}

fn build_tokens(
    source: &str,
    lines: &IndentationIndex,
    items: &[RawItem],
    diagnostics: &mut Vec<LexerDiagnostic>,
    control: Option<&dyn dotty_core::AnalysisControl>,
) -> Result<TokenBuffer, RawLexerError> {
    let mut tokens = Vec::new();
    let mut trivia = Vec::new();
    let mut previous_kind = None;
    let mut previous_opens_indentation = false;
    let mut previous_end = 0u32;
    let mut indentation_stack = vec![LayoutRegion::root()];
    let mut paren_depth = 0u32;
    let mut bracket_depth = 0u32;
    let mut brace_depth = 0u32;
    let mut braced_layout_delimiters = Vec::new();
    let mut xml = XmlState::default();

    for (item_index, item) in items.iter().enumerate() {
        crate::controlled::check(control)?;
        match item {
            RawItem::Trivia(current) => trivia.push(current),
            RawItem::Token(raw) => {
                let declaration = match (previous_kind, raw.kind) {
                    (
                        Some(TokenKind::Keyword(HardKeyword::Case)),
                        RawTokenKind::Keyword(HardKeyword::Class),
                    ) => Some(TokenKind::CaseClass),
                    (
                        Some(TokenKind::Keyword(HardKeyword::Case)),
                        RawTokenKind::Keyword(HardKeyword::Object),
                    ) => Some(TokenKind::CaseObject),
                    _ => None,
                };
                // Trivia inside a fused declaration cannot close the region between its keywords.
                let has_line_break =
                    declaration.is_none() && trivia_has_line_break(source, &trivia);
                let blank_line = trivia_line_breaks(source, &trivia) > 1;
                let has_blank_line = has_blank_line(source, previous_end, raw.span.start());
                let (indentation, previous_indentation) = if has_line_break {
                    (
                        lines.at(source, raw.span.start()),
                        lines.at(source, previous_end.saturating_sub(1)),
                    )
                } else {
                    (IndentWidth::empty(), IndentWidth::empty())
                };
                let continues_previous_region = previous_opens_indentation
                    && (previous_kind == Some(TokenKind::Operator)
                        || (previous_kind != Some(TokenKind::Operator)
                            && previous_indentation != indentation
                            && previous_indentation.is_prefix_of(&indentation)));
                let layout_enabled = (paren_depth == 0 && bracket_depth == 0)
                    || braced_layout_delimiters.last().is_some_and(
                        |(paren_depth_at_brace, bracket_depth_at_brace)| {
                            paren_depth == *paren_depth_at_brace
                                && bracket_depth == *bracket_depth_at_brace
                        },
                    );
                let infix_candidate = has_line_break
                    && layout_enabled
                    && !has_blank_line
                    && can_end_statement(previous_kind)
                    && has_leading_infix_operand(
                        source,
                        lines,
                        items,
                        item_index,
                        raw,
                        &indentation,
                    );
                let leading_infix = infix_candidate
                    && infix_in_region(&previous_indentation, &indentation, &indentation_stack);
                let starts_prefix_expression = raw.kind == RawTokenKind::Operator
                    && is_prefix_operator(source, raw.span)
                    && next_raw_token(items, item_index).is_some_and(|next| {
                        can_start_simple_expr_raw(next.kind)
                            && !has_source_line_break(source, raw.span.end(), next.span.start())
                    });
                let case_guard_candidate = raw.kind == RawTokenKind::Keyword(HardKeyword::If)
                    && indentation_stack
                        .last()
                        .is_some_and(|region| region.owner == LayoutRegionOwner::MatchCases)
                    && !current_case_has_arrow(source, &tokens);
                let case_arrow_candidate = raw.kind == RawTokenKind::Operator
                    && matches!(
                        source.get(raw.span.start() as usize..raw.span.end() as usize),
                        Some("=>" | "⇒")
                    )
                    && indentation_stack
                        .last()
                        .is_some_and(|region| region.owner == LayoutRegionOwner::MatchCases)
                    && !current_case_has_arrow(source, &tokens);

                if has_line_break && layout_enabled {
                    let mut closed_same_indent_case = false;
                    if brace_depth == 0 {
                        if has_incomparable_indentation(&indentation_stack, &indentation) {
                            let line_start = lines.line_start(raw.span.start());
                            diagnostics.push(LexerDiagnostic::with_issue(
                                DiagnosticSeverity::Error,
                                TextRange::new(line_start, raw.span.start())?,
                                LexerIssue::IncompatibleIndentationPrefixes,
                            ));
                        }
                        closed_same_indent_case = adjust_indentation(
                            &mut tokens,
                            &mut indentation_stack,
                            IndentationTransition {
                                indentation,
                                previous_kind,
                                previous_opens_indentation,
                                current_kind: raw.kind,
                                leading_infix,
                                case_guard_candidate,
                                case_arrow_candidate,
                                offset: raw.span.start(),
                            },
                        )?;
                    }

                    // An operator may continue the enclosing expression after its
                    // indented operand closes. Recheck against the remaining region.
                    let leading_infix = leading_infix
                        || (infix_candidate
                            && tokens
                                .last()
                                .is_some_and(|token| token.kind == TokenKind::Outdent)
                            && infix_in_region(
                                &previous_indentation,
                                &indentation,
                                &indentation_stack,
                            ));

                    if closed_same_indent_case
                        && can_end_statement(previous_kind)
                        && !continues_previous_region
                        && !leading_infix
                        && !suppresses_statement_separator(raw.kind)
                        && can_start_statement_or_annotation(source, raw)
                    {
                        let separator = if blank_line {
                            TokenKind::Newlines
                        } else {
                            TokenKind::Newline
                        };
                        let outdent_index = tokens.len().saturating_sub(1);
                        tokens.insert(
                            outdent_index,
                            Token::new(separator, TextRange::new(previous_end, raw.span.start())?),
                        );
                    }

                    let blank_line_before_operator =
                        blank_line && raw.kind == RawTokenKind::Operator;
                    if can_end_statement(previous_kind)
                        && !continues_previous_region
                        && !leading_infix
                        && !suppresses_statement_separator(raw.kind)
                        && (can_start_statement_or_annotation(source, raw)
                            || starts_prefix_expression
                            || blank_line_before_operator)
                    {
                        let separator = if blank_line {
                            TokenKind::Newlines
                        } else {
                            TokenKind::Newline
                        };
                        tokens.push(Token::new(
                            separator,
                            TextRange::new(previous_end, raw.span.start())?,
                        ));
                    }
                }

                let token = if let Some(kind) = declaration {
                    let case = tokens.pop().expect("the previous case token was emitted");
                    Token::new(kind, case.span.cover(raw.span))
                } else {
                    Token::new(to_token_kind(raw.kind, previous_kind), raw.span)
                };
                match raw.kind {
                    RawTokenKind::Punctuation(Punctuation::LeftBrace) => {
                        braced_layout_delimiters.push((paren_depth, bracket_depth));
                    }
                    RawTokenKind::Punctuation(Punctuation::RightBrace) if brace_depth > 0 => {
                        braced_layout_delimiters.pop();
                    }
                    _ => {}
                }
                update_delimiters(
                    raw.kind,
                    &mut paren_depth,
                    &mut bracket_depth,
                    &mut brace_depth,
                );
                previous_kind = Some(token.kind);
                previous_opens_indentation = opens_indentation(
                    Some(token.kind),
                    is_layout_operator(
                        token.kind,
                        &source[raw.span.start() as usize..raw.span.end() as usize],
                    ),
                );
                previous_end = raw.span.end();
                tokens.push(token);

                let xml_literal_ended = xml.update_token(
                    raw.kind,
                    &source[raw.span.start() as usize..raw.span.end() as usize],
                );
                if xml_literal_ended {
                    previous_kind = Some(TokenKind::Identifier);
                    previous_opens_indentation = false;
                }

                if has_line_break && is_closing_delimiter(raw.kind) {
                    close_regions_after_delimiter(
                        &mut tokens,
                        &mut indentation_stack,
                        &indentation,
                        raw.span.end(),
                    )?;
                }
                trivia.clear();

                if raw.kind == RawTokenKind::Eof {
                    while indentation_stack.len() > 1 {
                        crate::controlled::check(control)?;
                        indentation_stack.pop();
                        tokens.insert(
                            tokens.len() - 1,
                            Token::new(
                                TokenKind::Outdent,
                                TextRange::new(raw.span.start(), raw.span.start())?,
                            ),
                        );
                    }
                }
            }
        }
    }

    let mut tokens = TokenBuffer::from(tokens);
    classify_end_markers(source, &mut tokens);
    crate::controlled::check(control)?;
    Ok(tokens)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LayoutRegionOwner {
    Root,
    Implicit,
    MatchCases,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct IndentWidth<'source> {
    prefix: &'source str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IndentOrdering {
    Less,
    Equal,
    Greater,
    Incomparable,
}

impl<'source> IndentWidth<'source> {
    fn empty() -> Self {
        Self { prefix: "" }
    }

    fn from_prefix(prefix: &'source str) -> Self {
        Self { prefix }
    }

    fn ordering(&self, other: &Self) -> IndentOrdering {
        if self.prefix == other.prefix {
            IndentOrdering::Equal
        } else if other.prefix.starts_with(self.prefix) {
            IndentOrdering::Less
        } else if self.prefix.starts_with(other.prefix) {
            IndentOrdering::Greater
        } else {
            IndentOrdering::Incomparable
        }
    }

    fn is_prefix_of(&self, other: &Self) -> bool {
        matches!(
            self.ordering(other),
            IndentOrdering::Less | IndentOrdering::Equal
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct LayoutRegion<'source> {
    indentation: IndentWidth<'source>,
    owner: LayoutRegionOwner,
}

impl<'source> LayoutRegion<'source> {
    fn root() -> Self {
        Self {
            indentation: IndentWidth::empty(),
            owner: LayoutRegionOwner::Root,
        }
    }

    fn implicit(indentation: &IndentWidth<'source>) -> Self {
        Self {
            indentation: *indentation,
            owner: LayoutRegionOwner::Implicit,
        }
    }

    fn match_cases(indentation: &IndentWidth<'source>) -> Self {
        Self {
            indentation: *indentation,
            owner: LayoutRegionOwner::MatchCases,
        }
    }
}

struct IndentationTransition<'a> {
    indentation: IndentWidth<'a>,
    previous_kind: Option<TokenKind>,
    previous_opens_indentation: bool,
    current_kind: RawTokenKind,
    leading_infix: bool,
    case_guard_candidate: bool,
    case_arrow_candidate: bool,
    offset: u32,
}

fn adjust_indentation<'source>(
    tokens: &mut Vec<Token>,
    stack: &mut Vec<LayoutRegion<'source>>,
    transition: IndentationTransition<'source>,
) -> Result<bool, TextRangeError> {
    let IndentationTransition {
        ref indentation,
        previous_kind,
        previous_opens_indentation,
        current_kind,
        leading_infix,
        case_guard_candidate,
        case_arrow_candidate,
        offset,
    } = transition;
    let mut closed_same_indent_case = false;
    let current = stack
        .last()
        .map(|region| region.indentation)
        .unwrap_or_else(IndentWidth::empty);
    if current == *indentation {
        if opens_match_case_region(previous_kind, current_kind) {
            stack.push(LayoutRegion::match_cases(indentation));
            tokens.push(Token::new(
                TokenKind::Indent,
                TextRange::new(offset, offset)?,
            ));
        } else if current_kind != RawTokenKind::Keyword(HardKeyword::Case)
            && !case_guard_candidate
            && !case_arrow_candidate
            && stack
                .last()
                .is_some_and(|region| region.owner == LayoutRegionOwner::MatchCases)
        {
            stack.pop();
            tokens.push(Token::new(
                TokenKind::Outdent,
                TextRange::new(offset, offset)?,
            ));
            closed_same_indent_case = true;
        }
        return Ok(closed_same_indent_case);
    }

    if leading_infix {
        return Ok(false);
    }

    if current.is_prefix_of(indentation)
        && opens_indentation(previous_kind, previous_opens_indentation)
    {
        stack.push(if opens_match_case_region(previous_kind, current_kind) {
            LayoutRegion::match_cases(indentation)
        } else {
            LayoutRegion::implicit(indentation)
        });
        tokens.push(Token::new(
            TokenKind::Indent,
            TextRange::new(offset, offset)?,
        ));
        return Ok(false);
    }

    while stack.len() > 1 {
        let current = stack
            .last()
            .map(|region| region.indentation)
            .unwrap_or_else(IndentWidth::empty);
        if current.is_prefix_of(indentation) {
            if current == *indentation
                && current_kind != RawTokenKind::Keyword(HardKeyword::Case)
                && !case_guard_candidate
                && !case_arrow_candidate
                && stack
                    .last()
                    .is_some_and(|region| region.owner == LayoutRegionOwner::MatchCases)
            {
                stack.pop();
                tokens.push(Token::new(
                    TokenKind::Outdent,
                    TextRange::new(offset, offset)?,
                ));
                closed_same_indent_case = true;
            }
            break;
        }
        stack.pop();
        tokens.push(Token::new(
            TokenKind::Outdent,
            TextRange::new(offset, offset)?,
        ));
    }

    Ok(closed_same_indent_case)
}

fn opens_match_case_region(previous_kind: Option<TokenKind>, current_kind: RawTokenKind) -> bool {
    matches!(
        (previous_kind, current_kind),
        (
            Some(TokenKind::Keyword(HardKeyword::Match | HardKeyword::Catch)),
            RawTokenKind::Keyword(HardKeyword::Case)
        )
    )
}

fn current_case_has_arrow(source: &str, tokens: &[Token]) -> bool {
    let Some(case_index) = tokens
        .iter()
        .rposition(|token| token.kind == TokenKind::Keyword(HardKeyword::Case))
    else {
        return false;
    };

    tokens[case_index + 1..].iter().any(|token| {
        token.kind == TokenKind::Operator
            && matches!(
                source.get(token.span.start() as usize..token.span.end() as usize),
                Some("=>" | "⇒")
            )
    })
}

fn close_regions_after_delimiter(
    tokens: &mut Vec<Token>,
    stack: &mut Vec<LayoutRegion>,
    indentation: &IndentWidth,
    offset: u32,
) -> Result<(), TextRangeError> {
    while stack.len() > 1 {
        let Some(region) = stack.last() else {
            break;
        };
        if region.owner == LayoutRegionOwner::Root || region.indentation.is_prefix_of(indentation) {
            break;
        }
        stack.pop();
        tokens.push(Token::new(
            TokenKind::Outdent,
            TextRange::new(offset, offset)?,
        ));
    }
    Ok(())
}

fn has_incomparable_indentation(stack: &[LayoutRegion], indentation: &IndentWidth) -> bool {
    let Some(current) = stack.last().map(|region| &region.indentation) else {
        return false;
    };
    current.ordering(indentation) == IndentOrdering::Incomparable
}

fn opens_indentation(kind: Option<TokenKind>, operator: bool) -> bool {
    if operator {
        return true;
    }
    matches!(
        kind,
        Some(TokenKind::Keyword(
            HardKeyword::Then
                | HardKeyword::Else
                | HardKeyword::Do
                | HardKeyword::Try
                | HardKeyword::Catch
                | HardKeyword::Finally
                | HardKeyword::For
                | HardKeyword::While
                | HardKeyword::Match
                | HardKeyword::With
                | HardKeyword::Yield
                | HardKeyword::Return
                | HardKeyword::Throw
        ))
    )
}

fn is_layout_operator(kind: TokenKind, spelling: &str) -> bool {
    matches!(kind, TokenKind::Operator) && matches!(spelling, "=" | "=>" | "⇒" | "<-" | "←")
}

fn can_end_statement(kind: Option<TokenKind>) -> bool {
    matches!(
        kind,
        Some(
            TokenKind::Identifier
                | TokenKind::BackquotedIdentifier
                | TokenKind::QuoteId
                | TokenKind::CharLiteral
                | TokenKind::IntegerLiteral
                | TokenKind::DecimalLiteral
                | TokenKind::ExponentLiteral
                | TokenKind::LongLiteral
                | TokenKind::FloatLiteral
                | TokenKind::DoubleLiteral
                | TokenKind::StringLiteral
                | TokenKind::StringPart
                | TokenKind::Operator
                | TokenKind::Punctuation(
                    Punctuation::RightParen | Punctuation::RightBracket | Punctuation::RightBrace
                )
                | TokenKind::Keyword(
                    HardKeyword::This
                        | HardKeyword::Super
                        | HardKeyword::Null
                        | HardKeyword::True
                        | HardKeyword::False
                        | HardKeyword::Type
                        | HardKeyword::Return
                        | HardKeyword::Given
                        | HardKeyword::End
                )
                | TokenKind::EndMarker
        )
    )
}

fn can_start_statement(kind: RawTokenKind) -> bool {
    !matches!(
        kind,
        RawTokenKind::Eof
            | RawTokenKind::Error
            | RawTokenKind::Keyword(HardKeyword::Do)
            | RawTokenKind::Operator
            | RawTokenKind::Punctuation(
                Punctuation::Comma
                    | Punctuation::Semicolon
                    | Punctuation::Dot
                    | Punctuation::RightParen
                    | Punctuation::RightBracket
                    | Punctuation::RightBrace
            )
    )
}

fn can_start_statement_or_annotation(source: &str, token: &RawToken) -> bool {
    can_start_statement(token.kind) || is_annotation_operator(source, token)
}

fn is_annotation_operator(source: &str, token: &RawToken) -> bool {
    token.kind == RawTokenKind::Operator
        && source.get(token.span.start() as usize..token.span.end() as usize) == Some("@")
}

fn can_start_statement_kind(kind: TokenKind) -> bool {
    !matches!(
        kind,
        TokenKind::Eof
            | TokenKind::Error
            | TokenKind::Operator
            | TokenKind::Keyword(HardKeyword::Do)
            | TokenKind::Punctuation(
                Punctuation::Comma
                    | Punctuation::Semicolon
                    | Punctuation::Dot
                    | Punctuation::RightParen
                    | Punctuation::RightBracket
                    | Punctuation::RightBrace
            )
    )
}

fn suppresses_statement_separator_kind(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Keyword(
            HardKeyword::Then
                | HardKeyword::With
                | HardKeyword::Else
                | HardKeyword::Catch
                | HardKeyword::Finally
                | HardKeyword::Yield
        )
    )
}

fn is_leading_infix_tokens(
    source: &str,
    lines: &IndentationIndex,
    tokens: &TokenBuffer,
    previous_index: usize,
    current_index: usize,
    body_indent: &IndentWidth,
) -> bool {
    let previous = &tokens[previous_index];
    let current = &tokens[current_index];
    if !matches!(
        current.kind,
        TokenKind::Operator | TokenKind::BackquotedIdentifier
    ) || !can_end_statement(Some(previous.kind))
        || has_blank_line(source, previous.span.end(), current.span.start())
    {
        return false;
    }
    let Some(next) = next_real_token(tokens, current_index) else {
        return false;
    };
    let starts_prefix_rhs = next.kind == TokenKind::Operator
        && is_prefix_operator(source, next.span)
        && next_real_token(tokens, current_index + 1).is_some_and(|operand| {
            can_start_simple_expr_kind(operand.kind)
                && !has_source_line_break(source, next.span.end(), operand.span.start())
        });
    // Dotty only treats a leading symbolic/backquoted name as an infix
    // operator when whitespace follows it. Without this check, a line such
    // as `!second` would be joined to the preceding expression instead of
    // starting a new expression with the prefix operator `!`.
    if !whitespace_follows_operator(source, current.span)
        || !(can_start_statement_kind(next.kind) || starts_prefix_rhs)
    {
        return false;
    }
    let previous_indent = lines.at(source, previous.span.end().saturating_sub(1));
    let operator_indent = lines.at(source, current.span.start());
    let next_indent = lines.at(source, next.span.start());
    if has_source_line_break(source, current.span.end(), next.span.start())
        && !operator_indent.is_prefix_of(&next_indent)
    {
        return false;
    }
    previous_indent.is_prefix_of(&operator_indent) || operator_indent == *body_indent
}

fn is_unspaced_prefix_expr(source: &str, tokens: &TokenBuffer, operator_index: usize) -> bool {
    let operator = &tokens[operator_index];
    if operator.kind != TokenKind::Operator
        || !matches!(
            &source[operator.span.start() as usize..operator.span.end() as usize],
            "-" | "+" | "~" | "!"
        )
    {
        return false;
    }
    let Some(operand) = next_real_token(tokens, operator_index) else {
        return false;
    };
    source[operator.span.end() as usize..operand.span.start() as usize].is_empty()
        && can_start_simple_expr_kind(operand.kind)
}

fn can_start_simple_expr_kind(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Identifier
            | TokenKind::BackquotedIdentifier
            | TokenKind::Quote
            | TokenKind::XmlStart
            | TokenKind::CharLiteral
            | TokenKind::IntegerLiteral
            | TokenKind::DecimalLiteral
            | TokenKind::ExponentLiteral
            | TokenKind::LongLiteral
            | TokenKind::FloatLiteral
            | TokenKind::DoubleLiteral
            | TokenKind::StringLiteral
            | TokenKind::InterpolationId
            | TokenKind::Keyword(
                HardKeyword::This
                    | HardKeyword::Null
                    | HardKeyword::New
                    | HardKeyword::Super
                    | HardKeyword::True
                    | HardKeyword::False
            )
            | TokenKind::Punctuation(Punctuation::LeftParen | Punctuation::LeftBrace)
    )
}

fn can_start_simple_expr_raw(kind: RawTokenKind) -> bool {
    matches!(
        kind,
        RawTokenKind::Identifier
            | RawTokenKind::BackquotedIdentifier
            | RawTokenKind::Quote
            | RawTokenKind::XmlStart
            | RawTokenKind::CharLiteral
            | RawTokenKind::IntegerLiteral
            | RawTokenKind::DecimalLiteral
            | RawTokenKind::ExponentLiteral
            | RawTokenKind::LongLiteral
            | RawTokenKind::FloatLiteral
            | RawTokenKind::DoubleLiteral
            | RawTokenKind::StringLiteral
            | RawTokenKind::InterpolationId
            | RawTokenKind::Keyword(
                HardKeyword::This
                    | HardKeyword::Null
                    | HardKeyword::New
                    | HardKeyword::Super
                    | HardKeyword::True
                    | HardKeyword::False
            )
            | RawTokenKind::Punctuation(Punctuation::LeftParen | Punctuation::LeftBrace)
    )
}

fn suppresses_statement_separator(kind: RawTokenKind) -> bool {
    matches!(
        kind,
        RawTokenKind::Keyword(
            HardKeyword::Then
                | HardKeyword::With
                | HardKeyword::Else
                | HardKeyword::Catch
                | HardKeyword::Finally
                | HardKeyword::Yield
        )
    )
}

fn has_leading_infix_operand(
    source: &str,
    lines: &IndentationIndex,
    items: &[RawItem],
    item_index: usize,
    current: &RawToken,
    operator_indent: &IndentWidth,
) -> bool {
    if !matches!(
        current.kind,
        RawTokenKind::Operator | RawTokenKind::BackquotedIdentifier
    ) || is_annotation_operator(source, current)
    {
        return false;
    }
    let Some((next_index, next)) = next_raw_token_with_index(items, item_index) else {
        return false;
    };
    let starts_prefix_rhs = next.kind == RawTokenKind::Operator
        && is_prefix_operator(source, next.span)
        && next_raw_token(items, next_index).is_some_and(|operand| {
            can_start_simple_expr_raw(operand.kind)
                && !has_source_line_break(source, next.span.end(), operand.span.start())
        });
    if !can_start_statement(next.kind) && !starts_prefix_rhs {
        return false;
    }

    whitespace_follows_operator(source, current.span)
        && (!has_source_line_break(source, current.span.end(), next.span.start())
            || operator_indent.is_prefix_of(&lines.at(source, next.span.start())))
}

fn whitespace_follows_operator(source: &str, operator: TextRange) -> bool {
    matches!(
        source.as_bytes().get(operator.end() as usize),
        Some(b' ' | b'\t' | b'\r' | b'\n')
    )
}

fn infix_in_region(
    previous_indent: &IndentWidth,
    operator_indent: &IndentWidth,
    layout_stack: &[LayoutRegion],
) -> bool {
    let current_region = layout_stack
        .last()
        .filter(|region| region.owner != LayoutRegionOwner::MatchCases);
    let enclosing_region = layout_stack.iter().rev().nth(1);
    // A leading operator can dedent from a multiline operand back to the
    // enclosing definition's indentation while remaining inside its body.
    previous_indent.is_prefix_of(operator_indent)
        || current_region.is_some_and(|region| region.indentation.is_prefix_of(operator_indent))
        || enclosing_region.is_some_and(|region| {
            region.indentation.is_prefix_of(operator_indent)
                && &region.indentation != operator_indent
        })
        || layout_stack
            .iter()
            .rev()
            .find(|region| region.owner == LayoutRegionOwner::MatchCases)
            .is_some_and(|region| {
                region.indentation.is_prefix_of(operator_indent)
                    && &region.indentation != operator_indent
            })
}

fn is_prefix_operator(source: &str, span: TextRange) -> bool {
    source
        .get(span.start() as usize..span.end() as usize)
        .is_some_and(|spelling| matches!(spelling, "-" | "+" | "~" | "!"))
}

fn next_raw_token(items: &[RawItem], item_index: usize) -> Option<&RawToken> {
    next_raw_token_with_index(items, item_index).map(|(_, token)| token)
}

fn next_raw_token_with_index(items: &[RawItem], item_index: usize) -> Option<(usize, &RawToken)> {
    items[item_index + 1..]
        .iter()
        .enumerate()
        .find_map(|(offset, item)| match item {
            RawItem::Token(token) => Some((item_index + offset + 1, token)),
            RawItem::Trivia(_) => None,
        })
}

fn is_layout_token(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Newline | TokenKind::Newlines | TokenKind::Indent | TokenKind::Outdent
    )
}

fn previous_real_token(tokens: &TokenBuffer, index: usize) -> Option<&Token> {
    tokens
        .range(0..index)
        .rev()
        .find(|token| !is_layout_token(token.kind))
}

fn next_real_token(tokens: &TokenBuffer, index: usize) -> Option<&Token> {
    tokens
        .range(index + 1..tokens.len())
        .find(|token| !is_layout_token(token.kind))
}

fn classify_end_markers(source: &str, tokens: &mut TokenBuffer) {
    for index in 0..tokens.len() {
        if tokens[index].kind != TokenKind::Keyword(HardKeyword::End) {
            continue;
        }

        let starts_line = previous_real_token(tokens, index).is_some_and(|previous| {
            has_source_line_break(source, previous.span.end(), tokens[index].span.start())
        });
        let Some(next) = next_real_token(tokens, index) else {
            tokens[index].kind = TokenKind::Identifier;
            continue;
        };

        let same_line = !has_source_line_break(source, tokens[index].span.end(), next.span.start());
        if !starts_line || !same_line || !is_end_marker_target(next.kind) {
            tokens[index].kind = TokenKind::Identifier;
            continue;
        }

        let line_ends = match next_real_token_after(tokens, index, next) {
            None => true,
            Some(following) if following.kind == TokenKind::Eof => true,
            Some(following) => {
                has_source_line_break(source, next.span.end(), following.span.start())
            }
        };

        tokens[index].kind = if line_ends {
            TokenKind::EndMarker
        } else {
            TokenKind::Identifier
        };
    }
}

fn next_real_token_after<'tokens>(
    tokens: &'tokens TokenBuffer,
    index: usize,
    token: &Token,
) -> Option<&'tokens Token> {
    let token_index = tokens
        .range(index + 1..tokens.len())
        .position(|candidate| std::ptr::eq(candidate, token))?;
    next_real_token(tokens, index + 1 + token_index)
}

fn is_end_marker_target(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Identifier
            | TokenKind::BackquotedIdentifier
            | TokenKind::Operator
            | TokenKind::ColonOp
            | TokenKind::Keyword(
                HardKeyword::If
                    | HardKeyword::For
                    | HardKeyword::While
                    | HardKeyword::Match
                    | HardKeyword::Try
                    | HardKeyword::New
                    | HardKeyword::This
                    | HardKeyword::End
                    | HardKeyword::Given
                    | HardKeyword::Val
                    | HardKeyword::Throw
            )
    )
}

fn update_delimiters(kind: RawTokenKind, parens: &mut u32, brackets: &mut u32, braces: &mut u32) {
    match kind {
        RawTokenKind::Punctuation(Punctuation::LeftParen) => *parens = parens.saturating_add(1),
        RawTokenKind::Punctuation(Punctuation::RightParen) => *parens = parens.saturating_sub(1),
        RawTokenKind::Punctuation(Punctuation::LeftBracket) => {
            *brackets = brackets.saturating_add(1)
        }
        RawTokenKind::Punctuation(Punctuation::RightBracket) => {
            *brackets = brackets.saturating_sub(1)
        }
        RawTokenKind::Punctuation(Punctuation::LeftBrace) => *braces = braces.saturating_add(1),
        RawTokenKind::Punctuation(Punctuation::RightBrace) => *braces = braces.saturating_sub(1),
        _ => {}
    }
}

fn is_closing_delimiter(kind: RawTokenKind) -> bool {
    matches!(
        kind,
        RawTokenKind::Punctuation(
            Punctuation::RightParen | Punctuation::RightBracket | Punctuation::RightBrace
        )
    )
}

fn trivia_has_line_break(source: &str, trivia: &[&Trivia]) -> bool {
    trivia_line_breaks(source, trivia) > 0
}

fn trivia_line_breaks(source: &str, trivia: &[&Trivia]) -> usize {
    trivia
        .iter()
        .map(|item| {
            count_line_breaks(&source[item.span.start() as usize..item.span.end() as usize])
        })
        .sum()
}

fn has_blank_line(source: &str, start: u32, end: u32) -> bool {
    let Some(text) = source.get(start as usize..end as usize) else {
        return false;
    };

    let mut previous_break_end = None;
    let mut characters = text.char_indices().peekable();
    while let Some((offset, character)) = characters.next() {
        if !is_line_break_char(character) {
            continue;
        }

        if previous_break_end.is_some_and(|previous_end| {
            text[previous_end..offset]
                .chars()
                .all(|character| matches!(character, ' ' | '\t'))
        }) {
            return true;
        }

        let mut break_end = offset + character.len_utf8();
        if character == '\r' && characters.peek().is_some_and(|(_, next)| *next == '\n') {
            let (next_offset, next) = characters.next().expect("peeked line-feed exists");
            break_end = next_offset + next.len_utf8();
        }
        previous_break_end = Some(break_end);
    }

    false
}

fn count_line_breaks(text: &str) -> usize {
    let mut count = 0;
    let mut chars = text.chars().peekable();
    while let Some(character) = chars.next() {
        match character {
            '\r' => {
                count += 1;
                if chars.peek() == Some(&'\n') {
                    let _ = chars.next();
                }
            }
            character if is_line_break_char(character) => count += 1,
            _ => {}
        }
    }
    count
}

/// Physical line starts and the end of each leading space/tab prefix.
#[derive(Debug)]
struct IndentationIndex {
    lines: LineIndex,
    prefix_ends: Vec<u32>,
}

impl IndentationIndex {
    #[cfg(test)]
    fn new(source: &str) -> Result<Self, RawLexerError> {
        Self::new_with_control(source, None)
    }

    fn new_with_control(
        source: &str,
        control: Option<&dyn dotty_core::AnalysisControl>,
    ) -> Result<Self, RawLexerError> {
        crate::controlled::check(control)?;
        let lines = LineIndex::new(source)?;
        let mut prefix_ends = Vec::with_capacity(lines.line_count());
        for line in 0..lines.line_count() {
            crate::controlled::check(control)?;
            let start = lines.line_start(line).expect("indexed line");
            let width = source.as_bytes()[start as usize..]
                .iter()
                .take_while(|byte| matches!(byte, b' ' | b'\t'))
                .count();
            prefix_ends.push(start + width as u32);
        }
        Ok(Self { lines, prefix_ends })
    }

    fn line_start(&self, offset: u32) -> u32 {
        let line = self
            .lines
            .line_of_offset(offset)
            .expect("source token offset");
        self.lines.line_start(line).expect("indexed line")
    }

    fn at<'a>(&self, source: &'a str, offset: u32) -> IndentWidth<'a> {
        let offset = offset.min(source.len() as u32);
        // A feedback offset between CR and LF is already past the CR, but
        // no bytes of the following line's indentation have been consumed.
        if offset > 0 && source.as_bytes()[offset as usize - 1..].starts_with(b"\r\n") {
            return IndentWidth::empty();
        }
        let line = self
            .lines
            .line_of_offset(offset)
            .expect("clamped source offset");
        let start = self.lines.line_start(line).expect("indexed line");
        let end = self.prefix_ends[line].min(offset);
        // Only ASCII whitespace lies between start and end, including when
        // a caller supplies the final byte of a multibyte token.
        IndentWidth::from_prefix(&source[start as usize..end as usize])
    }
}

fn has_source_line_break(source: &str, start: u32, end: u32) -> bool {
    start < end && count_line_breaks(&source[start as usize..end as usize]) > 0
}

fn to_token_kind(kind: RawTokenKind, previous: Option<TokenKind>) -> TokenKind {
    match kind {
        RawTokenKind::Error => TokenKind::Error,
        RawTokenKind::Eof => TokenKind::Eof,
        RawTokenKind::Identifier => TokenKind::Identifier,
        RawTokenKind::BackquotedIdentifier => TokenKind::BackquotedIdentifier,
        RawTokenKind::Quote => TokenKind::Quote,
        RawTokenKind::QuoteId => TokenKind::QuoteId,
        RawTokenKind::XmlStart => TokenKind::XmlStart,
        RawTokenKind::Operator => TokenKind::Operator,
        RawTokenKind::Keyword(keyword) => TokenKind::Keyword(keyword),
        RawTokenKind::Punctuation(Punctuation::Colon) => {
            if matches!(
                previous,
                Some(
                    TokenKind::Identifier
                        | TokenKind::BackquotedIdentifier
                        | TokenKind::Keyword(
                            HardKeyword::This | HardKeyword::Super | HardKeyword::New,
                        )
                        | TokenKind::Punctuation(
                            Punctuation::RightParen | Punctuation::RightBracket
                        )
                )
            ) {
                TokenKind::ColonFollow
            } else {
                TokenKind::ColonOp
            }
        }
        RawTokenKind::Punctuation(punctuation) => TokenKind::Punctuation(punctuation),
        RawTokenKind::CharLiteral => TokenKind::CharLiteral,
        RawTokenKind::IntegerLiteral => TokenKind::IntegerLiteral,
        RawTokenKind::DecimalLiteral => TokenKind::DecimalLiteral,
        RawTokenKind::ExponentLiteral => TokenKind::ExponentLiteral,
        RawTokenKind::LongLiteral => TokenKind::LongLiteral,
        RawTokenKind::FloatLiteral => TokenKind::FloatLiteral,
        RawTokenKind::DoubleLiteral => TokenKind::DoubleLiteral,
        RawTokenKind::StringLiteral => TokenKind::StringLiteral,
        RawTokenKind::InterpolationId => TokenKind::InterpolationId,
        RawTokenKind::StringPart => TokenKind::StringPart,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::XmlIssue;

    fn xml_issue(diagnostic: &LexerDiagnostic) -> &XmlIssue {
        match diagnostic.issue() {
            LexerIssue::Xml(issue) => issue,
            other => panic!("expected XML diagnostic, got {other:?}"),
        }
    }

    fn kinds(source: &str) -> Vec<TokenKind> {
        ContextualScanner::new(source)
            .expect("source should scan")
            .tokens()
            .iter()
            .map(|token| token.kind)
            .collect()
    }

    #[test]
    fn indexed_indentation_preserves_prefixes_at_byte_offsets() {
        let source = " \tλ\r\n\t x\u{000c}  z\r y\n";
        let lines = IndentationIndex::new(source).unwrap();
        for (offset, prefix) in [
            (0, ""),
            (1, " "),
            (3, " \t"),
            (5, ""),
            (6, ""),
            (7, "\t"),
            (8, "\t "),
            (10, ""),
            (12, "  "),
            (15, " "),
            (u32::MAX, ""),
        ] {
            assert_eq!(lines.at(source, offset).prefix, prefix, "offset {offset}");
        }
    }

    #[test]
    fn indentation_width_orders_strict_prefixes() {
        let shallow = IndentWidth::from_prefix("  ");
        let deep = IndentWidth::from_prefix("    ");

        assert_eq!(shallow.ordering(&deep), IndentOrdering::Less);
        assert_eq!(deep.ordering(&shallow), IndentOrdering::Greater);
    }

    #[test]
    fn indentation_width_treats_equal_prefixes_as_equal() {
        let first = IndentWidth::from_prefix("\t\t");
        let second = IndentWidth::from_prefix("\t\t");

        assert_eq!(first.ordering(&second), IndentOrdering::Equal);
    }

    #[test]
    fn indentation_width_does_not_expand_tabs_to_fixed_columns() {
        let spaces = IndentWidth::from_prefix("    ");
        let tab = IndentWidth::from_prefix("\t");

        assert_eq!(spaces.ordering(&tab), IndentOrdering::Incomparable);
        assert_eq!(tab.ordering(&spaces), IndentOrdering::Incomparable);
    }

    #[test]
    fn indentation_width_orders_tab_prefixed_extensions_by_prefix() {
        let shallow = IndentWidth::from_prefix("\t\t");
        let deep = IndentWidth::from_prefix("\t\t ");

        assert_eq!(shallow.ordering(&deep), IndentOrdering::Less);
    }

    #[test]
    fn delimiter_closed_indent_does_not_absorb_a_later_outdent() {
        let mut scanner = ContextualScanner::new("          ").expect("source should scan");
        scanner.tokens = [
            (TokenKind::Indent, 0),
            (TokenKind::Indent, 2),
            (TokenKind::Indent, 4),
            (TokenKind::Outdent, 6),
            (TokenKind::Identifier, 8),
        ]
        .into_iter()
        .map(|(kind, offset)| {
            Token::new(
                kind,
                TextRange::new(offset, offset).expect("synthetic range is valid"),
            )
        })
        .collect::<Vec<_>>()
        .into();
        scanner.delimiter_closed_indents.push(4);

        assert_eq!(scanner.innermost_open_indent_offset(4), Some(0));
    }

    fn next_event_value(seed: &mut u64) -> u64 {
        *seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        *seed
    }

    fn for_deterministic_event_sequence(
        mut assertion: impl FnMut(usize, &str, &mut ContextualScanner),
    ) {
        let sources = [
            "",
            "value",
            "root:\n  child:\nback",
            "if ready then\n  run()",
            "value + : next",
            "<root>{value}</root>",
        ];
        let mut seed = 0x5CA_77E_u64;

        for case in 0..1_024 {
            let source = sources[(next_event_value(&mut seed) as usize) % sources.len()];
            let mut scanner = ContextualScanner::new(source)
                .unwrap_or_else(|error| panic!("scanner rejected case {case}: {error}"));

            for _ in 0..64 {
                match next_event_value(&mut seed) % 7 {
                    0 => scanner.advance(),
                    1 => {
                        let _ = scanner.next();
                    }
                    2 => {
                        let _ = scanner.lookahead((next_event_value(&mut seed) as usize) % 16);
                    }
                    3 => scanner.observe(ScannerEvent::Indented),
                    4 => scanner.observe(ScannerEvent::Outdented),
                    5 => scanner.observe(ScannerEvent::ArrowIndented),
                    _ => scanner.observe(ScannerEvent::ColonEol { in_template: false }),
                }
            }

            assertion(case, source, &mut scanner);
        }
    }

    fn layout_kinds(source: &str) -> Vec<TokenKind> {
        kinds(source)
            .into_iter()
            .filter(|kind| is_layout_token(*kind))
            .collect()
    }

    fn assert_newline_after_xml_literal(source: &str) {
        let tokens = kinds(source);
        let newline = tokens
            .iter()
            .position(|kind| *kind == TokenKind::Newline)
            .expect("XML literal should end with a newline separator");

        assert_eq!(
            tokens.get(newline + 1),
            Some(&TokenKind::Keyword(HardKeyword::Val))
        );
    }

    #[test]
    fn maps_raw_tokens_to_shared_parser_kinds() {
        assert_eq!(
            kinds("val answer = 42"),
            vec![
                TokenKind::Keyword(HardKeyword::Val),
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::IntegerLiteral,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn next_yields_eof_once_and_then_stops() {
        let mut scanner = ContextualScanner::new("value").expect("source should scan");
        let mut observed = Vec::new();

        while let Some(token) = scanner.next() {
            observed.push(token.kind);
        }

        assert_eq!(observed, vec![TokenKind::Identifier, TokenKind::Eof]);
        assert!(scanner.next().is_none());
    }

    #[test]
    fn lookahead_beyond_eof_clamps_to_the_eof_token() {
        let mut scanner = ContextualScanner::new("value").expect("source should scan");

        assert_eq!(scanner.lookahead(0).kind, TokenKind::Identifier);
        assert_eq!(scanner.lookahead(1).kind, TokenKind::Eof);
        assert_eq!(scanner.lookahead(usize::MAX).kind, TokenKind::Eof);
    }

    #[test]
    fn advance_does_not_move_past_eof() {
        let mut scanner = ContextualScanner::new("value").expect("source should scan");

        scanner.advance();
        assert_eq!(scanner.current().kind, TokenKind::Eof);
        scanner.advance();
        assert_eq!(scanner.current().kind, TokenKind::Eof);
    }

    #[test]
    fn deterministic_parser_event_sequences_always_reach_eof() {
        for_deterministic_event_sequence(|case, source, scanner| {
            while scanner.next().is_some() {}
            assert_eq!(
                scanner.current().kind,
                TokenKind::Eof,
                "event sequence {case} did not end at EOF for {source:?}"
            );
            assert!(scanner.next().is_none());
        });
    }

    #[test]
    fn deterministic_parser_event_sequences_keep_token_spans_bounded() {
        for_deterministic_event_sequence(|case, source, scanner| {
            for token in scanner.tokens() {
                assert!(
                    token.span.start() <= token.span.end()
                        && token.span.end() <= source.len() as u32,
                    "event sequence {case} produced an invalid span for {source:?}"
                );
            }
        });
    }

    #[test]
    fn separates_statements_after_a_legacy_quoted_identifier() {
        assert_eq!(
            kinds("val first = 'foo\nval second = 1"),
            vec![
                TokenKind::Keyword(HardKeyword::Val),
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::QuoteId,
                TokenKind::Newline,
                TokenKind::Keyword(HardKeyword::Val),
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::IntegerLiteral,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn maps_quote_markers_to_parser_facing_tokens() {
        assert_eq!(
            kinds("'{ 1 }"),
            vec![
                TokenKind::Quote,
                TokenKind::Punctuation(Punctuation::LeftBrace),
                TokenKind::IntegerLiteral,
                TokenKind::Punctuation(Punctuation::RightBrace),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn maps_xml_start_to_a_parser_facing_token() {
        assert_eq!(
            kinds("val xml = <tag>"),
            vec![
                TokenKind::Keyword(HardKeyword::Val),
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::XmlStart,
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn keeps_xml_namespace_separators_as_operators() {
        assert_eq!(
            kinds(r#"val xml = <ns:item xml:lang="en"/>"#),
            vec![
                TokenKind::Keyword(HardKeyword::Val),
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::XmlStart,
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::Identifier,
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::StringLiteral,
                TokenKind::Operator,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn separates_after_a_closed_xml_literal() {
        assert_eq!(
            kinds("val xml = <tag></tag>\nval next = 1"),
            vec![
                TokenKind::Keyword(HardKeyword::Val),
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::XmlStart,
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::Newline,
                TokenKind::Keyword(HardKeyword::Val),
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::IntegerLiteral,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn separates_after_a_self_closing_xml_literal() {
        assert_eq!(
            kinds("val xml = <tag/>\nval next = 1"),
            vec![
                TokenKind::Keyword(HardKeyword::Val),
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::XmlStart,
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::Newline,
                TokenKind::Keyword(HardKeyword::Val),
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::IntegerLiteral,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn separates_after_a_nested_xml_literal() {
        assert_eq!(
            kinds("val xml = <root><child/></root>\nval next = 1"),
            vec![
                TokenKind::Keyword(HardKeyword::Val),
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::XmlStart,
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::Newline,
                TokenKind::Keyword(HardKeyword::Val),
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::IntegerLiteral,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn separates_after_xml_with_attributes() {
        assert_newline_after_xml_literal(
            "val xml = <item id=\"x\" enabled={flag}>text</item>\nval next = 1",
        );
    }

    #[test]
    fn separates_after_xml_with_a_comment() {
        assert_newline_after_xml_literal(
            "val xml = <root><!-- comment --><x></x></root>\nval next = 1",
        );
    }

    #[test]
    fn separates_after_xml_with_cdata() {
        assert_newline_after_xml_literal("val xml = <root><![CDATA[text]]></root>\nval next = 1");
    }

    #[test]
    fn classifies_colon_after_an_identifier_as_colon_follow() {
        assert_eq!(
            kinds("value: Int"),
            vec![
                TokenKind::Identifier,
                TokenKind::ColonFollow,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn classifies_colon_after_this_as_colon_follow() {
        assert_eq!(
            kinds("this: T"),
            vec![
                TokenKind::Keyword(HardKeyword::This),
                TokenKind::ColonFollow,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn classifies_colon_after_super_as_colon_follow() {
        assert_eq!(
            kinds("super: T"),
            vec![
                TokenKind::Keyword(HardKeyword::Super),
                TokenKind::ColonFollow,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn classifies_colon_after_new_as_colon_follow() {
        assert_eq!(
            kinds("new: T"),
            vec![
                TokenKind::Keyword(HardKeyword::New),
                TokenKind::ColonFollow,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn classifies_colon_after_an_operator_as_colon_op() {
        assert_eq!(
            kinds("+ : Int"),
            vec![
                TokenKind::Operator,
                TokenKind::ColonOp,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn fuses_case_class_and_case_object_declarations() {
        assert_eq!(
            kinds("case class Foo\ncase object Bar"),
            vec![
                TokenKind::CaseClass,
                TokenKind::Identifier,
                TokenKind::Newline,
                TokenKind::CaseObject,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn fuses_repeated_declarations_with_exact_source_ranges() {
        let source = "case /* doc */ class C\ncase object D\ncase\nclass E";
        let scanner = ContextualScanner::new(source).unwrap();
        let declarations: Vec<_> = scanner
            .tokens()
            .iter()
            .filter(|token| {
                matches!(
                    token.kind,
                    TokenKind::CaseClass
                        | TokenKind::CaseObject
                        | TokenKind::Keyword(HardKeyword::Case | HardKeyword::Class)
                )
            })
            .map(|token| (token.kind, token.span.start(), token.span.end()))
            .collect();
        assert_eq!(
            declarations,
            [
                (TokenKind::CaseClass, 0, 20),
                (TokenKind::CaseObject, 23, 34),
                (TokenKind::CaseClass, 37, 47),
            ]
        );
    }

    #[test]
    fn fuses_case_and_class_across_a_line_break() {
        assert_eq!(
            kinds("case\nclass Foo"),
            vec![TokenKind::CaseClass, TokenKind::Identifier, TokenKind::Eof,]
        );
    }

    #[test]
    fn fuses_case_and_object_across_a_line_break() {
        assert_eq!(
            kinds("case\nobject Foo"),
            vec![TokenKind::CaseObject, TokenKind::Identifier, TokenKind::Eof,]
        );
    }

    #[test]
    fn fuses_case_and_class_across_a_multiline_comment() {
        assert_eq!(
            kinds("case /* comment\n*/ class Foo"),
            vec![TokenKind::CaseClass, TokenKind::Identifier, TokenKind::Eof,]
        );
    }

    #[test]
    fn recognizes_an_end_marker_at_the_start_of_a_line() {
        assert_eq!(
            kinds("if ready then\n  run()\nend if"),
            vec![
                TokenKind::Keyword(HardKeyword::If),
                TokenKind::Identifier,
                TokenKind::Keyword(HardKeyword::Then),
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Outdent,
                TokenKind::Newline,
                TokenKind::EndMarker,
                TokenKind::Keyword(HardKeyword::If),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn keeps_end_as_an_identifier_at_the_start_of_the_source() {
        assert_eq!(
            kinds("end if"),
            vec![
                TokenKind::Identifier,
                TokenKind::Keyword(HardKeyword::If),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn keeps_end_as_an_identifier_after_leading_blank_lines() {
        assert_eq!(
            kinds("\n\nend if"),
            vec![
                TokenKind::Identifier,
                TokenKind::Keyword(HardKeyword::If),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn recognizes_an_end_marker_for_a_given_declaration() {
        assert_eq!(
            kinds("value\nend given"),
            vec![
                TokenKind::Identifier,
                TokenKind::Newline,
                TokenKind::EndMarker,
                TokenKind::Keyword(HardKeyword::Given),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn recognizes_an_end_marker_for_a_method_named_end() {
        assert_eq!(
            kinds("value\nend end"),
            vec![
                TokenKind::Identifier,
                TokenKind::Newline,
                TokenKind::EndMarker,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn recognizes_an_end_marker_before_a_trailing_line_comment() {
        assert_eq!(
            kinds("value\nend if // trailing comment\nnext"),
            vec![
                TokenKind::Identifier,
                TokenKind::Newline,
                TokenKind::EndMarker,
                TokenKind::Keyword(HardKeyword::If),
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn recognizes_an_end_marker_after_a_multiline_comment() {
        assert_eq!(
            kinds("value /* multiline\ncomment */\nend if\nnext"),
            vec![
                TokenKind::Identifier,
                TokenKind::Newlines,
                TokenKind::EndMarker,
                TokenKind::Keyword(HardKeyword::If),
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn recognizes_an_end_marker_inside_braces() {
        assert_eq!(
            kinds("{\n  value\n  end if\n}"),
            vec![
                TokenKind::Punctuation(Punctuation::LeftBrace),
                TokenKind::Identifier,
                TokenKind::Newline,
                TokenKind::EndMarker,
                TokenKind::Keyword(HardKeyword::If),
                TokenKind::Punctuation(Punctuation::RightBrace),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn recognizes_an_end_marker_when_a_comment_splits_the_marker() {
        assert_eq!(
            kinds("value\nend /* comment */ if\nnext"),
            vec![
                TokenKind::Identifier,
                TokenKind::Newline,
                TokenKind::EndMarker,
                TokenKind::Keyword(HardKeyword::If),
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn closes_nested_regions_before_their_end_markers() {
        assert_eq!(
            kinds(
                "if outer then\n  if inner then\n    inner_value\n  end if\n  after_inner()\nend if\nafter_outer()"
            ),
            vec![
                TokenKind::Keyword(HardKeyword::If),
                TokenKind::Identifier,
                TokenKind::Keyword(HardKeyword::Then),
                TokenKind::Indent,
                TokenKind::Keyword(HardKeyword::If),
                TokenKind::Identifier,
                TokenKind::Keyword(HardKeyword::Then),
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Outdent,
                TokenKind::Newline,
                TokenKind::EndMarker,
                TokenKind::Keyword(HardKeyword::If),
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Outdent,
                TokenKind::Newline,
                TokenKind::EndMarker,
                TokenKind::Keyword(HardKeyword::If),
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn recognizes_an_identifier_as_an_end_marker_target() {
        assert_eq!(
            kinds("value\nend method"),
            vec![
                TokenKind::Identifier,
                TokenKind::Newline,
                TokenKind::EndMarker,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn recognizes_a_symbolic_method_as_an_end_marker_target() {
        assert_eq!(
            kinds("value\nend =?="),
            vec![
                TokenKind::Identifier,
                TokenKind::Newline,
                TokenKind::EndMarker,
                TokenKind::Operator,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn recognizes_for_as_an_end_marker_target() {
        assert_eq!(
            kinds("value\nend for"),
            vec![
                TokenKind::Identifier,
                TokenKind::Newline,
                TokenKind::EndMarker,
                TokenKind::Keyword(HardKeyword::For),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn recognizes_while_as_an_end_marker_target() {
        assert_eq!(
            kinds("value\nend while"),
            vec![
                TokenKind::Identifier,
                TokenKind::Newline,
                TokenKind::EndMarker,
                TokenKind::Keyword(HardKeyword::While),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn recognizes_match_as_an_end_marker_target() {
        assert_eq!(
            kinds("value\nend match"),
            vec![
                TokenKind::Identifier,
                TokenKind::Newline,
                TokenKind::EndMarker,
                TokenKind::Keyword(HardKeyword::Match),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn recognizes_try_as_an_end_marker_target() {
        assert_eq!(
            kinds("value\nend try"),
            vec![
                TokenKind::Identifier,
                TokenKind::Newline,
                TokenKind::EndMarker,
                TokenKind::Keyword(HardKeyword::Try),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn inserts_a_newline_after_an_end_given_before_the_next_statement() {
        assert_eq!(
            kinds("value\nend given\nnext"),
            vec![
                TokenKind::Identifier,
                TokenKind::Newline,
                TokenKind::EndMarker,
                TokenKind::Keyword(HardKeyword::Given),
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn does_not_insert_a_newline_after_an_end_new_before_the_next_statement() {
        assert_eq!(
            kinds("value\nend new\nnext"),
            vec![
                TokenKind::Identifier,
                TokenKind::Newline,
                TokenKind::EndMarker,
                TokenKind::Keyword(HardKeyword::New),
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn recognizes_new_as_an_end_marker_target() {
        assert_eq!(
            kinds("value\nend new"),
            vec![
                TokenKind::Identifier,
                TokenKind::Newline,
                TokenKind::EndMarker,
                TokenKind::Keyword(HardKeyword::New),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn recognizes_this_as_an_end_marker_target() {
        assert_eq!(
            kinds("value\nend this"),
            vec![
                TokenKind::Identifier,
                TokenKind::Newline,
                TokenKind::EndMarker,
                TokenKind::Keyword(HardKeyword::This),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn recognizes_val_as_an_end_marker_target() {
        assert_eq!(
            kinds("value\nend val"),
            vec![
                TokenKind::Identifier,
                TokenKind::Newline,
                TokenKind::EndMarker,
                TokenKind::Keyword(HardKeyword::Val),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn recognizes_throw_as_an_end_marker_target() {
        assert_eq!(
            kinds("value\nend throw"),
            vec![
                TokenKind::Identifier,
                TokenKind::Newline,
                TokenKind::EndMarker,
                TokenKind::Keyword(HardKeyword::Throw),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn does_not_recognize_an_enum_keyword_as_an_end_marker_target() {
        assert_eq!(
            kinds("value\nend enum"),
            vec![
                TokenKind::Identifier,
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Keyword(HardKeyword::Enum),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn inserts_a_newline_after_a_type_keyword() {
        assert_eq!(
            kinds("value\nend type\nnext"),
            vec![
                TokenKind::Identifier,
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Keyword(HardKeyword::Type),
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn inserts_a_newline_after_return() {
        assert_eq!(
            kinds("return\nnext"),
            vec![
                TokenKind::Keyword(HardKeyword::Return),
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn inserts_a_newline_after_standalone_given() {
        assert_eq!(
            kinds("given\nnext"),
            vec![
                TokenKind::Keyword(HardKeyword::Given),
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn suppresses_a_separator_before_then_after_a_blank_line() {
        assert_eq!(
            kinds("value\n\nthen\nnext"),
            vec![
                TokenKind::Identifier,
                TokenKind::Keyword(HardKeyword::Then),
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn suppresses_a_separator_before_with_after_a_blank_line() {
        assert_eq!(
            kinds("value\n\nwith\nnext"),
            vec![
                TokenKind::Identifier,
                TokenKind::Keyword(HardKeyword::With),
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn keeps_end_as_an_identifier_when_used_in_a_declaration() {
        assert_eq!(
            kinds("val end = 1"),
            vec![
                TokenKind::Keyword(HardKeyword::Val),
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::IntegerLiteral,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn keeps_a_standalone_end_as_an_identifier() {
        assert_eq!(
            kinds("end\nnext"),
            vec![
                TokenKind::Identifier,
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Eof
            ]
        );
    }

    #[test]
    fn colon_eol_feedback_reclassifies_colon_and_can_open_indent() {
        let mut scanner = ContextualScanner::new("object Foo:\n  val x = 1").expect("source scans");
        scanner.advance();
        scanner.advance();

        assert_eq!(scanner.current().kind, TokenKind::ColonFollow);
        scanner.observe(ScannerEvent::ColonEol { in_template: false });
        assert_eq!(scanner.current().kind, TokenKind::ColonEol);

        scanner.observe(ScannerEvent::Indented);
        assert_eq!(scanner.lookahead(1).kind, TokenKind::Indent);
        scanner.advance();
        assert_eq!(scanner.current().kind, TokenKind::Indent);
        scanner.advance();
        assert_eq!(scanner.current().kind, TokenKind::Keyword(HardKeyword::Val));
    }

    #[test]
    fn speculative_feedback_updates_the_full_token_view_without_advancing() {
        let source = "object A:\n  val x = 1\nobject B";
        let mut scanner = ContextualScanner::new(source).unwrap();
        let mut expected = scanner.tokens().to_vec();
        let first = scanner.current().clone();
        scanner.observe_at(2, ScannerEvent::ColonEol { in_template: true });
        expected[2].kind = TokenKind::ColonEol;
        assert_eq!(scanner.tokens(), expected);
        scanner.observe_at(
            2,
            ScannerEvent::IndentedFrom {
                reference_offset: 0,
            },
        );
        let start = source.find("val").unwrap() as u32;
        expected.insert(
            3,
            Token::new(TokenKind::Indent, TextRange::new(start, start).unwrap()),
        );
        assert_eq!(scanner.position(), 0);
        assert_eq!(scanner.current(), &first);
        assert_eq!(scanner.tokens(), expected);
        assert_eq!(scanner.lookahead(3), &expected[3]);
        assert_eq!(scanner.lookahead(usize::MAX).kind, TokenKind::Eof);
        assert_eq!(scanner.tokens(), expected);

        let next_object = source.find("object B").unwrap() as u32;
        while scanner.current().span.start() < next_object {
            scanner.advance();
        }
        let position = scanner.position();
        scanner.observe(ScannerEvent::OutdentedRegion {
            indent_offset: start,
        });
        expected.insert(
            position,
            Token::new(
                TokenKind::Outdent,
                TextRange::new(next_object, next_object).unwrap(),
            ),
        );
        assert_eq!(scanner.position(), position);
        assert_eq!(scanner.current(), &expected[position]);
        assert_eq!(scanner.tokens(), expected);
        assert_eq!(scanner.next(), Some(&expected[position]));
        assert_eq!(scanner.current(), &expected[position + 1]);
    }

    #[test]
    fn declaration_anchored_indent_opens_a_body_after_a_multiline_parameter_header() {
        let source = "case class Setting[T] (\n  legacyChoices: Option[Seq[?]] = None)(private[Settings] val idx: Int)(using ct: ClassTag[T]):\n  val rendered = idx.toString";
        let colon = source.find("):\n  val").expect("template body colon") as u32 + 1;
        let mut scanner = ContextualScanner::new(source).expect("source scans");
        while scanner.current().span.start() != colon {
            assert_ne!(scanner.current().kind, TokenKind::Eof);
            scanner.advance();
        }

        assert_eq!(scanner.current().kind, TokenKind::ColonFollow);
        scanner.observe(ScannerEvent::ColonEol { in_template: true });
        scanner.observe(ScannerEvent::IndentedFrom {
            reference_offset: 0,
        });

        assert_eq!(scanner.lookahead(1).kind, TokenKind::Indent);
        scanner.advance();
        assert_eq!(scanner.current().kind, TokenKind::Indent);
        scanner.advance();
        assert_eq!(scanner.current().kind, TokenKind::Keyword(HardKeyword::Val));
    }

    #[test]
    fn indented_feedback_after_a_newline_token_opens_a_layout_region() {
        let mut scanner =
            ContextualScanner::new("receiver\n  def method = body").expect("source scans");
        scanner.advance();
        assert_eq!(scanner.current().kind, TokenKind::Newline);

        scanner.observe(ScannerEvent::Indented);

        assert_eq!(scanner.lookahead(1).kind, TokenKind::Indent);
        scanner.advance();
        assert_eq!(scanner.current().kind, TokenKind::Indent);
    }

    #[test]
    fn brace_depth_lookup_matches_source_delimiters_after_layout_feedback() {
        for source in [
            "",
            "} } value match\ncase A => a",
            "{ {} { value match\ncase A => a\n} } after",
            "{\n  value match\n  case A => first\n  after\n}",
            "{\n  value match\n  case A => first\n  after",
            r#"val s = "{}"; val c = '}'; val `}λ{` = 1 /* { */ // }
value match
case A => a"#,
            r#"s"${ { x } }"; value match
case A => a"#,
        ] {
            let mut scanner = ContextualScanner::new(source).unwrap();
            // Populate the index before feedback changes logical token indices.
            scanner.has_open_brace_before(0);
            while scanner.current().kind != TokenKind::Eof {
                if scanner.current().kind == TokenKind::Keyword(HardKeyword::Match) {
                    scanner.observe(ScannerEvent::MatchCasesIndented);
                }
                scanner.advance();
            }
            // Query in reverse order to also exercise lookahead-independent reads.
            for index in (0..scanner.tokens.len()).rev() {
                let expected =
                    scanner
                        .tokens
                        .range(0..index)
                        .fold(0usize, |depth, token| match token.kind {
                            TokenKind::Punctuation(Punctuation::LeftBrace) => depth + 1,
                            TokenKind::Punctuation(Punctuation::RightBrace) => {
                                depth.saturating_sub(1)
                            }
                            _ => depth,
                        });
                assert_eq!(
                    scanner.has_open_brace_before(index),
                    expected > 0,
                    "{source}, token {index}"
                );
            }
        }
    }

    #[test]
    fn match_feedback_opens_same_indent_cases_inside_braces() {
        let source = "{\n  value match\n  case A => first\n  case B => second\n  after\n}";
        let mut scanner = ContextualScanner::new(source).expect("source scans");
        while scanner.current().kind != TokenKind::Keyword(HardKeyword::Match) {
            scanner.advance();
        }

        scanner.observe(ScannerEvent::MatchCasesIndented);

        assert_eq!(scanner.lookahead(1).kind, TokenKind::Indent);
        assert_eq!(scanner.feedback_regions.len(), 1);
        scanner.advance();
        assert_eq!(scanner.current().kind, TokenKind::Indent);
        scanner.advance();
        assert_eq!(
            scanner.current().kind,
            TokenKind::Keyword(HardKeyword::Case)
        );

        let mut seen_cases = 1;
        while seen_cases < 2 {
            scanner.advance();
            if scanner.current().kind == TokenKind::Keyword(HardKeyword::Case) {
                seen_cases += 1;
            }
        }
        scanner.observe(ScannerEvent::Outdented);
        assert_eq!(
            scanner.current().kind,
            TokenKind::Keyword(HardKeyword::Case)
        );
        assert_eq!(scanner.feedback_regions.len(), 1);

        let after = source.find("after").unwrap();
        while (scanner.current().span.start() as usize) < after {
            scanner.advance();
        }
        assert_eq!(scanner.current().span.start() as usize, after);
        scanner.observe(ScannerEvent::Outdented);

        assert_eq!(scanner.current().kind, TokenKind::Outdent);
        assert!(scanner.feedback_regions.is_empty());
    }

    #[test]
    fn repeated_match_case_feedback_preserves_tokens_and_region_ownership() {
        for source in [
            "{\n  value match\n  case A => first\n  after\n}",
            "{\n  value match\n    case A => first\n  after\n}",
            "{\n  try value catch\n  case A => first\n  after\n}",
            "{\n  def f(\n      x: X) = x match\n    case A => first\n  after\n}",
        ] {
            let mut scanner = ContextualScanner::new(source).unwrap();
            let offset = scanner
                .tokens()
                .iter()
                .position(|token| {
                    matches!(
                        token.kind,
                        TokenKind::Keyword(HardKeyword::Match | HardKeyword::Catch)
                    )
                })
                .unwrap();
            scanner.observe_at(offset, ScannerEvent::MatchCasesIndented);
            let tokens = scanner.tokens().to_vec();
            let regions = scanner.feedback_regions.clone();
            assert_eq!(regions.len(), 1, "{source}");
            let case_offset = source.find("case").unwrap() as u32;
            assert_eq!(regions[0].indent_offset, case_offset);
            assert_eq!(
                tokens
                    .iter()
                    .filter(|token| token.kind == TokenKind::Indent
                        && token.span == TextRange::new(case_offset, case_offset).unwrap())
                    .count(),
                1,
            );

            scanner.observe_at(offset, ScannerEvent::MatchCasesIndented);
            assert_eq!(scanner.position, 0);
            assert_eq!(scanner.tokens(), tokens, "{source}");
            assert_eq!(scanner.feedback_regions, regions, "{source}");

            for _ in 0..offset {
                scanner.advance();
            }
            scanner.observe(ScannerEvent::MatchCasesIndented);
            assert_eq!(scanner.tokens(), tokens, "{source}");
            assert_eq!(scanner.feedback_regions, regions, "{source}");
            assert!(scanner.diagnostics().is_empty(), "{source}");
        }
    }

    #[test]
    fn match_case_feedback_preserves_an_eager_indent() {
        let source = "if ready then\n  value match\n    case A => first\nnext";
        let mut scanner = ContextualScanner::new(source).unwrap();
        while scanner.current().kind != TokenKind::Keyword(HardKeyword::Match) {
            scanner.advance();
        }
        assert_eq!(scanner.lookahead(1).kind, TokenKind::Indent);
        let tokens = scanner.tokens().to_vec();

        scanner.observe(ScannerEvent::MatchCasesIndented);

        assert_eq!(scanner.tokens(), tokens);
        assert!(scanner.feedback_regions.is_empty());
        assert!(scanner.diagnostics().is_empty());
    }

    #[test]
    fn match_feedback_does_not_open_same_indent_cases_outside_braces() {
        let source = "value match\ncase A => first";
        let mut scanner = ContextualScanner::new(source).expect("source scans");
        while scanner.current().kind != TokenKind::Keyword(HardKeyword::Match) {
            scanner.advance();
        }

        scanner.observe(ScannerEvent::MatchCasesIndented);

        assert_eq!(
            scanner.current().kind,
            TokenKind::Keyword(HardKeyword::Match)
        );
        assert_eq!(
            next_real_token(&scanner.tokens, scanner.current_index())
                .expect("case follows match")
                .kind,
            TokenKind::Keyword(HardKeyword::Case)
        );
        assert!(scanner.feedback_regions.is_empty());
    }

    #[test]
    fn malformed_same_line_match_body_does_not_get_a_feedback_indent() {
        let source = "{ value match foo }";
        let mut scanner = ContextualScanner::new(source).expect("source scans");
        while scanner.current().kind != TokenKind::Keyword(HardKeyword::Match) {
            scanner.advance();
        }

        // The parser requests match-case layout feedback for `foo`, but a
        // same-line token is not an indented case region.
        scanner.observe(ScannerEvent::MatchCasesIndented);

        let foo_offset = source.find("foo").expect("foo is present") as u32;
        assert_eq!(scanner.lookahead(1).kind, TokenKind::Identifier);
        assert_eq!(scanner.lookahead(1).span.start(), foo_offset);
        assert!(scanner.feedback_regions.is_empty());
        assert!(
            !scanner.tokens.iter().any(|token| {
                token.kind == TokenKind::Indent && token.span.start() == foo_offset
            })
        );
    }

    #[test]
    fn match_feedback_opens_a_deeper_indented_fallback_region() {
        let source = "{ value match\n    unsupported\n}";
        let mut scanner = ContextualScanner::new(source).expect("source scans");
        while scanner.current().kind != TokenKind::Keyword(HardKeyword::Match) {
            scanner.advance();
        }

        scanner.observe(ScannerEvent::MatchCasesIndented);

        assert_eq!(scanner.lookahead(1).kind, TokenKind::Indent);
        assert_eq!(scanner.feedback_regions.len(), 1);
    }

    #[test]
    fn match_feedback_opens_cases_aligned_with_an_enclosing_block_after_a_multiline_header() {
        let source = "trait T {\n  def f(tp: Int,\n      args: List[Int]): Int = args match\n    case head :: tail => head\n    case Nil => 0\n}\n";
        let mut scanner = ContextualScanner::new(source).expect("source scans");
        while scanner.current().kind != TokenKind::Keyword(HardKeyword::Match) {
            scanner.advance();
        }

        scanner.observe(ScannerEvent::MatchCasesIndented);

        assert_eq!(scanner.lookahead(1).kind, TokenKind::Indent);
        assert_eq!(scanner.feedback_regions.len(), 1);
    }

    #[test]
    fn match_feedback_ignores_delimiter_closed_indent_when_finding_enclosing_layout() {
        let source = "trait T {\n  val first = (\n    foo match\n        case A => a\n        )\n  val second =\n      bar match\n    case B => b\n}\n";
        let mut scanner = ContextualScanner::new(source).expect("source scans");
        while scanner.current().kind != TokenKind::Keyword(HardKeyword::Match) {
            scanner.advance();
        }

        scanner.observe(ScannerEvent::MatchCasesIndented);
        assert_eq!(scanner.lookahead(1).kind, TokenKind::Indent);

        while scanner.current().kind != TokenKind::Punctuation(Punctuation::RightParen) {
            scanner.advance();
        }
        scanner.observe(ScannerEvent::OutdentedByDelimiter);
        assert_eq!(scanner.feedback_regions.len(), 0);
        assert_eq!(scanner.delimiter_closed_indents.len(), 1);

        while scanner.current().kind != TokenKind::Keyword(HardKeyword::Match) {
            scanner.advance();
        }
        assert!(scanner.next_line_starts_cases_in_enclosing_region(scanner.current_index()));
        scanner.observe(ScannerEvent::MatchCasesIndented);

        assert_eq!(scanner.lookahead(1).kind, TokenKind::Indent);
        assert_eq!(scanner.feedback_regions.len(), 1);
    }

    #[test]
    fn delimiter_closes_feedback_region_without_emitting_outdent() {
        let source = "{\n  value match\n    case A => first\n    case _ => second)\n  after\n}";
        let mut scanner = ContextualScanner::new(source).expect("source scans");
        while scanner.current().kind != TokenKind::Keyword(HardKeyword::Match) {
            scanner.advance();
        }

        scanner.observe(ScannerEvent::Indented);
        assert_eq!(scanner.feedback_regions.len(), 1);
        while scanner.current().kind != TokenKind::Punctuation(Punctuation::RightParen) {
            scanner.advance();
        }

        scanner.observe(ScannerEvent::OutdentedByDelimiter);

        assert!(scanner.feedback_regions.is_empty());
        assert_eq!(
            scanner.current().kind,
            TokenKind::Punctuation(Punctuation::RightParen)
        );
    }

    #[test]
    fn consumed_outdent_closes_feedback_state_without_marking_a_delimiter() {
        let source = "if ready then\n  run()\nafter";
        let mut scanner = ContextualScanner::new(source).expect("source scans");
        let indent = scanner
            .tokens
            .iter()
            .find(|token| token.kind == TokenKind::Indent)
            .expect("body indent");
        let outdent_index = scanner
            .tokens
            .iter()
            .position(|token| token.kind == TokenKind::Outdent)
            .expect("body outdent");
        scanner.feedback_regions.push(FeedbackRegion {
            kind: FeedbackRegionKind::CaseBody,
            indent_offset: indent.span.start(),
            case_offset: None,
        });
        scanner.position = outdent_index;

        scanner.observe(ScannerEvent::OutdentedByExistingOutdent {
            indent_offset: indent.span.start(),
        });

        assert!(scanner.feedback_regions.is_empty());
        assert!(scanner.delimiter_closed_indents.is_empty());
        assert_eq!(scanner.current().kind, TokenKind::Outdent);
    }

    #[test]
    fn existing_outdent_does_not_pop_an_unrelated_feedback_region() {
        let source = "if ready then\n  run()\nafter";
        let mut scanner = ContextualScanner::new(source).expect("source scans");
        let indent_offset = scanner
            .tokens
            .iter()
            .find(|token| token.kind == TokenKind::Indent)
            .expect("body indent")
            .span
            .start();
        let outdent_index = scanner
            .tokens
            .iter()
            .position(|token| token.kind == TokenKind::Outdent)
            .expect("body outdent");
        scanner.feedback_regions.push(FeedbackRegion {
            kind: FeedbackRegionKind::CaseBody,
            indent_offset: indent_offset + 1,
            case_offset: None,
        });
        scanner.position = outdent_index;

        scanner.observe(ScannerEvent::OutdentedByExistingOutdent { indent_offset });

        assert_eq!(scanner.feedback_regions.len(), 1);
        assert!(scanner.delimiter_closed_indents.is_empty());
        assert_eq!(scanner.current().kind, TokenKind::Outdent);
    }

    #[test]
    fn grammar_delimiter_still_marks_feedback_indent_when_outdent_is_current() {
        let source = "if ready then\n  run()\nafter";
        let mut scanner = ContextualScanner::new(source).expect("source scans");
        let indent_offset = scanner
            .tokens
            .iter()
            .find(|token| token.kind == TokenKind::Indent)
            .expect("body indent")
            .span
            .start();
        let outdent_index = scanner
            .tokens
            .iter()
            .position(|token| token.kind == TokenKind::Outdent)
            .expect("body outdent");
        scanner.feedback_regions.push(FeedbackRegion {
            kind: FeedbackRegionKind::CaseBody,
            indent_offset,
            case_offset: None,
        });
        scanner.position = outdent_index;

        scanner.observe(ScannerEvent::OutdentedByDelimiter);

        assert!(scanner.feedback_regions.is_empty());
        assert_eq!(scanner.delimiter_closed_indents, vec![indent_offset]);
        assert_eq!(scanner.current().kind, TokenKind::Outdent);
    }

    #[test]
    fn parser_feedback_opens_indentation_inside_a_braced_scope() {
        let source = "{\n  if ready then\n    val x = 1\n    x\n  }";
        let mut scanner = ContextualScanner::new(source).expect("source scans");
        while scanner.current().kind != TokenKind::Keyword(HardKeyword::Then) {
            scanner.advance();
        }

        assert_eq!(
            scanner.lookahead(1).kind,
            TokenKind::Keyword(HardKeyword::Val)
        );

        scanner.observe(ScannerEvent::Indented);

        assert_eq!(scanner.lookahead(1).kind, TokenKind::Indent);
        scanner.advance();
        assert_eq!(scanner.current().kind, TokenKind::Indent);
    }

    #[test]
    fn parser_feedback_closes_braced_indentation_before_the_closing_brace() {
        let source = "{\n  if ready then\n    val x = 1\n    x\n  }";
        let mut scanner = ContextualScanner::new(source).expect("source scans");
        while scanner.current().kind != TokenKind::Keyword(HardKeyword::Then) {
            scanner.advance();
        }
        scanner.observe(ScannerEvent::Indented);
        scanner.advance();
        assert_eq!(scanner.current().kind, TokenKind::Indent);
        scanner.advance();

        while scanner.current().kind != TokenKind::Punctuation(Punctuation::RightBrace) {
            scanner.advance();
        }
        scanner.observe(ScannerEvent::Outdented);

        assert_eq!(scanner.current().kind, TokenKind::Outdent);
        assert_eq!(
            scanner.lookahead(1).kind,
            TokenKind::Punctuation(Punctuation::RightBrace)
        );
    }

    #[test]
    fn parser_feedback_opens_indented_method_rhs_inside_a_braced_scope() {
        let source = "{\n  def method =\n    val x = 1\n    x\n  }";
        let mut scanner = ContextualScanner::new(source).expect("source scans");
        while scanner.current().kind != TokenKind::Operator
            || scanner
                .source
                .get(scanner.current().span.start() as usize..scanner.current().span.end() as usize)
                != Some("=")
        {
            scanner.advance();
        }

        assert_eq!(
            scanner.lookahead(1).kind,
            TokenKind::Keyword(HardKeyword::Val)
        );

        scanner.observe(ScannerEvent::Indented);

        assert_eq!(scanner.lookahead(1).kind, TokenKind::Indent);
    }

    #[test]
    fn parser_feedback_does_not_open_an_aligned_body_inside_braces() {
        let source = "{\n  if ready then\n  val x = 1\n  x\n}";
        let mut scanner = ContextualScanner::new(source).expect("source scans");
        while scanner.current().kind != TokenKind::Keyword(HardKeyword::Then) {
            scanner.advance();
        }

        scanner.observe(ScannerEvent::Indented);

        assert_ne!(scanner.lookahead(1).kind, TokenKind::Indent);
    }

    #[test]
    fn nested_braced_feedback_only_closes_the_innermost_indented_body() {
        let source =
            "{\n  if a then\n    if b then\n      inner\n    first\n  else\n    fallback\n}";
        let mut scanner = ContextualScanner::new(source).expect("source scans");
        let mut opened = 0;
        while opened < 2 {
            if scanner.current().kind == TokenKind::Keyword(HardKeyword::Then) {
                scanner.observe(ScannerEvent::Indented);
                opened += 1;
            }
            scanner.advance();
        }
        while scanner.current().kind != TokenKind::Identifier
            || source
                .get(scanner.current().span.start() as usize..scanner.current().span.end() as usize)
                != Some("first")
        {
            scanner.advance();
        }

        scanner.observe(ScannerEvent::Outdented);
        assert_eq!(scanner.current().kind, TokenKind::Outdent);
        scanner.advance();
        assert_eq!(
            source.get(
                scanner.current().span.start() as usize..scanner.current().span.end() as usize
            ),
            Some("first")
        );

        scanner.observe(ScannerEvent::Outdented);

        assert_eq!(scanner.current().kind, TokenKind::Identifier);
        while scanner.current().kind != TokenKind::Keyword(HardKeyword::Else) {
            scanner.advance();
        }
        scanner.observe(ScannerEvent::Outdented);

        assert_eq!(scanner.current().kind, TokenKind::Outdent);
        assert_eq!(
            scanner.lookahead(1).kind,
            TokenKind::Keyword(HardKeyword::Else)
        );
    }

    #[test]
    fn parser_feedback_closes_nested_indentation_regions_in_order() {
        let mut scanner =
            ContextualScanner::new("root:\n  child:\n    leaf\nback").expect("source scans");

        scanner.advance();
        scanner.observe(ScannerEvent::ColonEol { in_template: false });
        scanner.observe(ScannerEvent::Indented);
        scanner.advance();
        scanner.advance();
        scanner.advance();
        scanner.observe(ScannerEvent::ColonEol { in_template: false });
        scanner.observe(ScannerEvent::Indented);
        scanner.advance();
        scanner.advance();
        scanner.advance();
        scanner.advance();
        scanner.observe(ScannerEvent::Outdented);
        scanner.advance();
        scanner.observe(ScannerEvent::Outdented);

        assert_eq!(
            scanner
                .tokens()
                .iter()
                .map(|token| token.kind)
                .collect::<Vec<_>>(),
            vec![
                TokenKind::Identifier,
                TokenKind::ColonEol,
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::ColonEol,
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Newline,
                TokenKind::Outdent,
                TokenKind::Outdent,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn parser_feedback_does_not_open_indent_for_an_aligned_next_line() {
        let mut scanner = ContextualScanner::new("root:\nchild").expect("source scans");

        scanner.advance();
        scanner.observe(ScannerEvent::ColonEol { in_template: false });
        scanner.observe(ScannerEvent::Indented);

        assert_eq!(
            scanner
                .tokens()
                .iter()
                .map(|token| token.kind)
                .collect::<Vec<_>>(),
            vec![
                TokenKind::Identifier,
                TokenKind::ColonEol,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn parser_feedback_does_not_emit_outdent_at_root() {
        let mut scanner = ContextualScanner::new("root\nnext").expect("source scans");

        scanner.advance();
        scanner.observe(ScannerEvent::Outdented);

        assert_eq!(
            scanner
                .tokens()
                .iter()
                .map(|token| token.kind)
                .collect::<Vec<_>>(),
            vec![
                TokenKind::Identifier,
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn parser_feedback_closes_a_region_when_current_is_a_newline() {
        let mut scanner = ContextualScanner::new("root:\n  child\nnext").expect("source scans");

        scanner.advance();
        scanner.observe(ScannerEvent::ColonEol { in_template: false });
        scanner.observe(ScannerEvent::Indented);
        scanner.advance();
        scanner.advance();
        scanner.advance();
        assert_eq!(scanner.current().kind, TokenKind::Newline);

        scanner.observe(ScannerEvent::Outdented);

        assert_eq!(scanner.current().kind, TokenKind::Outdent);
        scanner.advance();
        assert_eq!(scanner.current().kind, TokenKind::Newline);
    }

    #[test]
    fn parser_feedback_closes_nested_regions_before_eof() {
        let mut scanner =
            ContextualScanner::new("root:\n  child:\n    leaf").expect("source scans");

        scanner.advance();
        scanner.observe(ScannerEvent::ColonEol { in_template: false });
        scanner.observe(ScannerEvent::Indented);
        scanner.advance();
        scanner.advance();
        scanner.advance();
        scanner.observe(ScannerEvent::ColonEol { in_template: false });
        scanner.observe(ScannerEvent::Indented);
        scanner.advance();
        scanner.advance();
        scanner.advance();
        scanner.advance();
        scanner.observe(ScannerEvent::Outdented);
        scanner.advance();
        scanner.observe(ScannerEvent::Outdented);

        assert_eq!(
            scanner
                .tokens()
                .iter()
                .map(|token| token.kind)
                .collect::<Vec<_>>(),
            vec![
                TokenKind::Identifier,
                TokenKind::ColonEol,
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::ColonEol,
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Outdent,
                TokenKind::Outdent,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn colon_eol_feedback_reclassifies_colon_after_an_operator() {
        let mut scanner = ContextualScanner::new("value + : next").expect("source scans");
        scanner.advance();
        scanner.advance();

        assert_eq!(scanner.current().kind, TokenKind::ColonOp);
        scanner.observe(ScannerEvent::ColonEol { in_template: false });
        assert_eq!(scanner.current().kind, TokenKind::ColonOp);
    }

    #[test]
    fn colon_eol_feedback_does_not_reclassify_a_same_line_colon() {
        let mut scanner = ContextualScanner::new("object Foo: Int").expect("source scans");
        scanner.advance();
        scanner.advance();

        assert_eq!(scanner.current().kind, TokenKind::ColonFollow);
        scanner.observe(ScannerEvent::ColonEol { in_template: false });
        assert_eq!(scanner.current().kind, TokenKind::ColonFollow);
    }

    #[test]
    fn colon_eol_feedback_reclassifies_an_operator_colon_in_a_template() {
        let mut scanner = ContextualScanner::new("value + :\n  next").expect("source scans");
        scanner.advance();
        scanner.advance();

        assert_eq!(scanner.current().kind, TokenKind::ColonOp);
        scanner.observe(ScannerEvent::ColonEol { in_template: true });
        assert_eq!(scanner.current().kind, TokenKind::ColonEol);
    }

    #[test]
    fn repeated_indented_feedback_does_not_duplicate_an_indent_token() {
        let mut scanner = ContextualScanner::new("object Foo:\n  val x = 1").expect("source scans");
        scanner.advance();
        scanner.advance();

        scanner.observe(ScannerEvent::Indented);
        scanner.observe(ScannerEvent::Indented);

        assert_eq!(
            scanner
                .tokens()
                .iter()
                .filter(|token| token.kind == TokenKind::Indent)
                .count(),
            1
        );
    }

    #[test]
    fn repeated_outdented_feedback_does_not_duplicate_an_outdent_token() {
        let mut scanner =
            ContextualScanner::new("object Foo:\n  val x = 1\nnext").expect("source scans");
        scanner.advance();
        scanner.advance();
        scanner.observe(ScannerEvent::Indented);
        for _ in 0..7 {
            scanner.advance();
        }

        assert_eq!(scanner.current().kind, TokenKind::Identifier);
        scanner.observe(ScannerEvent::Outdented);
        scanner.observe(ScannerEvent::Outdented);

        assert_eq!(
            scanner
                .tokens()
                .iter()
                .filter(|token| token.kind == TokenKind::Outdent)
                .count(),
            1
        );
    }

    #[test]
    fn parser_outdent_does_not_close_an_automatic_region() {
        let mut scanner = ContextualScanner::new("if ready then\n  body").expect("source scans");
        scanner.advance();
        scanner.advance();
        scanner.advance();
        scanner.advance();
        assert_eq!(scanner.current().kind, TokenKind::Identifier);

        scanner.observe(ScannerEvent::Outdented);

        assert_eq!(
            scanner
                .tokens()
                .iter()
                .map(|token| token.kind)
                .collect::<Vec<_>>(),
            vec![
                TokenKind::Keyword(HardKeyword::If),
                TokenKind::Identifier,
                TokenKind::Keyword(HardKeyword::Then),
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Outdent,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn template_feedback_outdent_closes_before_an_outer_brace() {
        let source = "{\n  class A:\n    val x = 1\n}";
        let mut scanner = ContextualScanner::new(source).expect("source scans");
        while scanner.current().kind != TokenKind::ColonFollow {
            scanner.advance();
        }

        scanner.observe(ScannerEvent::ColonEol { in_template: true });
        scanner.observe(ScannerEvent::Indented);
        scanner.advance();
        while scanner.current().kind != TokenKind::Punctuation(Punctuation::RightBrace) {
            scanner.advance();
        }

        scanner.observe(ScannerEvent::Outdented);

        assert_eq!(scanner.current().kind, TokenKind::Outdent);
        assert_eq!(
            scanner.lookahead(1).kind,
            TokenKind::Punctuation(Punctuation::RightBrace)
        );
    }

    #[test]
    fn parser_outdent_closes_a_feedback_region_at_else_after_an_automatic_nested_body() {
        let mut scanner = ContextualScanner::new("root:\n  if ready then\n    leaf\nelse\n  back")
            .expect("source scans");
        scanner.advance();
        scanner.observe(ScannerEvent::ColonEol { in_template: false });
        scanner.observe(ScannerEvent::Indented);

        while scanner.current().kind != TokenKind::Keyword(HardKeyword::Else) {
            scanner.advance();
        }
        scanner.observe(ScannerEvent::Outdented);

        assert_eq!(scanner.current().kind, TokenKind::Outdent);
        assert_eq!(
            scanner.lookahead(1).kind,
            TokenKind::Keyword(HardKeyword::Else)
        );
    }

    #[test]
    fn arrow_indented_feedback_opens_a_body_region() {
        let mut scanner = ContextualScanner::new("case 1 =>\n  body").expect("source scans");
        scanner.advance();
        scanner.advance();

        assert_eq!(scanner.current().kind, TokenKind::Operator);
        scanner.observe(ScannerEvent::ArrowIndented);
        scanner.advance();
        assert_eq!(scanner.current().kind, TokenKind::Indent);
        scanner.advance();
        assert_eq!(scanner.current().kind, TokenKind::Identifier);
    }

    #[test]
    fn arrow_indented_feedback_opens_after_newlines_containing_a_comment() {
        let source = "f: Context ?=>\n  // explanatory comment\n  val local = 1\n  local";
        let mut scanner = ContextualScanner::new(source).expect("source scans");
        while !(scanner.current().kind == TokenKind::Operator
            && source.get(
                scanner.current().span.start() as usize..scanner.current().span.end() as usize,
            ) == Some("?=>"))
        {
            scanner.advance();
        }

        scanner.observe(ScannerEvent::ArrowIndented);

        let mut body_offset = 1;
        while matches!(
            scanner.lookahead(body_offset).kind,
            TokenKind::Newline | TokenKind::Newlines
        ) {
            body_offset += 1;
        }
        assert_eq!(scanner.lookahead(body_offset).kind, TokenKind::Indent);
        assert_eq!(
            scanner.lookahead(body_offset + 1).kind,
            TokenKind::Keyword(HardKeyword::Val)
        );
    }

    #[test]
    fn lookahead_arrow_feedback_reports_an_indented_lambda_body_without_advancing() {
        let mut scanner = ContextualScanner::new("f: cb =>\n  body").expect("source scans");
        while !(scanner.current().kind == TokenKind::Operator
            && scanner.source.get(
                scanner.current().span.start() as usize..scanner.current().span.end() as usize,
            ) == Some("=>"))
        {
            scanner.advance();
        }
        let position = scanner.position();

        scanner.observe_at(0, ScannerEvent::ArrowIndented);

        assert_eq!(scanner.position(), position);
        assert_eq!(scanner.lookahead(1).kind, TokenKind::Indent);
    }

    #[test]
    fn lookahead_arrow_feedback_does_not_mark_an_aligned_body_as_indented() {
        let mut scanner = ContextualScanner::new("f: cb =>\nbody").expect("source scans");
        while !(scanner.current().kind == TokenKind::Operator
            && scanner.source.get(
                scanner.current().span.start() as usize..scanner.current().span.end() as usize,
            ) == Some("=>"))
        {
            scanner.advance();
        }

        scanner.observe_at(0, ScannerEvent::ArrowIndented);

        assert_ne!(scanner.lookahead(1).kind, TokenKind::Indent);
    }

    #[test]
    fn arrow_indented_feedback_restores_peer_separators_inside_parentheses() {
        let source = "(\n  value match {\n    case A =>\n      first()\n      second()\n    case B => done()\n  }\n)";
        let mut scanner = ContextualScanner::new(source).expect("source scans");
        while !(scanner.current().kind == TokenKind::Operator
            && &source
                [scanner.current().span.start() as usize..scanner.current().span.end() as usize]
                == "=>")
        {
            scanner.advance();
        }

        scanner.observe(ScannerEvent::ArrowIndented);

        let first_end = source.find("first()").unwrap() as u32 + "first()".len() as u32;
        let second_start = source.find("second()").unwrap() as u32;
        assert!(scanner.tokens().iter().any(|token| {
            token.kind == TokenKind::Newline
                && token.span.start() == first_end
                && token.span.end() == second_start
        }));
    }

    #[test]
    fn arrow_indented_feedback_keeps_a_leading_infix_line_in_the_expression() {
        let source = "(case A =>\n  start\n    + continuation\n  finish)";
        let mut scanner = ContextualScanner::new(source).expect("source scans");
        while !(scanner.current().kind == TokenKind::Operator
            && &source
                [scanner.current().span.start() as usize..scanner.current().span.end() as usize]
                == "=>")
        {
            scanner.advance();
        }

        scanner.observe(ScannerEvent::ArrowIndented);

        let start_end = source.find("start").unwrap() as u32 + "start".len() as u32;
        let operator_start = source.find('+').unwrap() as u32;
        let continuation_end =
            source.find("continuation").unwrap() as u32 + "continuation".len() as u32;
        let finish_start = source.find("finish").unwrap() as u32;
        assert!(!scanner.tokens().iter().any(|token| {
            token.kind == TokenKind::Newline
                && token.span.start() == start_end
                && token.span.end() == operator_start
        }));
        assert!(scanner.tokens().iter().any(|token| {
            token.kind == TokenKind::Newline
                && token.span.start() == continuation_end
                && token.span.end() == finish_start
        }));
    }

    #[test]
    fn arrow_indented_feedback_keeps_a_dedented_infix_operator_in_the_body() {
        let source = "(case A =>\n  first\n    && nested\n        .exists(ready)\n    // comment one\n    // comment two\n  || fallback)";
        let mut scanner = ContextualScanner::new(source).expect("source scans");
        while !(scanner.current().kind == TokenKind::Operator
            && &source
                [scanner.current().span.start() as usize..scanner.current().span.end() as usize]
                == "=>")
        {
            scanner.advance();
        }

        scanner.observe(ScannerEvent::ArrowIndented);

        let operator_start = source.find("|| fallback").unwrap() as u32;
        let operator = scanner
            .tokens()
            .iter()
            .position(|token| token.span.start() == operator_start)
            .expect("leading operator exists");
        let previous = scanner.tokens()[..operator]
            .iter()
            .rposition(|token| !is_layout_token(token.kind))
            .expect("operator has a previous token");
        assert!(
            !scanner.tokens()[previous + 1..operator]
                .iter()
                .any(|token| matches!(token.kind, TokenKind::Newline | TokenKind::Newlines)),
            "tokens: {:#?}",
            scanner.tokens()
        );
    }

    #[test]
    fn arrow_indented_feedback_splits_a_leading_prefix_operator_without_spacing() {
        let source = "(case A =>\n  first\n  !second\n  finish)";
        let mut scanner = ContextualScanner::new(source).expect("source scans");
        while !(scanner.current().kind == TokenKind::Operator
            && &source
                [scanner.current().span.start() as usize..scanner.current().span.end() as usize]
                == "=>")
        {
            scanner.advance();
        }

        scanner.observe(ScannerEvent::ArrowIndented);

        let first_end = source.find("first").unwrap() as u32 + "first".len() as u32;
        let prefix_start = source.find("!second").unwrap() as u32;
        assert!(
            scanner.tokens().iter().any(|token| {
                token.kind == TokenKind::Newline
                    && token.span.start() == first_end
                    && token.span.end() == prefix_start
            }),
            "tokens: {:#?}",
            scanner.tokens()
        );
    }

    #[test]
    fn arrow_indented_feedback_does_not_split_a_deeper_assignment_continuation() {
        let source = "(case A =>\n  result =\n    value\n  next)";
        let mut scanner = ContextualScanner::new(source).expect("source scans");
        while !(scanner.current().kind == TokenKind::Operator
            && &source
                [scanner.current().span.start() as usize..scanner.current().span.end() as usize]
                == "=>")
        {
            scanner.advance();
        }

        scanner.observe(ScannerEvent::ArrowIndented);

        let assignment_end = source.rfind(" =").unwrap() as u32 + 2;
        let value_start = source.find("value").unwrap() as u32;
        let value_end = value_start + "value".len() as u32;
        let next_start = source.find("next").unwrap() as u32;
        assert!(!scanner.tokens().iter().any(|token| {
            matches!(token.kind, TokenKind::Newline | TokenKind::Newlines)
                && token.span.start() == assignment_end
                && token.span.end() == value_start
        }));
        assert!(scanner.tokens().iter().any(|token| {
            token.kind == TokenKind::Newline
                && token.span.start() == value_end
                && token.span.end() == next_start
        }));
    }

    #[test]
    fn arrow_indented_feedback_ignores_a_non_arrow_operator() {
        let mut scanner = ContextualScanner::new("value +\n  next").expect("source scans");
        scanner.advance();

        assert_eq!(scanner.current().kind, TokenKind::Operator);
        scanner.observe(ScannerEvent::ArrowIndented);

        assert_eq!(
            scanner
                .tokens()
                .iter()
                .map(|token| token.kind)
                .collect::<Vec<_>>(),
            vec![
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn self_arrow_feedback_does_not_open_a_nested_body_region() {
        let mut scanner = ContextualScanner::new("self =>\n  body").expect("source scans");
        scanner.advance();

        assert_eq!(scanner.current().kind, TokenKind::Operator);
        scanner.observe(ScannerEvent::SelfArrow);
        scanner.advance();

        assert_eq!(scanner.current().kind, TokenKind::Identifier);
        assert!(
            !scanner
                .tokens()
                .iter()
                .any(|token| token.kind == TokenKind::Indent)
        );
    }

    #[test]
    fn inserts_a_newline_between_simple_statements() {
        assert_eq!(
            kinds("val first = 1\nval second = 2"),
            vec![
                TokenKind::Keyword(HardKeyword::Val),
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::IntegerLiteral,
                TokenKind::Newline,
                TokenKind::Keyword(HardKeyword::Val),
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::IntegerLiteral,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn inserts_template_member_separators_inside_braces_nested_in_arguments() {
        let tokens = kinds(
            "call(new X(null, new Y {\n  override def first = ()\n  override def second = 1\n}))",
        );

        assert!(tokens.windows(2).any(|pair| {
            pair == [
                TokenKind::Newline,
                TokenKind::Keyword(HardKeyword::Override),
            ]
        }));
    }

    #[test]
    fn suppresses_argument_newlines_inside_a_braced_template() {
        let source = "new X { def first = call(\n  a,\n  b\n)\n def second = 1 }";
        let scanner = ContextualScanner::new(source).expect("source should scan");
        let tokens = scanner.tokens();
        let token_index = |text: &str| {
            tokens
                .iter()
                .position(|token| {
                    source.get(token.span.start() as usize..token.span.end() as usize) == Some(text)
                })
                .unwrap_or_else(|| panic!("token `{text}` exists"))
        };
        let first_argument = token_index("a");
        let second_argument = token_index("b");
        let second_definition = tokens
            .iter()
            .enumerate()
            .find_map(|(index, token)| {
                (token.kind == TokenKind::Keyword(HardKeyword::Def)
                    && token.span.start() >= source.find("def second").unwrap() as u32)
                    .then_some(index)
            })
            .expect("second definition exists");

        assert!(
            !tokens[first_argument..second_argument]
                .iter()
                .any(|token| matches!(token.kind, TokenKind::Newline | TokenKind::Newlines))
        );
        assert!(
            tokens[second_argument..second_definition]
                .iter()
                .any(|token| token.kind == TokenKind::Newline)
        );
    }

    #[test]
    fn inserts_a_newline_before_an_annotation_prefixed_definition() {
        assert_eq!(
            kinds("previous { 1 }\n@tailrec def loop = done"),
            vec![
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftBrace),
                TokenKind::IntegerLiteral,
                TokenKind::Punctuation(Punctuation::RightBrace),
                TokenKind::Newline,
                TokenKind::Operator,
                TokenKind::Identifier,
                TokenKind::Keyword(HardKeyword::Def),
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn inserts_newlines_after_a_blank_line() {
        assert!(kinds("val first = 1\n\nval second = 2").contains(&TokenKind::Newlines));
    }

    #[test]
    fn separates_tightly_bound_calls_and_prefixes_at_a_deeper_indent() {
        for (spelling, kind) in [
            ("-two", TokenKind::Operator),
            ("`f`(two)", TokenKind::BackquotedIdentifier),
        ] {
            let source = format!("{{\n  one\n    {spelling}\n}}");
            let scanner = ContextualScanner::new(&source).unwrap();
            assert_eq!(
                scanner.tokens()[2],
                Token::new(TokenKind::Newline, TextRange::new(7, 12).unwrap())
            );
            assert_eq!(scanner.tokens()[3].kind, kind);
        }
    }

    #[test]
    fn accepts_a_leading_infix_after_closing_an_indented_operand() {
        assert_eq!(
            kinds("value =\n  foo\n+ bar"),
            [
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Outdent,
                TokenKind::Operator,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn keeps_a_leading_infix_operator_on_the_previous_statement() {
        assert_eq!(
            kinds("value\n  + other\n\nnext"),
            vec![
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::Identifier,
                TokenKind::Newlines,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn separates_a_same_indent_prefix_operator_after_a_braced_match() {
        let source = "object T:\n  def check =\n    val result = value match { case A => true }\n    !result\n";
        let scanner = ContextualScanner::new(source).expect("source scans");
        let bang = source.find("!result").expect("prefix expression exists") as u32;
        let bang_index = scanner
            .tokens()
            .iter()
            .position(|token| token.span.start() == bang)
            .expect("prefix operator token exists");
        let separator = &scanner.tokens()[bang_index - 1];

        assert_eq!(separator.kind, TokenKind::Newline);
        assert_eq!(separator.span.end(), bang);
    }

    #[test]
    fn separates_a_same_indent_prefix_operator_after_a_value_expression() {
        let source = "object T:\n  def check =\n    val offset = 1\n    !offset\n";
        let scanner = ContextualScanner::new(source).expect("source scans");
        let bang = source.find("!offset").expect("prefix expression exists") as u32;
        let bang_index = scanner
            .tokens()
            .iter()
            .position(|token| token.span.start() == bang)
            .expect("prefix operator token exists");

        assert_eq!(scanner.tokens()[bang_index - 1].kind, TokenKind::Newline);
        assert_eq!(scanner.tokens()[bang_index - 1].span.end(), bang);
    }

    #[test]
    fn separates_a_dedented_prefix_operator_after_a_multiline_value_expression() {
        let source = concat!(
            "def check = {\n",
            "  val offset =\n",
            "    if condition then\n",
            "      sizeof[UnsignedInt]\n",
            "    else\n",
            "      sizeof[BytePointer]\n",
            "  !(event + offset) = data\n",
            "}\n",
        );
        let scanner = ContextualScanner::new(source).expect("source scans");
        let bang = source.find("!(event").expect("prefix expression exists") as u32;
        let bang_index = scanner
            .tokens()
            .iter()
            .position(|token| token.span.start() == bang)
            .expect("prefix operator token exists");

        assert_eq!(scanner.tokens()[bang_index - 1].kind, TokenKind::Newline);
        assert_eq!(scanner.tokens()[bang_index - 1].span.end(), bang);
    }

    #[test]
    fn keeps_a_spaced_leading_infix_after_a_braced_match() {
        let source =
            "object T:\n  def check =\n    value match { case 0 => 1; case _ => 2 }\n    - 1\n";
        let scanner = ContextualScanner::new(source).expect("source scans");
        let minus = source.find("- 1").expect("leading minus exists") as u32;
        let minus_index = scanner
            .tokens()
            .iter()
            .position(|token| token.span.start() == minus)
            .expect("minus operator token exists");

        assert_ne!(scanner.tokens()[minus_index - 1].kind, TokenKind::Newline);
        assert_ne!(scanner.tokens()[minus_index - 1].kind, TokenKind::Newlines);
    }

    #[test]
    fn keeps_a_leading_infix_operator_aligned_with_the_enclosing_expression() {
        let source = "object T:\n  def f(using Context): Boolean =\n    first\n    || second\n    || nested\n        && third\n            .exists(check)\n      // explanation one\n      // explanation two\n      // explanation three\n    || fallback\n";
        let scanner = ContextualScanner::new(source).expect("source scans");
        let operator = scanner
            .tokens()
            .iter()
            .position(|token| {
                token.kind == TokenKind::Operator
                    && &source[token.span.start() as usize..token.span.end() as usize] == "||"
                    && token.span.start() == source.find("|| fallback").unwrap() as u32
            })
            .expect("final leading operator exists");

        let previous = scanner.tokens()[..operator]
            .iter()
            .rposition(|token| !is_layout_token(token.kind))
            .expect("the operator has a previous token");
        assert_eq!(
            scanner.tokens()[previous].kind,
            TokenKind::Punctuation(Punctuation::RightParen)
        );
        assert!(
            !scanner.tokens()[previous + 1..operator]
                .iter()
                .any(|token| matches!(token.kind, TokenKind::Newline | TokenKind::Newlines)),
            "tokens: {:#?}",
            scanner.tokens()
        );
    }

    #[test]
    fn allows_a_leading_infix_operator_to_dedent_within_its_enclosing_definition() {
        let source = "object T:\n  def compare =\n       first\n    && second\n";
        let scanner = ContextualScanner::new(source).expect("source scans");
        let operator = scanner
            .tokens()
            .iter()
            .position(|token| {
                token.kind == TokenKind::Operator
                    && &source[token.span.start() as usize..token.span.end() as usize] == "&&"
            })
            .expect("leading operator exists");
        let previous = scanner.tokens()[..operator]
            .iter()
            .rposition(|token| !is_layout_token(token.kind))
            .expect("operator has a previous token");

        assert!(
            !scanner.tokens()[previous + 1..operator]
                .iter()
                .any(|token| matches!(token.kind, TokenKind::Newline | TokenKind::Newlines)),
            "tokens: {:#?}",
            scanner.tokens()
        );
    }

    #[test]
    fn separates_a_leading_infix_operator_when_its_rhs_dedents() {
        let source = "object T:\n  def compare =\n       first\n    &&\n  second\n";
        let scanner = ContextualScanner::new(source).expect("source scans");
        let operator = scanner
            .tokens()
            .iter()
            .position(|token| {
                token.kind == TokenKind::Operator
                    && &source[token.span.start() as usize..token.span.end() as usize] == "&&"
            })
            .expect("leading operator exists");
        let previous = scanner.tokens()[..operator]
            .iter()
            .rposition(|token| !is_layout_token(token.kind))
            .expect("the operator has a previous token");

        assert!(
            scanner.tokens()[previous + 1..operator]
                .iter()
                .any(|token| token.kind == TokenKind::Outdent),
            "tokens: {:#?}",
            scanner.tokens()
        );
        let rhs_start = source.find("second").expect("RHS exists") as u32;
        let rhs = scanner
            .tokens()
            .iter()
            .position(|token| token.span.start() == rhs_start)
            .expect("RHS token exists");
        assert!(
            scanner.tokens()[operator + 1..rhs]
                .iter()
                .any(|token| token.kind == TokenKind::Newline),
            "expected a statement boundary between the leading operator and its dedented RHS; tokens: {:#?}",
            scanner.tokens()
        );
    }

    #[test]
    fn keeps_a_leading_infix_operator_after_comment_lines() {
        assert_eq!(
            kinds("value // explanation\n  // continued below\n  && other"),
            vec![
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn keeps_a_leading_infix_operator_when_its_operand_is_a_prefix_expression() {
        let tokens = kinds("value\n  && !other\nnext");
        assert_eq!(
            tokens,
            vec![
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::Operator,
                TokenKind::Identifier,
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn keeps_a_leading_infix_prefix_operand_after_comment_trivia() {
        assert_eq!(
            kinds("value // condition\n  // continued\n  && !other\nnext"),
            vec![
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::Operator,
                TokenKind::Identifier,
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn declaration_keyword_does_not_start_a_prefix_rhs_for_leading_infix() {
        let source = "value\n  && ! val next = 1";
        let scanner = ContextualScanner::new(source).expect("source scans");
        let operator_index = scanner
            .tokens()
            .iter()
            .position(|token| {
                token.kind == TokenKind::Operator
                    && &source[token.span.start() as usize..token.span.end() as usize] == "&&"
            })
            .expect("leading infix token exists");
        assert!(!is_leading_infix_tokens(
            source,
            &scanner.indentation,
            &scanner.tokens,
            0,
            operator_index,
            &scanner
                .indentation
                .at(source, scanner.tokens()[operator_index].span.start())
        ));
    }

    #[test]
    fn arrow_indented_feedback_does_not_join_a_leading_infix_with_a_keyword_prefix_rhs() {
        let source = "(case A =>\n  value\n  && ! val next = 1\n  finish)";
        let mut scanner = ContextualScanner::new(source).expect("source scans");
        while !(scanner.current().kind == TokenKind::Operator
            && &source
                [scanner.current().span.start() as usize..scanner.current().span.end() as usize]
                == "=>")
        {
            scanner.advance();
        }

        scanner.observe(ScannerEvent::ArrowIndented);

        let value_end = source.find("value").unwrap() as u32 + "value".len() as u32;
        let operator_start = source.find("&&").unwrap() as u32;
        assert!(scanner.tokens().iter().any(|token| {
            token.kind == TokenKind::Newline
                && token.span.start() == value_end
                && token.span.end() == operator_start
        }));
    }

    #[test]
    fn a_blank_line_still_separates_before_a_leading_infix_prefix_operand() {
        assert_eq!(
            kinds("value\n\n  && !other"),
            vec![
                TokenKind::Identifier,
                TokenKind::Newlines,
                TokenKind::Operator,
                TokenKind::Operator,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn still_separates_a_leading_infix_operator_after_a_real_blank_line_and_comment() {
        assert_eq!(
            kinds("value\n\n  // separate statement\n  + other"),
            vec![
                TokenKind::Identifier,
                TokenKind::Newlines,
                TokenKind::Operator,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn does_not_treat_at_as_a_leading_infix_operator() {
        assert_eq!(
            kinds("value\n@tailrec def loop = done"),
            vec![
                TokenKind::Identifier,
                TokenKind::Newline,
                TokenKind::Operator,
                TokenKind::Identifier,
                TokenKind::Keyword(HardKeyword::Def),
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn inserts_a_newline_after_a_trailing_operator() {
        assert_eq!(
            kinds("left +\n  right"),
            vec![
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn inserts_a_newline_after_a_trailing_operator_before_a_line_comment() {
        assert_eq!(
            kinds("left + // comment\n  right"),
            vec![
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn keeps_a_leading_backquoted_operator_on_the_previous_statement() {
        assert_eq!(
            kinds("value\n  `op` other\n\nnext"),
            vec![
                TokenKind::Identifier,
                TokenKind::BackquotedIdentifier,
                TokenKind::Identifier,
                TokenKind::Newlines,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn separates_a_backquoted_operator_after_a_blank_line() {
        assert_eq!(
            kinds("value\n\n  `op` other"),
            vec![
                TokenKind::Identifier,
                TokenKind::Newlines,
                TokenKind::BackquotedIdentifier,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn separates_a_leading_operator_after_a_blank_line() {
        assert_eq!(
            kinds("value\n\n  + other"),
            vec![
                TokenKind::Identifier,
                TokenKind::Newlines,
                TokenKind::Operator,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn opens_and_closes_an_indentation_region_after_then() {
        assert_eq!(
            kinds("if ready then\n  run()\nfinish()"),
            vec![
                TokenKind::Keyword(HardKeyword::If),
                TokenKind::Identifier,
                TokenKind::Keyword(HardKeyword::Then),
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Outdent,
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn opens_and_closes_an_indentation_region_after_assignment() {
        assert_eq!(
            kinds("val assigned =\n  value\nafter_assignment"),
            vec![
                TokenKind::Keyword(HardKeyword::Val),
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Outdent,
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn opens_and_closes_an_indentation_region_after_return() {
        assert_eq!(
            kinds("return\n  value\nafter"),
            vec![
                TokenKind::Keyword(HardKeyword::Return),
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Outdent,
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn opens_and_closes_an_indentation_region_after_throw() {
        assert_eq!(
            kinds("throw\n  failure\nafter"),
            vec![
                TokenKind::Keyword(HardKeyword::Throw),
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Outdent,
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn opens_and_closes_an_indentation_region_after_a_for_arrow() {
        assert_eq!(
            kinds("for item <-\n  items\nyield item"),
            vec![
                TokenKind::Keyword(HardKeyword::For),
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Outdent,
                TokenKind::Keyword(HardKeyword::Yield),
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn opens_and_closes_an_indentation_region_after_a_standalone_operator() {
        assert_eq!(
            kinds("value =\n  next_value\nafter_expression"),
            vec![
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Outdent,
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn closes_a_then_region_without_a_separator_before_else() {
        assert_eq!(
            kinds("if condition then\n  first()\nelse\n  second()\nafter()"),
            vec![
                TokenKind::Keyword(HardKeyword::If),
                TokenKind::Identifier,
                TokenKind::Keyword(HardKeyword::Then),
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Outdent,
                TokenKind::Keyword(HardKeyword::Else),
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Outdent,
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn supports_an_else_if_chain_without_separators_before_clauses() {
        assert_eq!(
            kinds("if first then\n  one()\nelse if second then\n  two()\nelse\n  three()\ndone()"),
            vec![
                TokenKind::Keyword(HardKeyword::If),
                TokenKind::Identifier,
                TokenKind::Keyword(HardKeyword::Then),
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Outdent,
                TokenKind::Keyword(HardKeyword::Else),
                TokenKind::Keyword(HardKeyword::If),
                TokenKind::Identifier,
                TokenKind::Keyword(HardKeyword::Then),
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Outdent,
                TokenKind::Keyword(HardKeyword::Else),
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Outdent,
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn closes_nested_if_regions_before_each_else_clause() {
        assert_eq!(
            layout_kinds(
                "if outer then\n  if inner then\n    inner\n  else\n    alternative\n  after_inner\nelse\n  fallback\nafter_if"
            ),
            vec![
                TokenKind::Indent,
                TokenKind::Indent,
                TokenKind::Outdent,
                TokenKind::Indent,
                TokenKind::Outdent,
                TokenKind::Newline,
                TokenKind::Outdent,
                TokenKind::Indent,
                TokenKind::Outdent,
                TokenKind::Newline,
            ]
        );
    }

    #[test]
    fn closes_try_regions_without_separators_before_catch_and_finally() {
        assert_eq!(
            kinds(
                "try\n  risky()\ncatch\n  case error => recover()\nfinally\n  cleanup()\nafter_try()"
            ),
            vec![
                TokenKind::Keyword(HardKeyword::Try),
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Outdent,
                TokenKind::Keyword(HardKeyword::Catch),
                TokenKind::Indent,
                TokenKind::Keyword(HardKeyword::Case),
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Outdent,
                TokenKind::Keyword(HardKeyword::Finally),
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Outdent,
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn closes_nested_try_and_case_regions_before_finally() {
        assert_eq!(
            layout_kinds(
                "try\n  risky()\ncatch\n  case error =>\n    recover()\nfinally\n  cleanup()\nafter_try"
            ),
            vec![
                TokenKind::Indent,
                TokenKind::Outdent,
                TokenKind::Indent,
                TokenKind::Indent,
                TokenKind::Outdent,
                TokenKind::Outdent,
                TokenKind::Indent,
                TokenKind::Outdent,
                TokenKind::Newline,
            ]
        );
    }

    #[test]
    fn closes_a_for_region_without_a_separator_before_yield() {
        assert_eq!(
            kinds("for item <- items do\n  item\nyield item\nafter_for()"),
            vec![
                TokenKind::Keyword(HardKeyword::For),
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::Identifier,
                TokenKind::Keyword(HardKeyword::Do),
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Outdent,
                TokenKind::Keyword(HardKeyword::Yield),
                TokenKind::Identifier,
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn opens_and_closes_a_given_with_region() {
        assert_eq!(
            kinds("given Service with\n  service_value\nafter_given()"),
            vec![
                TokenKind::Keyword(HardKeyword::Given),
                TokenKind::Identifier,
                TokenKind::Keyword(HardKeyword::With),
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Outdent,
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn closes_nested_given_and_then_regions_before_the_following_statement() {
        assert_eq!(
            layout_kinds(
                "given Service with\n  if ready then\n    service_value\n  service_after\nafter_given"
            ),
            vec![
                TokenKind::Indent,
                TokenKind::Indent,
                TokenKind::Outdent,
                TokenKind::Newline,
                TokenKind::Outdent,
                TokenKind::Newline,
            ]
        );
    }

    #[test]
    fn opens_and_closes_a_while_do_region() {
        assert_eq!(
            kinds("while condition do\n  work()\nafter_while()"),
            vec![
                TokenKind::Keyword(HardKeyword::While),
                TokenKind::Identifier,
                TokenKind::Keyword(HardKeyword::Do),
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Outdent,
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn closes_nested_while_and_if_regions_before_the_following_statement() {
        assert_eq!(
            layout_kinds(
                "while condition do\n  if nested then\n    work()\n  after_work\nafter_while"
            ),
            vec![
                TokenKind::Indent,
                TokenKind::Indent,
                TokenKind::Outdent,
                TokenKind::Newline,
                TokenKind::Outdent,
                TokenKind::Newline,
            ]
        );
    }

    #[test]
    fn keeps_do_as_a_continuation_before_its_body() {
        assert_eq!(
            kinds("value\n\ndo\n  body()\nwhile condition"),
            vec![
                TokenKind::Identifier,
                TokenKind::Keyword(HardKeyword::Do),
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Outdent,
                TokenKind::Newline,
                TokenKind::Keyword(HardKeyword::While),
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn opens_a_do_region_and_closes_it_before_while() {
        assert_eq!(
            kinds("do\n  body()\nwhile condition"),
            vec![
                TokenKind::Keyword(HardKeyword::Do),
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Outdent,
                TokenKind::Newline,
                TokenKind::Keyword(HardKeyword::While),
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn closes_an_indentation_region_after_a_dedented_parenthesis() {
        assert_eq!(
            kinds("if ready then\n  call(\n    value\n)\nnext"),
            vec![
                TokenKind::Keyword(HardKeyword::If),
                TokenKind::Identifier,
                TokenKind::Keyword(HardKeyword::Then),
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Outdent,
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn keeps_an_indentation_region_open_before_an_aligned_parenthesis() {
        assert_eq!(
            kinds("if ready then\n  call(\n    value\n  )\n  next"),
            vec![
                TokenKind::Keyword(HardKeyword::If),
                TokenKind::Identifier,
                TokenKind::Keyword(HardKeyword::Then),
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Outdent,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn closes_an_indentation_region_after_a_dedented_bracket() {
        assert_eq!(
            kinds("if ready then\n  values[\n    0\n]\nnext"),
            vec![
                TokenKind::Keyword(HardKeyword::If),
                TokenKind::Identifier,
                TokenKind::Keyword(HardKeyword::Then),
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftBracket),
                TokenKind::IntegerLiteral,
                TokenKind::Punctuation(Punctuation::RightBracket),
                TokenKind::Outdent,
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn closes_an_indentation_region_after_a_dedented_brace() {
        assert_eq!(
            kinds("if ready then\n  block {\n    value\n}\nnext"),
            vec![
                TokenKind::Keyword(HardKeyword::If),
                TokenKind::Identifier,
                TokenKind::Keyword(HardKeyword::Then),
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftBrace),
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::RightBrace),
                TokenKind::Outdent,
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn suppresses_layout_inside_parentheses() {
        assert!(!kinds("call(\n  first,\n  second\n)").iter().any(|kind| {
            matches!(
                kind,
                TokenKind::Newline | TokenKind::Newlines | TokenKind::Indent
            )
        }));
    }

    #[test]
    fn closes_open_regions_before_eof() {
        assert_eq!(
            kinds("if ready then\n  run()"),
            vec![
                TokenKind::Keyword(HardKeyword::If),
                TokenKind::Identifier,
                TokenKind::Keyword(HardKeyword::Then),
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Outdent,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn treats_crlf_and_comment_lines_as_logical_line_breaks() {
        assert_eq!(
            kinds("val first = 1\r\n// comment\r\nval second = 2"),
            vec![
                TokenKind::Keyword(HardKeyword::Val),
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::IntegerLiteral,
                TokenKind::Newlines,
                TokenKind::Keyword(HardKeyword::Val),
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::IntegerLiteral,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn treats_a_standalone_cr_as_a_logical_line_break() {
        assert_eq!(
            kinds("first\rsecond"),
            vec![
                TokenKind::Identifier,
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn treats_form_feed_as_a_logical_line_break() {
        assert_eq!(
            kinds("first\u{000c}second"),
            vec![
                TokenKind::Identifier,
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn preserves_substitute_as_an_error_token() {
        assert_eq!(
            kinds("first\u{001a}second"),
            vec![
                TokenKind::Identifier,
                TokenKind::Error,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn uses_form_feed_as_the_start_of_an_indented_line() {
        assert_eq!(
            kinds("if ready then\u{000c}  run()"),
            vec![
                TokenKind::Keyword(HardKeyword::If),
                TokenKind::Identifier,
                TokenKind::Keyword(HardKeyword::Then),
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Outdent,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn does_not_use_substitute_as_the_start_of_an_indented_line() {
        assert_eq!(
            kinds("if ready then\u{001a}  run()"),
            vec![
                TokenKind::Keyword(HardKeyword::If),
                TokenKind::Identifier,
                TokenKind::Keyword(HardKeyword::Then),
                TokenKind::Error,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn keeps_newline_separators_in_braces_but_disables_indentation() {
        let token_kinds = kinds("{\n  first\n  second\n}");

        assert!(token_kinds.contains(&TokenKind::Newline));
        assert!(!token_kinds.contains(&TokenKind::Indent));
        assert!(!token_kinds.contains(&TokenKind::Outdent));
    }

    #[test]
    fn opens_nested_case_bodies_after_match_and_arrow_tokens() {
        assert_eq!(
            kinds("value match\n  case 1 =>\n    one()\n  case _ =>\n    other()"),
            vec![
                TokenKind::Identifier,
                TokenKind::Keyword(HardKeyword::Match),
                TokenKind::Indent,
                TokenKind::Keyword(HardKeyword::Case),
                TokenKind::IntegerLiteral,
                TokenKind::Operator,
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Outdent,
                TokenKind::Newline,
                TokenKind::Keyword(HardKeyword::Case),
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Outdent,
                TokenKind::Outdent,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn closes_indented_match_cases_before_catch_at_case_indentation() {
        let token_kinds = kinds(
            "try value match\n  case 0 => first\n  case _ => second\n  catch case ex: Error => fallback",
        );

        assert!(token_kinds.windows(2).any(|tokens| {
            tokens == [TokenKind::Outdent, TokenKind::Keyword(HardKeyword::Catch)]
        }));
    }

    #[test]
    fn opens_a_match_case_region_at_the_match_indentation() {
        assert_eq!(
            kinds("value match\ncase first =>\n  one\ncase second =>\n  two\nafter"),
            vec![
                TokenKind::Identifier,
                TokenKind::Keyword(HardKeyword::Match),
                TokenKind::Indent,
                TokenKind::Keyword(HardKeyword::Case),
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Outdent,
                TokenKind::Newline,
                TokenKind::Keyword(HardKeyword::Case),
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Outdent,
                TokenKind::Newline,
                TokenKind::Outdent,
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn keeps_a_case_region_open_for_a_guard_at_case_indentation() {
        assert_eq!(
            kinds("value match\n  case first\n  if ready =>\n    one\n  case second => two\nafter"),
            vec![
                TokenKind::Identifier,
                TokenKind::Keyword(HardKeyword::Match),
                TokenKind::Indent,
                TokenKind::Keyword(HardKeyword::Case),
                TokenKind::Identifier,
                TokenKind::Newline,
                TokenKind::Keyword(HardKeyword::If),
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Outdent,
                TokenKind::Newline,
                TokenKind::Keyword(HardKeyword::Case),
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::Identifier,
                TokenKind::Outdent,
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn keeps_a_case_region_open_for_an_arrow_after_a_multiline_guard() {
        let source = "object CaseArrowNewline:\n  def f(tree: Tree): Tree = tree match\n    case Apply(fun, args)\n        if fun.name == \"apply\"\n        && fun.exists\n        && isElideableExpr(tree)\n    =>\n      rebuild(tree)\n    case _ => tree";
        let scanner = ContextualScanner::new(source).expect("source should scan");
        let arrow_start = source
            .match_indices("=>")
            .find(|(offset, _)| *offset > source.find("isElideableExpr").unwrap())
            .map(|(offset, _)| offset as u32)
            .expect("case arrow exists");

        assert!(!scanner.tokens().iter().any(|token| {
            token.kind == TokenKind::Outdent && token.span.start() == arrow_start
        }));
        assert!(
            scanner.tokens().iter().any(|token| {
                token.kind == TokenKind::Outdent && token.span.start() > arrow_start
            })
        );
    }

    #[test]
    fn closes_a_case_region_before_an_if_after_its_body() {
        let token_kinds = kinds("value match\ncase first => done\nif ready then next");
        let outdent = token_kinds
            .iter()
            .position(|kind| *kind == TokenKind::Outdent)
            .expect("expected the case region to close");
        let if_token = token_kinds
            .iter()
            .position(|kind| *kind == TokenKind::Keyword(HardKeyword::If))
            .expect("expected following if expression");

        assert!(outdent < if_token);
    }

    #[test]
    fn opens_a_catch_case_region_at_the_catch_indentation() {
        assert_eq!(
            kinds("try\n  risky()\ncatch\ncase error =>\n  recover()\nafter"),
            vec![
                TokenKind::Keyword(HardKeyword::Try),
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Outdent,
                TokenKind::Keyword(HardKeyword::Catch),
                TokenKind::Indent,
                TokenKind::Keyword(HardKeyword::Case),
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Outdent,
                TokenKind::Newline,
                TokenKind::Outdent,
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn leading_infix_does_not_close_an_active_assignment_region() {
        assert_eq!(
            kinds("value =\n  foo\n  + bar\nafter"),
            vec![
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::Identifier,
                TokenKind::Outdent,
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn feedback_match_case_indent_tracks_the_case_line_not_match_line() {
        let source = "{\n  value match\n    case A => a\n}";
        let mut scanner = ContextualScanner::new(source).expect("source scans");
        scanner.position = scanner
            .tokens
            .iter()
            .position(|token| token.kind == TokenKind::Keyword(HardKeyword::Match))
            .expect("match token exists");

        scanner.observe(ScannerEvent::MatchCasesIndented);

        let indent_index = scanner
            .tokens
            .iter()
            .position(|token| token.kind == TokenKind::Indent)
            .expect("feedback indent exists");
        let case_index = scanner
            .tokens
            .iter()
            .position(|token| token.kind == TokenKind::Keyword(HardKeyword::Case))
            .expect("case token exists");
        assert!(indent_index < case_index);
        assert_eq!(
            scanner.tokens[indent_index].span.start(),
            scanner.tokens[case_index].span.start()
        );
        assert_eq!(
            scanner.feedback_regions.last().unwrap().indent_offset,
            scanner.tokens[case_index].span.start()
        );
    }

    #[test]
    fn closes_feedback_match_cases_before_a_dedented_leading_operator() {
        let source = "{\n  value match\n    case A =>\n      other match\n        case B => b\n        case _ =>\n          c\n      || next\n    case _ => d\n}";
        let mut scanner = ContextualScanner::new(source).expect("source scans");
        let token_index_at = |scanner: &ContextualScanner, offset: usize| {
            scanner
                .tokens
                .iter()
                .position(|token| token.span.start() as usize == offset)
                .expect("token exists at source offset")
        };
        let outer_match_offset = source.find("match").expect("outer match exists");
        scanner.position = token_index_at(&scanner, outer_match_offset);
        scanner.observe(ScannerEvent::MatchCasesIndented);

        let outer_case_offset = source.find("case A").expect("outer case exists") as u32;
        let outer_arrow_offset = source.find("=>").expect("outer case arrow exists");
        scanner.position = token_index_at(&scanner, outer_arrow_offset);
        scanner.observe(ScannerEvent::CaseBodyIndented {
            case_start: outer_case_offset,
        });

        let inner_match_offset = source[outer_match_offset + "match".len()..]
            .find("match")
            .map(|offset| offset + outer_match_offset + "match".len())
            .expect("inner match exists");
        scanner.position = token_index_at(&scanner, inner_match_offset);
        scanner.observe(ScannerEvent::MatchCasesIndented);

        let inner_case_offset = source.find("case _").expect("inner wildcard case exists");
        let inner_arrow_offset = source[inner_case_offset..]
            .find("=>")
            .map(|offset| offset + inner_case_offset)
            .expect("inner case arrow exists");
        scanner.position = token_index_at(&scanner, inner_arrow_offset);
        scanner.observe(ScannerEvent::CaseBodyIndented {
            case_start: inner_case_offset as u32,
        });

        let operator_offset = source
            .find("|| next")
            .expect("dedented leading operator exists");
        scanner.position = token_index_at(&scanner, source.find("c\n").unwrap());
        while scanner.current().span.start() < operator_offset as u32 {
            scanner.advance();
        }
        assert_eq!(scanner.current().kind, TokenKind::Outdent);
        scanner.advance();
        assert_eq!(scanner.current().kind, TokenKind::Outdent);
        scanner.advance();
        assert_eq!(scanner.current().kind, TokenKind::Newline);
        scanner.advance();
        assert_eq!(scanner.current().kind, TokenKind::Operator);
        assert_eq!(scanner.current().span.start(), operator_offset as u32);
        assert_eq!(scanner.feedback_regions.len(), 2);
        assert_eq!(
            scanner.feedback_regions.last().map(|region| region.kind),
            Some(FeedbackRegionKind::CaseBody)
        );
    }

    #[test]
    fn closes_match_case_regions_before_a_following_statement() {
        assert_eq!(
            kinds(
                "value match\n  case first =>\n    one()\n  case second =>\n    two()\nafter_match()"
            ),
            vec![
                TokenKind::Identifier,
                TokenKind::Keyword(HardKeyword::Match),
                TokenKind::Indent,
                TokenKind::Keyword(HardKeyword::Case),
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Outdent,
                TokenKind::Newline,
                TokenKind::Keyword(HardKeyword::Case),
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Outdent,
                TokenKind::Outdent,
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn closes_nested_match_regions_before_the_outer_case_continues() {
        assert_eq!(
            kinds(
                "value match\n  case outer =>\n    value match\n      case inner =>\n        inner()\n    after_inner()\n  case next =>\n    next()\nafter_nested_match()"
            ),
            vec![
                TokenKind::Identifier,
                TokenKind::Keyword(HardKeyword::Match),
                TokenKind::Indent,
                TokenKind::Keyword(HardKeyword::Case),
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Keyword(HardKeyword::Match),
                TokenKind::Indent,
                TokenKind::Keyword(HardKeyword::Case),
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Outdent,
                TokenKind::Outdent,
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Outdent,
                TokenKind::Newline,
                TokenKind::Keyword(HardKeyword::Case),
                TokenKind::Identifier,
                TokenKind::Operator,
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Outdent,
                TokenKind::Outdent,
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn closes_two_nested_then_regions_before_a_following_statement() {
        assert_eq!(
            kinds("if outer then\n  if inner then\n    body()\n  after_inner()\nafter_outer()"),
            vec![
                TokenKind::Keyword(HardKeyword::If),
                TokenKind::Identifier,
                TokenKind::Keyword(HardKeyword::Then),
                TokenKind::Indent,
                TokenKind::Keyword(HardKeyword::If),
                TokenKind::Identifier,
                TokenKind::Keyword(HardKeyword::Then),
                TokenKind::Indent,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Outdent,
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Outdent,
                TokenKind::Newline,
                TokenKind::Identifier,
                TokenKind::Punctuation(Punctuation::LeftParen),
                TokenKind::Punctuation(Punctuation::RightParen),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn synthetic_layout_tokens_are_zero_width_at_the_following_token() {
        let scanner = ContextualScanner::new("if ready then\n  run()").expect("source scans");
        let indent = scanner
            .tokens()
            .iter()
            .find(|token| token.kind == TokenKind::Indent)
            .expect("indent token");
        let run = scanner
            .tokens()
            .iter()
            .find(|token| {
                token.kind == TokenKind::Identifier && token.span.start() >= indent.span.start()
            })
            .expect("run identifier");

        assert_eq!(indent.span.start(), run.span.start());
        assert!(indent.span.is_empty());
    }

    #[test]
    fn parser_feedback_indent_is_zero_width_at_the_body_start() {
        let mut scanner = ContextualScanner::new("root:\n  child").expect("source scans");
        scanner.advance();
        scanner.observe(ScannerEvent::ColonEol { in_template: false });
        scanner.observe(ScannerEvent::Indented);

        let tokens = scanner.tokens();
        let indent_index = tokens
            .iter()
            .position(|token| token.kind == TokenKind::Indent)
            .expect("indent token");
        let indent = &tokens[indent_index];
        let child = &tokens[indent_index + 1];

        assert_eq!(child.kind, TokenKind::Identifier);
        assert_eq!(
            indent.span,
            TextRange::new(child.span.start(), child.span.start()).unwrap()
        );
    }

    #[test]
    fn feedback_body_restores_separator_before_annotated_local_definition_in_parens() {
        let source = concat!(
            "call(\n",
            "  value =>\n",
            "    val n = value\n",
            "    + 1\n",
            "    @tailrec def loop(i: Int): Int =\n",
            "      if i >= n then n else loop(i + 1)\n",
            "    loop(0)\n",
            "  ,\n",
            "  other => other\n",
            ")\n",
        );
        let mut scanner = ContextualScanner::new(source).expect("source scans");
        let arrow = scanner
            .tokens
            .iter()
            .position(|token| {
                token.kind == TokenKind::Operator
                    && source.get(token.span.start() as usize..token.span.end() as usize)
                        == Some("=>")
            })
            .expect("lambda arrow");
        scanner.position = arrow;
        scanner.observe(ScannerEvent::Indented);

        let annotation = scanner
            .tokens
            .iter()
            .position(|token| {
                token.kind == TokenKind::Operator
                    && source.get(token.span.start() as usize..token.span.end() as usize)
                        == Some("@")
            })
            .expect("annotation operator");
        assert_eq!(scanner.tokens[annotation - 1].kind, TokenKind::Newline);
        assert_eq!(scanner.tokens[annotation + 1].kind, TokenKind::Identifier);

        let infix_operator = scanner
            .tokens
            .iter()
            .position(|token| {
                token.kind == TokenKind::Operator
                    && source.get(token.span.start() as usize..token.span.end() as usize)
                        == Some("+")
            })
            .expect("leading infix operator");
        assert_ne!(
            scanner.tokens[infix_operator - 1].kind,
            TokenKind::Newline,
            "the feedback separator must not split a leading infix continuation"
        );
    }

    #[test]
    fn parser_feedback_outdent_is_zero_width_at_the_closing_token() {
        let mut scanner = ContextualScanner::new("root:\n  child\nback").expect("source scans");
        scanner.advance();
        scanner.observe(ScannerEvent::ColonEol { in_template: false });
        scanner.observe(ScannerEvent::Indented);
        scanner.advance();
        scanner.advance();
        scanner.advance();
        scanner.advance();
        scanner.observe(ScannerEvent::Outdented);

        let tokens = scanner.tokens();
        let outdent_index = tokens
            .iter()
            .position(|token| token.kind == TokenKind::Outdent)
            .expect("outdent token");
        let outdent = &tokens[outdent_index];
        let back = &tokens[outdent_index + 1];

        assert_eq!(back.kind, TokenKind::Identifier);
        assert_eq!(
            outdent.span,
            TextRange::new(back.span.start(), back.span.start()).unwrap()
        );
    }

    #[test]
    fn parser_feedback_outdent_closes_a_named_case_body_region_before_existing_outdent() {
        let mut scanner = ContextualScanner::new("root\n  child\nback").expect("source scans");
        let child_index = scanner
            .tokens
            .iter()
            .position(|token| {
                token.kind == TokenKind::Identifier
                    && scanner
                        .source
                        .get(token.span.start() as usize..token.span.end() as usize)
                        == Some("child")
            })
            .expect("child token");
        let indent_offset = scanner.tokens[child_index].span.start();
        scanner.tokens.insert(
            child_index,
            Token::new(
                TokenKind::Indent,
                TextRange::new(indent_offset, indent_offset).unwrap(),
            ),
        );
        let back_index = scanner
            .tokens
            .iter()
            .position(|token| {
                token.kind == TokenKind::Identifier
                    && scanner
                        .source
                        .get(token.span.start() as usize..token.span.end() as usize)
                        == Some("back")
            })
            .expect("back token");
        let back_offset = scanner.tokens[back_index].span.start();
        scanner.tokens.insert(
            back_index,
            Token::new(
                TokenKind::Outdent,
                TextRange::new(back_offset, back_offset).unwrap(),
            ),
        );
        scanner.position = back_index;
        scanner.feedback_regions.push(FeedbackRegion {
            kind: FeedbackRegionKind::CaseBody,
            indent_offset,
            case_offset: None,
        });

        scanner.observe(ScannerEvent::OutdentedRegion { indent_offset });

        assert!(scanner.feedback_regions.is_empty());
        assert_eq!(scanner.current().kind, TokenKind::Outdent);
        scanner.advance();
        assert_eq!(scanner.current().kind, TokenKind::Outdent);
        assert_eq!(
            scanner
                .tokens
                .iter()
                .filter(|token| token.kind == TokenKind::Outdent)
                .count(),
            2
        );
    }

    #[test]
    fn same_indent_else_closes_the_eager_then_region_only_once() {
        let source = "if cond then\n  yes\n  else\n    no\nnext";
        let mut scanner = ContextualScanner::new(source).expect("source scans");
        let yes_index = scanner
            .tokens
            .iter()
            .position(|token| {
                scanner
                    .source
                    .get(token.span.start() as usize..token.span.end() as usize)
                    == Some("yes")
            })
            .expect("then body token");
        let indent_offset = scanner
            .tokens
            .range(0..yes_index)
            .rev()
            .find(|token| token.kind == TokenKind::Indent)
            .expect("then body indent")
            .span
            .start();
        while scanner.current().kind != TokenKind::Keyword(HardKeyword::Else) {
            scanner.advance();
        }

        scanner.observe(ScannerEvent::OutdentedLayoutRegion { indent_offset });
        assert_eq!(scanner.current().kind, TokenKind::Outdent);
        scanner.advance();
        assert_eq!(
            scanner.current().kind,
            TokenKind::Keyword(HardKeyword::Else)
        );

        // Nested parser layers may report the same region closure. It must not
        // insert another Outdent before `else` or leave a duplicate eager one
        // before the following statement.
        scanner.observe(ScannerEvent::OutdentedLayoutRegion { indent_offset });
        assert_eq!(
            scanner.current().kind,
            TokenKind::Keyword(HardKeyword::Else)
        );
        let no_end = source.find("no").expect("else body").saturating_add(2) as u32;
        let next_start = source.find("next").expect("following statement") as u32;
        let outdents_between = scanner
            .tokens
            .iter()
            .filter(|token| {
                token.kind == TokenKind::Outdent
                    && token.span.start() >= no_end
                    && token.span.start() <= next_start
            })
            .count();
        assert_eq!(outdents_between, 1);
    }

    #[test]
    fn feedback_then_outdent_does_not_remove_a_later_enclosing_outdent() {
        let source = "{\n  if ready then\n    yes\n  else no\n  after\n}";
        let mut scanner = ContextualScanner::new(source).expect("source scans");
        while scanner.current().kind != TokenKind::Keyword(HardKeyword::Then) {
            scanner.advance();
        }
        scanner.observe(ScannerEvent::Indented);
        let indent_offset = scanner.lookahead(1).span.start();

        let after_index = scanner
            .tokens
            .iter()
            .position(|token| {
                scanner
                    .source
                    .get(token.span.start() as usize..token.span.end() as usize)
                    == Some("after")
            })
            .expect("following statement");
        let after_offset = scanner.tokens[after_index].span.start();
        scanner.tokens.insert(
            after_index,
            Token::new(
                TokenKind::Outdent,
                TextRange::new(after_offset, after_offset).unwrap(),
            ),
        );
        scanner.position = scanner
            .tokens
            .iter()
            .position(|token| token.kind == TokenKind::Keyword(HardKeyword::Else))
            .expect("else token");

        scanner.observe(ScannerEvent::OutdentedRegion { indent_offset });

        assert_eq!(scanner.current().kind, TokenKind::Outdent);
        assert_eq!(
            scanner
                .tokens
                .iter()
                .filter(|token| {
                    token.kind == TokenKind::Outdent && token.span.start() == after_offset
                })
                .count(),
            1,
            "closing the feedback region must not delete the later boundary",
        );
    }

    #[test]
    fn named_layout_outdent_closes_an_eager_match_case_region() {
        let mut scanner = ContextualScanner::new("root\n  child\nback").expect("source scans");
        let child_index = scanner
            .tokens
            .iter()
            .position(|token| {
                token.kind == TokenKind::Identifier
                    && scanner
                        .source
                        .get(token.span.start() as usize..token.span.end() as usize)
                        == Some("child")
            })
            .expect("child token");
        let indent_offset = scanner.tokens[child_index].span.start();
        scanner.tokens.insert(
            child_index,
            Token::new(
                TokenKind::Indent,
                TextRange::new(indent_offset, indent_offset).unwrap(),
            ),
        );
        let back_index = scanner
            .tokens
            .iter()
            .position(|token| {
                token.kind == TokenKind::Identifier
                    && scanner
                        .source
                        .get(token.span.start() as usize..token.span.end() as usize)
                        == Some("back")
            })
            .expect("back token");
        scanner.position = back_index;

        scanner.observe(ScannerEvent::OutdentedLayoutRegion { indent_offset });

        assert!(scanner.feedback_regions.is_empty());
        assert_eq!(scanner.current().kind, TokenKind::Outdent);
        assert_eq!(scanner.lookahead(1).kind, TokenKind::Identifier);
    }

    #[test]
    fn end_marker_closes_a_match_case_region_at_the_same_indentation() {
        let source = "def f = {\n    value match\n    case A => a\n    end match\n  }";
        let mut scanner = ContextualScanner::new(source).expect("source scans");
        let match_index = scanner
            .tokens
            .iter()
            .position(|token| token.kind == TokenKind::Keyword(HardKeyword::Match))
            .expect("match token");
        scanner.position = match_index;
        scanner.observe(ScannerEvent::MatchCasesIndented);
        let marker_index = scanner
            .tokens
            .iter()
            .position(|token| token.kind == TokenKind::EndMarker)
            .expect("end marker token");
        let case_index = scanner
            .tokens
            .iter()
            .position(|token| token.kind == TokenKind::Keyword(HardKeyword::Case))
            .expect("case token");
        let indent_offset = scanner.tokens[case_index].span.start();
        scanner.position = marker_index;
        scanner.observe(ScannerEvent::OutdentedLayoutRegion { indent_offset });

        assert_eq!(scanner.current().kind, TokenKind::Outdent);
        assert_eq!(scanner.lookahead(1).kind, TokenKind::EndMarker);
    }

    #[test]
    fn outdented_layout_closes_a_then_body_before_an_aligned_else() {
        let source = "def f =\n  if test then\n    one()\n    else\n      two()";
        let mut scanner = ContextualScanner::new(source).expect("source scans");
        let then_index = scanner
            .tokens
            .iter()
            .position(|token| token.kind == TokenKind::Keyword(HardKeyword::Then))
            .expect("then token");
        let body_indent = scanner
            .tokens
            .iter()
            .skip(then_index + 1)
            .find(|token| token.kind == TokenKind::Indent)
            .expect("then body indent")
            .span
            .start();
        let else_index = scanner
            .tokens
            .iter()
            .position(|token| token.kind == TokenKind::Keyword(HardKeyword::Else))
            .expect("else token");
        scanner.position = else_index;

        scanner.observe(ScannerEvent::OutdentedLayoutRegion {
            indent_offset: body_indent,
        });

        assert_eq!(scanner.current().kind, TokenKind::Outdent);
        assert_eq!(
            scanner.lookahead(1).kind,
            TokenKind::Keyword(HardKeyword::Else)
        );
    }

    #[test]
    fn named_layout_outdent_does_not_close_at_same_indent_without_end_marker() {
        let source = "def f = {\n    value match\n    case A => a\n    next\n  }";
        let mut scanner = ContextualScanner::new(source).expect("source scans");
        let match_index = scanner
            .tokens
            .iter()
            .position(|token| token.kind == TokenKind::Keyword(HardKeyword::Match))
            .expect("match token");
        scanner.position = match_index;
        scanner.observe(ScannerEvent::MatchCasesIndented);
        let next_index = scanner
            .tokens
            .iter()
            .position(|token| {
                token.kind == TokenKind::Identifier
                    && source.get(token.span.start() as usize..token.span.end() as usize)
                        == Some("next")
            })
            .expect("following identifier");
        let case_index = scanner
            .tokens
            .iter()
            .position(|token| token.kind == TokenKind::Keyword(HardKeyword::Case))
            .expect("case token");
        scanner.position = next_index;

        scanner.observe(ScannerEvent::OutdentedLayoutRegion {
            indent_offset: scanner.tokens[case_index].span.start(),
        });

        assert_eq!(scanner.current().kind, TokenKind::Identifier);
    }

    #[test]
    fn match_case_owner_closes_feedback_region_at_aligned_following_statement() {
        let source = "def f = {\n    value match\n    case A => a\n    next\n  }";
        let mut scanner = ContextualScanner::new(source).expect("source scans");
        let match_index = scanner
            .tokens
            .iter()
            .position(|token| token.kind == TokenKind::Keyword(HardKeyword::Match))
            .expect("match token");
        scanner.position = match_index;
        scanner.observe(ScannerEvent::MatchCasesIndented);
        let indent_offset = scanner
            .tokens
            .iter()
            .find(|token| token.kind == TokenKind::Keyword(HardKeyword::Case))
            .expect("case token")
            .span
            .start();
        scanner.position = scanner
            .tokens
            .iter()
            .position(|token| {
                token.kind == TokenKind::Identifier
                    && source.get(token.span.start() as usize..token.span.end() as usize)
                        == Some("next")
            })
            .expect("following statement");

        scanner.observe(ScannerEvent::MatchCasesClosed {
            indent_offset: indent_offset + 1,
        });

        assert_eq!(scanner.feedback_regions.len(), 1);
        assert_eq!(scanner.current().kind, TokenKind::Identifier);

        scanner.observe(ScannerEvent::MatchCasesClosed { indent_offset });

        assert!(scanner.feedback_regions.is_empty());
        assert_eq!(scanner.current().kind, TokenKind::Outdent);
        assert_eq!(scanner.lookahead(1).kind, TokenKind::Identifier);
    }

    #[test]
    fn match_case_owner_does_not_close_before_an_aligned_sibling_case() {
        let source = "def f = {\n    value match\n    case A => a\n    case B => b\n  }";
        let mut scanner = ContextualScanner::new(source).expect("source scans");
        let match_index = scanner
            .tokens
            .iter()
            .position(|token| token.kind == TokenKind::Keyword(HardKeyword::Match))
            .expect("match token");
        scanner.position = match_index;
        scanner.observe(ScannerEvent::MatchCasesIndented);
        let cases: Vec<_> = scanner
            .tokens
            .iter()
            .filter(|token| token.kind == TokenKind::Keyword(HardKeyword::Case))
            .map(|token| token.span.start())
            .collect();
        scanner.position = scanner
            .tokens
            .iter()
            .position(|token| {
                token.kind == TokenKind::Keyword(HardKeyword::Case)
                    && token.span.start() == cases[1]
            })
            .expect("second case token");

        scanner.observe(ScannerEvent::MatchCasesClosed {
            indent_offset: cases[0],
        });

        assert_eq!(scanner.feedback_regions.len(), 1);
        assert_eq!(
            scanner.current().kind,
            TokenKind::Keyword(HardKeyword::Case)
        );
    }

    #[test]
    fn match_case_closure_keeps_the_outer_infix_continuation_in_its_case_body() {
        let source = "    case A =>\n      false\n  ||rhs";
        let mut scanner = ContextualScanner::new(source).expect("source scans");
        let case = scanner
            .tokens
            .iter()
            .find(|token| token.kind == TokenKind::Keyword(HardKeyword::Case))
            .expect("match case")
            .clone();
        let false_token = scanner
            .tokens
            .iter()
            .find(|token| token.kind == TokenKind::Keyword(HardKeyword::False))
            .expect("case body")
            .clone();
        let operator_start = source.find("||rhs").expect("infix continuation") as u32;
        let operator_index = scanner
            .tokens
            .iter()
            .position(|token| {
                token.kind == TokenKind::Operator && token.span.start() == operator_start
            })
            .expect("operator token");
        let operator = scanner.tokens[operator_index].clone();
        let rhs = scanner
            .tokens
            .iter()
            .find(|token| {
                token.kind == TokenKind::Identifier
                    && source.get(token.span.start() as usize..token.span.end() as usize)
                        == Some("rhs")
            })
            .expect("infix operand")
            .clone();
        let indent_offset = case.span.start();
        let synthetic_outdent = || {
            Token::new(
                TokenKind::Outdent,
                TextRange::new(operator_start, operator_start).expect("empty outdent span"),
            )
        };
        scanner.tokens = vec![
            Token::new(
                TokenKind::Indent,
                TextRange::new(indent_offset, indent_offset).expect("empty indent span"),
            ),
            case,
            false_token,
            synthetic_outdent(),
            synthetic_outdent(),
            operator,
            rhs,
            Token::new(
                TokenKind::Eof,
                TextRange::new(source.len() as u32, source.len() as u32).expect("empty EOF span"),
            ),
        ]
        .into();
        scanner.position = 3;
        assert_eq!(
            scanner.innermost_open_indent_offset(scanner.position),
            Some(indent_offset)
        );

        scanner.observe(ScannerEvent::MatchCasesClosed { indent_offset });

        assert_eq!(scanner.current().kind, TokenKind::Outdent);
        assert_eq!(scanner.lookahead(1).kind, TokenKind::Operator);
        assert_eq!(scanner.lookahead(2).kind, TokenKind::Newline);
        assert_eq!(scanner.lookahead(3).kind, TokenKind::Identifier);
        assert!(
            scanner
                .tokens()
                .windows(2)
                .all(|pair| { pair[0].span.end() <= pair[1].span.start() })
        );
    }

    #[test]
    fn parser_feedback_nested_outdents_at_eof_share_the_eof_offset() {
        let source = "root:\n  child:\n    leaf";
        let mut scanner = ContextualScanner::new(source).expect("source scans");
        scanner.advance();
        scanner.observe(ScannerEvent::ColonEol { in_template: false });
        scanner.observe(ScannerEvent::Indented);
        scanner.advance();
        scanner.advance();
        scanner.advance();
        scanner.observe(ScannerEvent::ColonEol { in_template: false });
        scanner.observe(ScannerEvent::Indented);
        scanner.advance();
        scanner.advance();
        scanner.advance();
        scanner.advance();
        scanner.observe(ScannerEvent::Outdented);
        scanner.advance();
        scanner.observe(ScannerEvent::Outdented);

        let eof = scanner
            .tokens()
            .iter()
            .find(|token| token.kind == TokenKind::Eof)
            .expect("EOF token");
        let outdents: Vec<_> = scanner
            .tokens()
            .iter()
            .filter(|token| token.kind == TokenKind::Outdent)
            .collect();

        assert_eq!(outdents.len(), 2);
        assert!(outdents.iter().all(|token| token.span == eof.span));
        assert_eq!(
            eof.span,
            TextRange::new(source.len() as u32, source.len() as u32).unwrap()
        );
    }

    #[test]
    fn forwards_recoverable_raw_diagnostics() {
        let scanner = ContextualScanner::new("\"unclosed").expect("source scans");

        assert_eq!(scanner.diagnostics().len(), 1);
    }

    #[test]
    fn forwards_mixed_raw_and_xml_diagnostics_in_source_order() {
        let scanner = ContextualScanner::new("<root \0").expect("source scans");

        assert_eq!(scanner.diagnostics().len(), 2);
        assert_eq!(
            scanner.diagnostics()[0].issue(),
            &LexerIssue::UnsupportedSourceCharacter { character: '\0' }
        );
        assert_eq!(
            scanner.diagnostics()[0].span(),
            TextRange::new(6, 7).unwrap()
        );
        assert_eq!(
            scanner.diagnostics()[0].severity(),
            DiagnosticSeverity::Error
        );
        assert_eq!(
            xml_issue(&scanner.diagnostics()[1]),
            &XmlIssue::UnterminatedTag
        );
        assert_eq!(
            scanner.diagnostics()[1].span(),
            TextRange::new(7, 7).unwrap()
        );
        assert_eq!(
            scanner.diagnostics()[1].severity(),
            DiagnosticSeverity::Error
        );
    }

    #[test]
    fn forwards_unterminated_xml_element_diagnostic() {
        let source = "<item>text";
        let scanner = ContextualScanner::new(source).expect("source scans");

        assert_eq!(scanner.diagnostics().len(), 1);
        assert_eq!(
            xml_issue(&scanner.diagnostics()[0]),
            &XmlIssue::UnterminatedTag
        );
        assert_eq!(
            scanner.diagnostics()[0].span(),
            TextRange::new(source.len() as u32, source.len() as u32).expect("valid range")
        );
    }

    #[test]
    fn forwards_an_incomplete_xml_attribute_diagnostic() {
        let scanner = ContextualScanner::new("<item id=").expect("source scans");

        assert_eq!(scanner.diagnostics().len(), 1);
        assert_eq!(
            xml_issue(&scanner.diagnostics()[0]),
            &XmlIssue::AttributeValueExpectedAfterEquals
        );
    }

    #[test]
    fn forwards_an_invalid_xml_attribute_name_diagnostic() {
        let source = "<item 123/>";
        let scanner = ContextualScanner::new(source).expect("source scans");

        assert_eq!(scanner.diagnostics().len(), 1);
        assert_eq!(
            xml_issue(&scanner.diagnostics()[0]),
            &XmlIssue::AttributeNameExpected
        );
        assert_eq!(
            scanner.diagnostics()[0].span(),
            TextRange::new(6, 9).expect("valid range")
        );
    }

    #[test]
    fn accepts_string_literals_inside_xml_attribute_expressions() {
        let scanner = ContextualScanner::new(r#"<item title={"hello"}/>"#).expect("source scans");

        assert!(scanner.diagnostics().is_empty());
    }

    #[test]
    fn forwards_an_unterminated_xml_attribute_expression_diagnostic() {
        let source = "<item enabled={flag";
        let scanner = ContextualScanner::new(source).expect("source scans");

        assert_eq!(scanner.diagnostics().len(), 1);
        assert_eq!(
            xml_issue(&scanner.diagnostics()[0]),
            &XmlIssue::AttributeExpressionMustBeClosed
        );
        assert_eq!(
            scanner.diagnostics()[0].span(),
            TextRange::new(source.len() as u32, source.len() as u32).expect("valid range")
        );
    }

    #[test]
    fn forwards_malformed_cdata_diagnostic_and_reaches_the_following_xml_literal() {
        let source = "<root><![CDATA[text]]x></root>\n<ok/>";
        let scanner = ContextualScanner::new(source).expect("source scans");
        let following_xml = source.find("<ok/>").expect("following XML literal") as u32;

        assert_eq!(scanner.diagnostics().len(), 1);
        assert_eq!(
            xml_issue(&scanner.diagnostics()[0]),
            &XmlIssue::UnterminatedCdata
        );
        assert!(
            scanner
                .tokens()
                .iter()
                .any(|token| token.kind == TokenKind::XmlStart
                    && token.span.start() == following_xml)
        );
        assert_eq!(
            scanner.tokens().last().map(|token| token.kind),
            Some(TokenKind::Eof)
        );
    }

    #[test]
    fn forwards_an_invalid_xml_closing_tag_diagnostic() {
        let source = "<root></root id>";
        let scanner = ContextualScanner::new(source).expect("source scans");

        assert_eq!(scanner.diagnostics().len(), 1);
        assert_eq!(
            xml_issue(&scanner.diagnostics()[0]),
            &XmlIssue::ClosingTagCannotContainAttributes
        );
        assert_eq!(
            scanner.diagnostics()[0].span(),
            TextRange::new(13, 15).expect("valid range")
        );
    }

    #[test]
    fn taking_diagnostics_preserves_tokens_and_cursor() {
        let mut scanner = ContextualScanner::new("val n = 0x").unwrap();
        scanner.next();
        let tokens = scanner.tokens().to_vec();
        let expected = scanner.diagnostics().to_vec();
        assert_eq!(expected.len(), 1);
        assert_eq!(scanner.take_diagnostics(), expected);
        assert!(scanner.diagnostics().is_empty());
        assert_eq!(scanner.tokens(), tokens);
        assert_eq!(scanner.next(), tokens.get(1));
    }

    #[test]
    fn forwards_mismatched_xml_tag_names_without_rendering_them() {
        let source = "<outer></inner>";
        let scanner = ContextualScanner::new(source).expect("source scans");

        assert_eq!(scanner.diagnostics().len(), 1);
        assert_eq!(
            scanner.diagnostics()[0].issue(),
            &LexerIssue::Xml(XmlIssue::MismatchedClosingTag {
                expected: "outer".to_owned(),
                found: "inner".to_owned(),
            })
        );
        assert_eq!(
            scanner.diagnostics()[0].span(),
            TextRange::new((source.len() - 1) as u32, source.len() as u32).unwrap()
        );
        assert_eq!(
            scanner.diagnostics()[0].severity(),
            DiagnosticSeverity::Error
        );
    }

    #[test]
    fn diagnoses_incomparable_indentation_prefixes() {
        let source = "if ready then\n  first\n\tsecond";
        let scanner = ContextualScanner::new(source).expect("source scans");

        assert_eq!(scanner.diagnostics().len(), 1);
        assert_eq!(
            scanner.diagnostics()[0].issue(),
            &LexerIssue::IncompatibleIndentationPrefixes
        );
        assert_eq!(
            scanner.diagnostics()[0].severity(),
            DiagnosticSeverity::Error
        );
        assert_eq!(
            scanner.diagnostics()[0].span(),
            TextRange::new(22, 23).expect("indentation prefix span is valid")
        );
    }

    #[test]
    fn keeps_each_incomparable_indentation_diagnostic_typed_and_ordered() {
        let source = "if ready then\n  first\n\tsecond\nif another then\n    third\n \tfourth";
        let scanner = ContextualScanner::new(source).expect("source scans");

        assert_eq!(scanner.diagnostics().len(), 2);
        assert_eq!(
            scanner
                .diagnostics()
                .iter()
                .map(LexerDiagnostic::issue)
                .collect::<Vec<_>>(),
            [
                &LexerIssue::IncompatibleIndentationPrefixes,
                &LexerIssue::IncompatibleIndentationPrefixes,
            ]
        );
        assert_eq!(
            scanner
                .diagnostics()
                .iter()
                .map(LexerDiagnostic::span)
                .collect::<Vec<_>>(),
            [
                TextRange::new(22, 23).expect("first prefix range is valid"),
                TextRange::new(56, 58).expect("second prefix range is valid"),
            ]
        );
    }

    #[test]
    fn handles_unicode_before_a_trailing_newline() {
        let scanner = ContextualScanner::new("val café = \"żółw\"\n").expect("source scans");

        assert_eq!(
            scanner.tokens().last().map(|token| token.kind),
            Some(TokenKind::Eof)
        );
    }
}

#[cfg(test)]
mod cancellation_tests;
