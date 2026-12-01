//! Shared parsing infrastructure for class, trait, and object template bodies.
//!
//! A template body is a source-ordered list of members.  Unlike an expression
//! block, it must retain every entry, including expressions, because later
//! definition parsing and semantic phases decide how those entries are
//! interpreted.  The actual class-like definition parser is layered on top of
//! this helper.

use dotty_core::ast::{Modifier, Modifiers, ValDef};
use dotty_core::{HardKeyword, Name, Punctuation, TermName, TokenKind, TreeId, TreeKind, Untyped};

use crate::{Location, ParseIssue, Parser, TemplateIssue};

/// Delimiters accepted by the template-body parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TemplateBody {
    Braced,
    Indented,
}

pub(crate) struct TemplateBodyResult {
    pub self_val: Option<TreeId<Untyped>>,
    pub members: Vec<TreeId<Untyped>>,
}

impl<'src, 'names, S> Parser<'src, 'names, S>
where
    S: dotty_core::TokenSource,
{
    pub(crate) fn with_end_marker_owner<R>(
        &mut self,
        owner: Name,
        parse: impl FnOnce(&mut Self) -> R,
    ) -> R {
        self.end_marker_owners.push(Some(owner));
        let result = parse(self);
        let popped_owner = self.end_marker_owners.pop();
        debug_assert_eq!(popped_owner, Some(Some(owner)));
        result
    }

    /// Parses a template body and preserves all statements in source order.
    ///
    /// The opening and closing delimiter belong to this helper.  In the
    /// indented form the scanner has already classified the layout and the
    /// parser only consumes the resulting `Indent`/`Outdent` tokens.
    #[cfg(test)]
    pub(crate) fn parse_template_body(&mut self, body: TemplateBody) -> TemplateBodyResult {
        self.parse_template_body_with_feedback_and_owner(body, None, None, false)
    }

    pub(crate) fn parse_template_body_with_feedback_and_owner(
        &mut self,
        body: TemplateBody,
        feedback_indent: Option<u32>,
        expected_end_marker: Option<Name>,
        delimiter_terminates: bool,
    ) -> TemplateBodyResult {
        self.with_nesting(crate::ParseKind::Expr, |parser| {
            parser.parse_template_body_inner(
                body,
                feedback_indent,
                expected_end_marker,
                delimiter_terminates,
            )
        })
        .unwrap_or_else(|error| {
            if let Some(indent_offset) = feedback_indent {
                self.observe_outdented_region(indent_offset);
            }
            TemplateBodyResult {
                self_val: None,
                members: vec![error],
            }
        })
    }

    fn parse_template_body_inner(
        &mut self,
        body: TemplateBody,
        feedback_indent: Option<u32>,
        expected_end_marker: Option<Name>,
        delimiter_terminates: bool,
    ) -> TemplateBodyResult {
        let (opening, closing) = match body {
            TemplateBody::Braced => (
                TokenKind::Punctuation(Punctuation::LeftBrace),
                TokenKind::Punctuation(Punctuation::RightBrace),
            ),
            TemplateBody::Indented => (TokenKind::Indent, TokenKind::Outdent),
        };
        if !self.expect(opening) {
            return TemplateBodyResult {
                self_val: None,
                members: Vec::new(),
            };
        }

        let body_indent = self.source_line_indent_prefix(self.current().span.start());
        self.end_marker_owners.push(expected_end_marker);
        let result = self.with_placeholder_scope(|parser| {
            parser.with_location(Location::InBlock, |parser| {
                parser.with_block_end(Some(closing), |parser| {
                    parser.parse_template_members(
                        closing,
                        body_indent,
                        expected_end_marker,
                        delimiter_terminates,
                    )
                })
            })
        });
        let popped_owner = self.end_marker_owners.pop();
        debug_assert_eq!(popped_owner, Some(expected_end_marker));
        // A marker owned by this template or an ancestor can be the effective
        // end of an indented body even when the scanner emitted no Outdent.
        let closes_at_end_marker =
            body == TemplateBody::Indented && self.current().kind == TokenKind::EndMarker;
        let closes_at_eof = body == TemplateBody::Indented && self.current().kind == TokenKind::Eof;
        let closes_at_delimiter = delimiter_terminates
            && body == TemplateBody::Indented
            && matches!(
                self.current().kind,
                TokenKind::Punctuation(Punctuation::Comma | Punctuation::RightParen)
            );
        if body == TemplateBody::Indented && !closes_at_delimiter {
            if let Some(indent_offset) = feedback_indent {
                self.observe_outdented_region(indent_offset);
            } else if self.current().kind != TokenKind::Outdent && !closes_at_delimiter {
                self.observe_outdented();
            }
        }
        if !self.accept(closing)
            && !(closes_at_end_marker && self.current().kind == TokenKind::EndMarker)
            && !closes_at_eof
            && !closes_at_delimiter
        {
            self.report_issue(ParseIssue::Template(TemplateIssue::ExpectedBodyEnd {
                expected: closing,
                found: self.current().kind,
            }));
        }

        result
    }

    fn current_end_marker_matches_name(&mut self, expected: Name) -> bool {
        if self.current().kind != TokenKind::EndMarker {
            return false;
        }
        let target = self.cursor.lookahead(1).clone();
        if !matches!(
            target.kind,
            TokenKind::Identifier | TokenKind::BackquotedIdentifier
        ) {
            return false;
        }
        self.names.resolve(expected.text())
            == self.name_text(target.kind, target.span).unwrap_or_default()
    }

    fn current_end_marker_matches_ancestor(&mut self) -> bool {
        let owners: Vec<_> = self
            .end_marker_owners
            .iter()
            .take(self.end_marker_owners.len().saturating_sub(1))
            .filter_map(|owner| *owner)
            .collect();
        owners
            .into_iter()
            .any(|owner| self.current_end_marker_matches_name(owner))
    }

    pub(crate) fn current_end_marker_matches_active_template(&mut self) -> bool {
        let owners: Vec<_> = self
            .end_marker_owners
            .iter()
            .filter_map(|owner| *owner)
            .collect();
        owners
            .into_iter()
            .any(|owner| self.current_end_marker_matches_name(owner))
    }

    fn parse_template_members(
        &mut self,
        closing: TokenKind,
        body_indent: &str,
        expected_end_marker: Option<Name>,
        delimiter_terminates: bool,
    ) -> TemplateBodyResult {
        let mut members = Vec::new();
        let mut unclosed_call = None;
        self.consume_template_separators(closing);
        let self_val = self.parse_template_self();
        self.consume_template_separators(closing);

        loop {
            if self.current().kind == TokenKind::EndMarker {
                if self.end_marker_matches_next(members.last().copied()) {
                    if !self.consume_end_marker(members.last().copied()) {
                        break;
                    }
                    self.consume_template_separators(closing);
                    continue;
                }
                if expected_end_marker
                    .is_some_and(|owner| self.current_end_marker_matches_name(owner))
                {
                    break;
                }
                if self.current_end_marker_matches_ancestor() {
                    break;
                }
                if self.current_end_marker_matches_active_construct() {
                    break;
                }
                if !self.consume_end_marker(members.last().copied()) {
                    break;
                }
                self.consume_template_separators(closing);
                continue;
            }
            if !members.is_empty()
                && closing == TokenKind::Outdent
                && !self.last_advance_was_outdent
            {
                self.feedback_template_outdent(body_indent);
            }
            if closing == TokenKind::Outdent
                && self.current().kind == TokenKind::Outdent
                && self.end_marker_matches_after_outdent(members.last().copied())
            {
                // The eager outdent can precede a marker for the member that
                // just finished. That marker closes the member, not this
                // enclosing template, so leave it for the ordinary marker
                // path before deciding that this body has ended.
                self.advance();
                while matches!(
                    self.current().kind,
                    TokenKind::Newline | TokenKind::Newlines | TokenKind::Outdent
                ) {
                    self.advance();
                }
                continue;
            }
            if closing == TokenKind::Outdent
                && self.current().kind == TokenKind::Outdent
                && self.outdent_precedes_template_member(body_indent)
            {
                // A nested expression can leave its own closing Outdent
                // visible before the next member at this template's
                // indentation. Consume that nested boundary without closing
                // the template itself.
                self.advance();
                self.consume_template_separators(closing);
                continue;
            }
            if self.template_body_ended(closing) {
                break;
            }

            let checkpoint = self.cursor.checkpoint();
            self.last_advance_was_outdent = false;
            let allow_secondary_constructor = self.context.secondary_constructor_allowed
                && (self.current().kind == TokenKind::Keyword(HardKeyword::Def)
                    || self.starts_definition_prefix());
            let diagnostics_start = self.diagnostics.len();
            let calls_start = self.call_arguments.len();
            let statement = self
                .with_secondary_constructor_allowed(allow_secondary_constructor, |parser| {
                    parser.parse_statement(Location::InBlock)
                });
            if let Some((relative, _)) = self.call_arguments[calls_start..]
                .iter()
                .enumerate()
                .rev()
                .find(|(_, list)| {
                    list.unfinished.is_some() && !list.recovery_diagnostics.is_empty()
                })
            {
                unclosed_call = Some(calls_start + relative);
            }
            let ended_nested_indented_body = self.last_advance_was_outdent;
            match statement {
                crate::statements::ParsedStatement::Definition(tree)
                | crate::statements::ParsedStatement::Expression(tree) => members.push(tree),
                crate::statements::ParsedStatement::Many(trees) => members.extend(trees),
            }

            if !self.cursor.progressed_since(checkpoint) {
                self.report_issue(ParseIssue::Template(TemplateIssue::BodyNoProgress {
                    found: self.current().kind,
                }));
                let recovery_checkpoint = self.cursor.checkpoint();
                self.advance();
                if !self.cursor.progressed_since(recovery_checkpoint) {
                    break;
                }
            }

            let delimiter_closes_body = delimiter_terminates
                && closing == TokenKind::Outdent
                && matches!(
                    self.current().kind,
                    TokenKind::Punctuation(Punctuation::Comma | Punctuation::RightParen)
                );
            if delimiter_closes_body {
                self.observe_outdented_by_delimiter();
                break;
            }
            if closing == TokenKind::Outdent {
                // A nested method/body parser may already have consumed its
                // own Outdent. Re-check before consuming the following
                // newline, or the template's closing Outdent can be delayed
                // until after the next enclosing statement.
                self.feedback_template_outdent(body_indent);
            }
            if self.current().kind == TokenKind::EndMarker {
                if self.end_marker_matches_next(members.last().copied()) {
                    if !self.consume_end_marker(members.last().copied()) {
                        return TemplateBodyResult { self_val, members };
                    }
                } else if expected_end_marker
                    .is_some_and(|owner| self.current_end_marker_matches_name(owner))
                    || self.current_end_marker_matches_ancestor()
                    || self.current_end_marker_matches_active_construct()
                {
                    // A completed member can share the enclosing template's
                    // name. Give that member its marker before considering
                    // the active owners, as at the start of this loop.
                    break;
                } else if !self.consume_end_marker(members.last().copied()) {
                    return TemplateBodyResult { self_val, members };
                }
                self.consume_template_separators(closing);
                continue;
            }
            if self.is_template_separator(self.current().kind) {
                self.consume_template_separators(closing);
            } else if ended_nested_indented_body && !self.template_body_ended(closing) {
                // The nested body's Outdent is also the boundary before the
                // next statement/member, including inside a braced template
                // where the outer body itself has no layout delimiter.
            } else if !self.template_body_ended(closing) {
                let separator_start = self.diagnostics.len();
                let boundary = self.current().span.start();
                self.recover_statement_separator(
                    diagnostics_start,
                    ParseIssue::Template(TemplateIssue::ExpectedMemberSeparator {
                        found: self.current().kind,
                    }),
                );
                // A missing physical ')' keeps suppressing layout newlines in
                // later members. Preserve the active recovery's provenance for
                // those separator cascades, but never claim a same-line error.
                let newline = dotty_core::TextRange::new(self.last_real_token_end, boundary)
                    .ok()
                    .and_then(|range| self.source.slice(range).ok())
                    .is_some_and(|text| text.chars().any(dotty_core::is_line_break_char));
                if self.diagnostics.len() == separator_start + 1
                    && let Some(owner) = unclosed_call
                    && (self.call_arguments[owner].range.end() == boundary || newline)
                {
                    let mut owners = self.call_arguments[owner].recovery_diagnostics.to_vec();
                    owners.push(separator_start);
                    self.call_arguments[owner].recovery_diagnostics = owners.into_boxed_slice();
                }
                self.consume_template_separators(closing);
            }
        }

        TemplateBodyResult { self_val, members }
    }

    fn parse_template_self(&mut self) -> Option<TreeId<Untyped>> {
        if !self.starts_template_self() {
            return None;
        }

        let mark = self.mark();
        let is_this = self.current().kind == TokenKind::Keyword(HardKeyword::This);
        let name = if is_this {
            self.advance();
            TermName::new(self.names.intern("_"))
        } else {
            match self.intern_current_term_name() {
                Ok(name) => {
                    self.advance();
                    name
                }
                Err(_) => return None,
            }
        };
        let has_colon = self.accept_self_colon();
        if is_this && !has_colon {
            self.report_issue(ParseIssue::Template(TemplateIssue::ExpectedSelfTypeColon {
                found: self.current().kind,
            }));
        }
        let tpt = if has_colon {
            self.with_parse_kind(crate::ParseKind::Type, |parser| parser.parse_infix_type())
        } else {
            self.synthetic_type_tree_at(mark.start())
        };
        if self.starts_unsupported_self_type_tail() {
            self.report_issue(ParseIssue::Template(
                TemplateIssue::CompoundSelfTypeUnsupported {
                    found: self.current().kind,
                },
            ));
            self.recover_self_type_tail();
        }
        if self.current_is_arrow() {
            self.observe_self_arrow();
            self.advance();
        } else {
            self.report_issue(ParseIssue::Template(TemplateIssue::ExpectedSelfTypeArrow {
                found: self.current().kind,
            }));
        }

        Some(self.alloc_from(
            mark,
            TreeKind::ValDef(ValDef {
                name,
                tpt,
                rhs: None,
                metadata: Modifiers {
                    modifiers: vec![Modifier::PrivateLocal],
                    ..Modifiers::default()
                },
            }),
        ))
    }

    fn starts_unsupported_self_type_tail(&mut self) -> bool {
        match self.current().kind {
            TokenKind::Operator | TokenKind::ColonOp => !self.current_is_arrow(),
            TokenKind::Keyword(HardKeyword::With) => true,
            TokenKind::Punctuation(Punctuation::LeftBracket) => true,
            TokenKind::Identifier | TokenKind::BackquotedIdentifier => {
                matches!(
                    self.cursor.lookahead(1).kind,
                    TokenKind::Identifier | TokenKind::BackquotedIdentifier
                )
            }
            _ => false,
        }
    }

    fn recover_self_type_tail(&mut self) {
        while !self.current_is_arrow()
            && !matches!(
                self.current().kind,
                TokenKind::Newline
                    | TokenKind::Newlines
                    | TokenKind::Indent
                    | TokenKind::Outdent
                    | TokenKind::Eof
                    | TokenKind::Punctuation(Punctuation::RightBrace)
            )
        {
            let checkpoint = self.cursor.checkpoint();
            self.advance();
            if !self.cursor.progressed_since(checkpoint) {
                break;
            }
        }
    }

    fn starts_template_self(&mut self) -> bool {
        let is_name = matches!(
            self.current().kind,
            TokenKind::Identifier
                | TokenKind::BackquotedIdentifier
                | TokenKind::Keyword(HardKeyword::This)
        );
        if !is_name {
            return false;
        }
        if self.lookahead_is_arrow(1) {
            return true;
        }
        if !is_self_colon(self.cursor.lookahead(1).kind) {
            return false;
        }
        let mut offset = 2;
        loop {
            let token = self.cursor.lookahead(offset);
            if token.kind == TokenKind::Punctuation(Punctuation::LeftBrace) {
                let previous = self.cursor.lookahead(offset.saturating_sub(1));
                if previous.kind == TokenKind::Operator
                    && self.source.slice(previous.span).ok() == Some("^")
                {
                    let mut depth = 0usize;
                    loop {
                        match self.cursor.lookahead(offset).kind {
                            TokenKind::Punctuation(Punctuation::LeftBrace) => depth += 1,
                            TokenKind::Punctuation(Punctuation::RightBrace) => {
                                depth -= 1;
                                if depth == 0 {
                                    offset = offset.saturating_add(1);
                                    break;
                                }
                            }
                            TokenKind::Eof => return false,
                            _ => {}
                        }
                        offset = offset.saturating_add(1);
                    }
                    continue;
                }
                return false;
            }
            if matches!(token.kind, TokenKind::Newline | TokenKind::Newlines) {
                let operator = self.cursor.lookahead(offset.saturating_sub(1)).clone();
                if !self.is_infix_type_operator_token(&operator) {
                    return false;
                }
                while matches!(
                    self.cursor.lookahead(offset).kind,
                    TokenKind::Newline | TokenKind::Newlines
                ) {
                    offset = offset.saturating_add(1);
                }
                let operand = self.cursor.lookahead(offset).clone();
                if !self.can_start_type_operand(&operand) {
                    return false;
                }
                continue;
            }
            if matches!(
                token.kind,
                TokenKind::Indent
                    | TokenKind::Outdent
                    | TokenKind::Eof
                    | TokenKind::Punctuation(Punctuation::RightBrace)
            ) {
                return false;
            }
            if self.lookahead_is_arrow(offset) {
                return true;
            }
            offset = offset.saturating_add(1);
        }
    }

    fn is_infix_type_operator_token(&self, token: &dotty_core::Token) -> bool {
        if !matches!(
            token.kind,
            TokenKind::Identifier
                | TokenKind::BackquotedIdentifier
                | TokenKind::Operator
                | TokenKind::ColonOp
        ) {
            return false;
        }

        !self.is_arrow_token(token)
            && !matches!(
                self.source.slice(token.span).ok(),
                Some("=" | "<-" | "←" | "->" | "?=>" | "?->" | ":" | "<:" | ">:" | "#" | "^")
            )
    }

    fn accept_self_colon(&mut self) -> bool {
        if is_self_colon(self.current().kind) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn feedback_template_outdent(&mut self, body_indent: &str) {
        let indent_offset = if matches!(
            self.current().kind,
            TokenKind::Newline | TokenKind::Newlines
        ) {
            self.cursor.lookahead(1).span.start()
        } else {
            self.current().span.start()
        };
        if self.current().kind != TokenKind::Eof
            && self.current().kind != TokenKind::Outdent
            && self.current().kind != TokenKind::Punctuation(dotty_core::Punctuation::RightBrace)
            && self
                .source_line_indent_prefix(indent_offset)
                .starts_with(body_indent)
        {
            return;
        }
        if self.current().kind != TokenKind::Outdent && self.current().kind != TokenKind::Eof {
            // The scanner owns the active layout stack and decides whether
            // this position closes a nested indented expression.
            self.observe_outdented();
        }
    }

    fn template_body_ended(&self, closing: TokenKind) -> bool {
        self.current().kind == closing || self.current().kind == TokenKind::Eof
    }

    fn outdent_precedes_template_member(&mut self, body_indent: &str) -> bool {
        let mut offset = 1;
        while matches!(
            self.cursor.lookahead(offset).kind,
            TokenKind::Outdent | TokenKind::Newline | TokenKind::Newlines
        ) {
            offset += 1;
        }
        let (kind, start) = {
            let next = self.cursor.lookahead(offset);
            (next.kind, next.span.start())
        };
        kind != TokenKind::Eof && self.source_line_indent_prefix(start) == body_indent
    }

    fn is_template_separator(&self, kind: TokenKind) -> bool {
        matches!(
            kind,
            TokenKind::Newline
                | TokenKind::Newlines
                | TokenKind::Punctuation(Punctuation::Semicolon)
        )
    }

    fn consume_template_separators(&mut self, closing: TokenKind) {
        while self.is_template_separator(self.current().kind) && !self.template_body_ended(closing)
        {
            self.advance();
        }
    }
}

const fn is_self_colon(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Punctuation(Punctuation::Colon)
            | TokenKind::ColonFollow
            | TokenKind::ColonOp
            | TokenKind::ColonEol
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ParseDiagnosticKind;
    use crate::compilation_unit::tests::{parser_for, token};
    use dotty_core::ast::UntypedNode;
    use dotty_core::{
        HardKeyword, NameInterner, ScannerEvent, SourceId, SourceText, TextRange, Token,
        TokenSource, TreeKind,
    };

    #[test]
    fn nested_template_bodies_report_the_limit_and_preserve_following_definitions() {
        use crate::parser::MAX_TREE_NESTING;
        for depth in [MAX_TREE_NESTING, MAX_TREE_NESTING + 2] {
            let source = format!(
                "{}{}; object N {{}}",
                "object O {".repeat(depth),
                "}".repeat(depth)
            );
            let mut tokens = Vec::new();
            for layer in 0..depth as u32 {
                let start = layer * 10;
                tokens.extend([
                    token(TokenKind::Keyword(HardKeyword::Object), start, start + 6),
                    token(TokenKind::Identifier, start + 7, start + 8),
                    token(
                        TokenKind::Punctuation(Punctuation::LeftBrace),
                        start + 9,
                        start + 10,
                    ),
                ]);
            }
            for offset in 10 * depth as u32..11 * depth as u32 {
                tokens.push(token(
                    TokenKind::Punctuation(Punctuation::RightBrace),
                    offset,
                    offset + 1,
                ));
            }
            let start = 11 * depth as u32;
            tokens.extend([
                token(
                    TokenKind::Punctuation(Punctuation::Semicolon),
                    start,
                    start + 1,
                ),
                token(
                    TokenKind::Keyword(HardKeyword::Object),
                    start + 2,
                    start + 8,
                ),
                token(TokenKind::Identifier, start + 9, start + 10),
                token(
                    TokenKind::Punctuation(Punctuation::LeftBrace),
                    start + 11,
                    start + 12,
                ),
                token(
                    TokenKind::Punctuation(Punctuation::RightBrace),
                    start + 12,
                    start + 13,
                ),
                token(TokenKind::Eof, start + 13, start + 13),
            ]);
            let mut names = NameInterner::new();
            let result = parser_for(&source, tokens, &mut names).source_compilation_unit();
            let TreeKind::PackageDef(package) = &result.ast.get(result.root).kind else {
                panic!("expected a compilation unit");
            };
            assert_eq!(package.stats.len(), 2);
            let TreeKind::PhaseSpecific(UntypedNode::ModuleDef(sibling)) =
                &result.ast.get(package.stats[1]).kind
            else {
                panic!("expected the following object");
            };
            assert_eq!(names.resolve(sibling.name.as_name().text()), "N");
            assert_eq!(
                result
                    .ast
                    .get(package.stats[1])
                    .position
                    .unwrap()
                    .span()
                    .range(),
                TextRange::new(start + 2, source.len() as u32).unwrap()
            );
            if depth <= MAX_TREE_NESTING {
                assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
            } else {
                let [diagnostic] = result.diagnostics.as_slice() else {
                    panic!(
                        "expected one nesting diagnostic, got {:?}",
                        result.diagnostics
                    );
                };
                assert_eq!(
                    diagnostic.issue(),
                    &ParseIssue::NestingLimitExceeded {
                        kind: crate::ParseKind::Expr,
                        limit: MAX_TREE_NESTING,
                    }
                );
                let rejected_start = MAX_TREE_NESTING as u32 * 10 + 9;
                assert_eq!(
                    diagnostic.span(),
                    TextRange::new(rejected_start, rejected_start + 1).unwrap()
                );
                let mut inner = package.stats[0];
                while let TreeKind::PhaseSpecific(UntypedNode::ModuleDef(module)) =
                    &result.ast.get(inner).kind
                {
                    let TreeKind::Template(template) = &result.ast.get(module.template).kind else {
                        panic!("expected a module template");
                    };
                    assert_eq!(template.body.len(), 1);
                    inner = template.body[0];
                }
                assert!(matches!(
                    result.ast.get(inner).kind,
                    TreeKind::PhaseSpecific(UntypedNode::Error(dotty_core::ast::ErrorNode {
                        kind: dotty_core::ast::ErrorNodeKind::MissingExpression
                    }))
                ));
            }
        }
    }

    #[test]
    fn a_nested_same_name_end_marker_keeps_following_members_in_the_outer_template() {
        let source = "object O:\n  object O:\n    val x = 1\n  end O\n  object S {}\nend O";
        let t = |kind, spelling, occurrence| source_token(source, kind, spelling, occurrence);
        let inner_start = source.find("  object").unwrap() as u32 + 2;
        let val_start = source.find("val").unwrap() as u32;
        let inner_end = source.find("end O").unwrap() as u32;
        let outer_end = source.rfind("end O").unwrap() as u32;
        let tokens = vec![
            t(TokenKind::Keyword(HardKeyword::Object), "object", 0),
            t(TokenKind::Identifier, "O", 0),
            t(TokenKind::ColonEol, ":", 0),
            token(TokenKind::Indent, inner_start, inner_start),
            t(TokenKind::Keyword(HardKeyword::Object), "object", 1),
            t(TokenKind::Identifier, "O", 1),
            t(TokenKind::ColonEol, ":", 1),
            token(TokenKind::Indent, val_start, val_start),
            t(TokenKind::Keyword(HardKeyword::Val), "val", 0),
            t(TokenKind::Identifier, "x", 0),
            t(TokenKind::Operator, "=", 0),
            t(TokenKind::IntegerLiteral, "1", 0),
            token(TokenKind::Outdent, inner_end, inner_end),
            t(TokenKind::EndMarker, "end", 0),
            t(TokenKind::Identifier, "O", 2),
            t(TokenKind::Newline, "\n", 3),
            t(TokenKind::Keyword(HardKeyword::Object), "object", 2),
            t(TokenKind::Identifier, "S", 0),
            t(TokenKind::Punctuation(Punctuation::LeftBrace), "{", 0),
            t(TokenKind::Punctuation(Punctuation::RightBrace), "}", 0),
            token(TokenKind::Outdent, outer_end, outer_end),
            t(TokenKind::EndMarker, "end", 1),
            t(TokenKind::Identifier, "O", 3),
            token(TokenKind::Eof, source.len() as u32, source.len() as u32),
        ];
        let mut names = NameInterner::new();
        let result = parser_for(source, tokens, &mut names).source_compilation_unit();
        assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
        let TreeKind::PackageDef(package) = &result.ast.get(result.root).kind else {
            panic!("expected the source root");
        };
        assert_eq!(package.stats.len(), 1);
        let TreeKind::PhaseSpecific(UntypedNode::ModuleDef(outer)) =
            &result.ast.get(package.stats[0]).kind
        else {
            panic!("expected the outer object");
        };
        let TreeKind::Template(template) = &result.ast.get(outer.template).kind else {
            panic!("expected the outer template");
        };
        assert_eq!(template.body.len(), 2);
        assert_eq!(
            result
                .ast
                .get(template.body[0])
                .position
                .unwrap()
                .span()
                .range(),
            TextRange::new(inner_start, inner_end + 5).unwrap()
        );
        let TreeKind::PhaseSpecific(UntypedNode::ModuleDef(sibling)) =
            &result.ast.get(template.body[1]).kind
        else {
            panic!("expected the following member object");
        };
        assert_eq!(names.resolve(sibling.name.as_name().text()), "S");
        assert_eq!(
            result
                .ast
                .get(package.stats[0])
                .position
                .unwrap()
                .span()
                .range(),
            TextRange::new(0, source.len() as u32).unwrap()
        );
    }

    struct YieldTemplateTokenSource {
        tokens: Vec<Token>,
        index: usize,
        tuple_line_outdents: usize,
        yield_body_outdent: bool,
    }

    impl TokenSource for YieldTemplateTokenSource {
        fn current(&self) -> &Token {
            &self.tokens[self.index.min(self.tokens.len() - 1)]
        }

        fn position(&self) -> usize {
            self.index
        }

        fn advance(&mut self) {
            self.index = (self.index + 1).min(self.tokens.len() - 1);
        }

        fn lookahead(&mut self, offset: usize) -> &Token {
            &self.tokens[(self.index + offset).min(self.tokens.len() - 1)]
        }

        fn observe(&mut self, event: ScannerEvent) {
            match event {
                ScannerEvent::Indented | ScannerEvent::IndentedFrom { .. }
                    if self.current().kind != TokenKind::Indent
                        && self.lookahead(1).kind != TokenKind::Indent =>
                {
                    let offset = self.current().span.end();
                    self.tokens.insert(
                        self.index + 1,
                        Token::new(TokenKind::Indent, TextRange::new(offset, offset).unwrap()),
                    );
                }
                ScannerEvent::Outdented | ScannerEvent::OutdentedRegion { .. }
                    if self.current().kind == TokenKind::Newline =>
                {
                    // The first feedback closes the indented method RHS; the
                    // second closes its enclosing anonymous template. The
                    // outer yield block is at the same indentation as the
                    // tuple and must remain open for that final expression.
                    if self.tuple_line_outdents < 2 {
                        let offset = self.current().span.start();
                        self.tokens.insert(
                            self.index,
                            Token::new(TokenKind::Outdent, TextRange::new(offset, offset).unwrap()),
                        );
                        self.tuple_line_outdents += 1;
                    }
                }
                ScannerEvent::Outdented | ScannerEvent::OutdentedRegion { .. }
                    if self.current().kind == TokenKind::Punctuation(Punctuation::RightBrace)
                        && !self.yield_body_outdent =>
                {
                    let offset = self.current().span.start();
                    self.tokens.insert(
                        self.index,
                        Token::new(TokenKind::Outdent, TextRange::new(offset, offset).unwrap()),
                    );
                    self.yield_body_outdent = true;
                }
                _ => {}
            }
        }
    }

    fn source_token(
        source: &str,
        kind: TokenKind,
        text: &str,
        occurrence: usize,
    ) -> dotty_core::Token {
        let (start, value) = source
            .match_indices(text)
            .nth(occurrence)
            .expect("test token text exists in source");
        token(kind, start as u32, (start + value.len()) as u32)
    }

    fn nested_match_template_tokens(
        source: &str,
        ending: Vec<dotty_core::Token>,
    ) -> Vec<dotty_core::Token> {
        let mut tokens = vec![
            source_token(
                source,
                TokenKind::Punctuation(Punctuation::LeftBrace),
                "{",
                0,
            ),
            source_token(source, TokenKind::Keyword(HardKeyword::Def), "def", 0),
            source_token(source, TokenKind::Identifier, "f", 0),
            source_token(source, TokenKind::Operator, "=", 0),
            source_token(source, TokenKind::Identifier, "value", 0),
            source_token(source, TokenKind::Keyword(HardKeyword::Match), "match", 0),
            source_token(source, TokenKind::Newline, "\n", 0),
            token(TokenKind::Indent, 0, 0),
            source_token(source, TokenKind::Keyword(HardKeyword::Case), "case", 0),
            source_token(source, TokenKind::Identifier, "A", 0),
            source_token(source, TokenKind::Operator, "=>", 0),
            source_token(source, TokenKind::Identifier, "result", 0),
            token(TokenKind::Outdent, 0, 0),
        ];
        tokens.extend(ending);
        tokens.push(source_token(
            source,
            TokenKind::Punctuation(Punctuation::RightBrace),
            "}",
            0,
        ));
        tokens.push(token(
            TokenKind::Eof,
            source.len() as u32,
            source.len() as u32,
        ));
        tokens
    }

    fn yield_template_tokens(source: &str) -> Vec<Token> {
        let source_token = |kind, text: &str, occurrence| {
            let (start, found) = source
                .match_indices(text)
                .nth(occurrence)
                .expect("test token text exists in source");
            token(kind, start as u32, (start + found.len()) as u32)
        };
        let mut tokens = vec![
            source_token(TokenKind::Punctuation(Punctuation::LeftBrace), "{", 0),
            source_token(TokenKind::Keyword(HardKeyword::For), "for", 0),
            source_token(TokenKind::Identifier, "x", 0),
            source_token(TokenKind::Operator, "<-", 0),
            source_token(TokenKind::Identifier, "values", 0),
            source_token(TokenKind::Keyword(HardKeyword::Yield), "yield", 0),
            source_token(TokenKind::Keyword(HardKeyword::Val), "val", 0),
            source_token(TokenKind::Identifier, "cleanup", 0),
            source_token(TokenKind::Operator, "=", 0),
            source_token(TokenKind::Keyword(HardKeyword::New), "new", 0),
            source_token(TokenKind::Identifier, "C", 0),
            source_token(TokenKind::ColonEol, ":", 0),
            source_token(TokenKind::Keyword(HardKeyword::Def), "def", 0),
            source_token(TokenKind::Identifier, "transform", 0),
            source_token(TokenKind::Operator, "=", 1),
            source_token(TokenKind::Identifier, "item", 0),
            token(TokenKind::Newline, 0, 0),
            source_token(TokenKind::Punctuation(Punctuation::LeftParen), "(", 0),
            source_token(TokenKind::Identifier, "x", 1),
            source_token(TokenKind::Punctuation(Punctuation::Comma), ",", 0),
            source_token(TokenKind::Identifier, "y", 0),
            source_token(TokenKind::Punctuation(Punctuation::RightParen), ")", 0),
            source_token(TokenKind::Punctuation(Punctuation::RightBrace), "}", 0),
        ];
        let tuple_start = source.find("(x, y)").unwrap() as u32;
        let newline_index = 16;
        tokens[newline_index] = token(
            TokenKind::Newline,
            source.find("item").unwrap() as u32 + 4,
            tuple_start,
        );
        tokens.push(token(
            TokenKind::Eof,
            source.len() as u32,
            source.len() as u32,
        ));
        tokens
    }

    #[test]
    fn braced_template_body_preserves_definitions_and_expressions() {
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            "{ val x = 1\nfoo }",
            vec![
                token(TokenKind::Punctuation(Punctuation::LeftBrace), 0, 1),
                token(TokenKind::Keyword(HardKeyword::Val), 2, 5),
                token(TokenKind::Identifier, 6, 7),
                token(TokenKind::Operator, 8, 9),
                token(TokenKind::IntegerLiteral, 10, 11),
                token(TokenKind::Newline, 11, 12),
                token(TokenKind::Identifier, 12, 15),
                token(TokenKind::Punctuation(Punctuation::RightBrace), 16, 17),
                token(TokenKind::Eof, 17, 17),
            ],
            &mut names,
        );

        let members = parser.parse_template_body(TemplateBody::Braced).members;

        assert_eq!(members.len(), 2);
        assert!(matches!(
            parser.ast().get(members[0]).kind,
            TreeKind::ValDef(_)
        ));
        assert!(matches!(
            parser.ast().get(members[1]).kind,
            TreeKind::Ident(_)
        ));
        assert_eq!(parser.current().kind, TokenKind::Eof);
        assert!(parser.diagnostics().is_empty());
    }

    #[test]
    fn template_self_type_allows_a_line_break_after_an_infix_type_operator() {
        let source = "{ this: A & B &\n    hearth.MacroCommons => def member = 1 }";
        let tokens = vec![
            source_token(
                source,
                TokenKind::Punctuation(Punctuation::LeftBrace),
                "{",
                0,
            ),
            source_token(source, TokenKind::Keyword(HardKeyword::This), "this", 0),
            source_token(source, TokenKind::ColonFollow, ":", 0),
            source_token(source, TokenKind::Identifier, "A", 0),
            source_token(source, TokenKind::Operator, "&", 0),
            source_token(source, TokenKind::Identifier, "B", 0),
            source_token(source, TokenKind::Operator, "&", 1),
            source_token(source, TokenKind::Newline, "\n    ", 0),
            source_token(source, TokenKind::Identifier, "hearth", 0),
            source_token(source, TokenKind::Punctuation(Punctuation::Dot), ".", 0),
            source_token(source, TokenKind::Identifier, "MacroCommons", 0),
            source_token(source, TokenKind::Operator, "=>", 0),
            source_token(source, TokenKind::Keyword(HardKeyword::Def), "def", 0),
            source_token(source, TokenKind::Identifier, "member", 0),
            source_token(source, TokenKind::Operator, "=", 0),
            source_token(source, TokenKind::IntegerLiteral, "1", 0),
            source_token(
                source,
                TokenKind::Punctuation(Punctuation::RightBrace),
                "}",
                0,
            ),
            token(TokenKind::Eof, source.len() as u32, source.len() as u32),
        ];
        let mut names = NameInterner::new();
        let mut parser = parser_for(source, tokens, &mut names);

        let body = parser.parse_template_body(TemplateBody::Braced);

        assert!(body.self_val.is_some());
        assert_eq!(body.members.len(), 1);
        assert!(matches!(
            parser.ast().get(body.members[0]).kind,
            TreeKind::DefDef(_)
        ));
        assert_eq!(parser.current().kind, TokenKind::Eof);
        assert!(
            parser.diagnostics().is_empty(),
            "{:?}",
            parser.diagnostics()
        );
    }

    #[test]
    fn missing_value_equals_reports_the_literal_and_recovers_the_next_member() {
        let source = "{ val hidden: Int 1; val next = 2 }";
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            source,
            vec![
                token(TokenKind::Punctuation(Punctuation::LeftBrace), 0, 1),
                token(TokenKind::Keyword(HardKeyword::Val), 2, 5),
                token(TokenKind::Identifier, 6, 12),
                token(TokenKind::ColonFollow, 12, 13),
                token(TokenKind::Identifier, 14, 17),
                token(TokenKind::IntegerLiteral, 18, 19),
                token(TokenKind::Punctuation(Punctuation::Semicolon), 19, 20),
                token(TokenKind::Keyword(HardKeyword::Val), 21, 24),
                token(TokenKind::Identifier, 25, 29),
                token(TokenKind::Operator, 30, 31),
                token(TokenKind::IntegerLiteral, 32, 33),
                token(TokenKind::Punctuation(Punctuation::RightBrace), 34, 35),
                token(TokenKind::Eof, 35, 35),
            ],
            &mut names,
        );
        let body = parser.parse_template_body(TemplateBody::Braced);
        let [diagnostic] = parser.diagnostics() else {
            panic!(
                "expected only the missing equals diagnostic: {:?}",
                parser.diagnostics()
            );
        };
        assert_eq!(
            diagnostic.issue(),
            &ParseIssue::Declaration(crate::DeclarationIssue::ExpectedValueEquals {
                found: TokenKind::IntegerLiteral
            })
        );
        assert_eq!(diagnostic.span(), TextRange::new(18, 19).unwrap());
        let [hidden, next] = body.members[..] else {
            panic!("expected two fields")
        };
        let TreeKind::ValDef(hidden) = &parser.ast().get(hidden).kind else {
            panic!("expected hidden")
        };
        assert_eq!(parser.names.resolve(hidden.name.as_name().text()), "hidden");
        assert!(hidden.rhs.is_none());
        let TreeKind::ValDef(next) = &parser.ast().get(next).kind else {
            panic!("expected next")
        };
        assert_eq!(parser.names.resolve(next.name.as_name().text()), "next");
        assert!(next.rhs.is_some());
        assert_eq!(parser.current().kind, TokenKind::Eof);
    }

    #[test]
    fn same_line_template_members_still_require_a_separator() {
        let source = "{ def first = 1 private def second = 2 }";
        let tokens = vec![
            source_token(
                source,
                TokenKind::Punctuation(Punctuation::LeftBrace),
                "{",
                0,
            ),
            source_token(source, TokenKind::Keyword(HardKeyword::Def), "def", 0),
            source_token(source, TokenKind::Identifier, "first", 0),
            source_token(source, TokenKind::Operator, "=", 0),
            source_token(source, TokenKind::IntegerLiteral, "1", 0),
            source_token(
                source,
                TokenKind::Keyword(HardKeyword::Private),
                "private",
                0,
            ),
            source_token(source, TokenKind::Keyword(HardKeyword::Def), "def", 1),
            source_token(source, TokenKind::Identifier, "second", 0),
            source_token(source, TokenKind::Operator, "=", 1),
            source_token(source, TokenKind::IntegerLiteral, "2", 0),
            source_token(
                source,
                TokenKind::Punctuation(Punctuation::RightBrace),
                "}",
                0,
            ),
            token(TokenKind::Eof, source.len() as u32, source.len() as u32),
        ];
        let mut names = NameInterner::new();
        let mut parser = parser_for(source, tokens, &mut names);

        parser.parse_template_body(TemplateBody::Braced);

        let diagnostic = parser
            .diagnostics()
            .last()
            .expect("template separator diagnostic");
        assert_eq!(
            diagnostic.issue(),
            &ParseIssue::Template(TemplateIssue::ExpectedMemberSeparator {
                found: TokenKind::Keyword(HardKeyword::Private),
            })
        );
        assert_eq!(
            diagnostic.issue().code(),
            "parser.template.expected_member_separator"
        );
        assert_eq!(
            diagnostic.kind(),
            crate::ParseDiagnosticKind::UnexpectedToken
        );
        assert_eq!(diagnostic.span(), TextRange::new(16, 23).unwrap());
    }

    #[test]
    fn indented_template_body_consumes_layout_delimiters() {
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            "  first\n  second",
            vec![
                token(TokenKind::Indent, 0, 0),
                token(TokenKind::Identifier, 2, 7),
                token(TokenKind::Newline, 7, 8),
                token(TokenKind::Identifier, 10, 16),
                token(TokenKind::Outdent, 16, 16),
                token(TokenKind::Eof, 16, 16),
            ],
            &mut names,
        );

        let members = parser.parse_template_body(TemplateBody::Indented).members;

        assert_eq!(members.len(), 2);
        assert!(
            members
                .iter()
                .all(|member| matches!(parser.ast().get(*member).kind, TreeKind::Ident(_)))
        );
        assert_eq!(parser.current().kind, TokenKind::Eof);
        assert!(parser.diagnostics().is_empty());
    }

    #[test]
    fn nested_method_outdent_closes_new_template_before_yield_tuple() {
        let source = "{\n  for x <- values yield\n    val cleanup = new C:\n      def transform =\n        item\n    (x, y)\n}";
        let tokens = YieldTemplateTokenSource {
            tokens: yield_template_tokens(source),
            index: 0,
            tuple_line_outdents: 0,
            yield_body_outdent: false,
        };
        let mut names = NameInterner::new();
        let parser = Parser::new(
            SourceText::new(source).unwrap(),
            SourceId::from_index(1),
            tokens,
            &mut names,
        );

        let result = parser.parse_expression_fragment();

        assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
        let TreeKind::Block(outer) = &result.ast.get(result.root).kind else {
            panic!("expected outer block");
        };
        let TreeKind::PhaseSpecific(UntypedNode::ForYield(for_yield)) =
            &result.ast.get(outer.expr).kind
        else {
            panic!("expected a for/yield expression");
        };
        let TreeKind::Block(body) = &result.ast.get(for_yield.body).kind else {
            panic!("expected a multi-statement yield body");
        };
        assert_eq!(body.stats.len(), 1);
        assert!(matches!(
            result.ast.get(body.expr).kind,
            TreeKind::PhaseSpecific(UntypedNode::Tuple(_))
        ));
    }

    #[test]
    fn nested_match_outdent_separates_the_following_template_method() {
        let source = "{ def f = value match\n  case A => result\n  def g = next }";
        let mut names = NameInterner::new();
        let next_method = vec![
            source_token(source, TokenKind::Keyword(HardKeyword::Def), "def", 1),
            source_token(source, TokenKind::Identifier, "g", 0),
            source_token(source, TokenKind::Operator, "=", 1),
            source_token(source, TokenKind::Identifier, "next", 0),
        ];
        let mut parser = parser_for(
            source,
            nested_match_template_tokens(source, next_method),
            &mut names,
        );

        let members = parser.parse_template_body(TemplateBody::Braced).members;

        assert_eq!(members.len(), 2);
        assert!(matches!(
            parser.ast().get(members[0]).kind,
            TreeKind::DefDef(_)
        ));
        assert!(matches!(
            parser.ast().get(members[1]).kind,
            TreeKind::DefDef(_)
        ));
        assert_eq!(parser.current().kind, TokenKind::Eof);
        assert!(
            parser.diagnostics().is_empty(),
            "unexpected diagnostics: {:?}",
            parser.diagnostics()
        );
    }

    #[test]
    fn nested_match_outdent_preserves_the_following_end_marker() {
        let source = "{ def f = value match\n  case A => result\n  end f }";
        let mut names = NameInterner::new();
        let end_marker = vec![
            source_token(source, TokenKind::EndMarker, "end", 0),
            source_token(source, TokenKind::Identifier, "f", 2),
        ];
        let mut parser = parser_for(
            source,
            nested_match_template_tokens(source, end_marker),
            &mut names,
        );

        let members = parser.parse_template_body(TemplateBody::Braced).members;

        assert_eq!(members.len(), 1);
        assert!(matches!(
            parser.ast().get(members[0]).kind,
            TreeKind::DefDef(_)
        ));
        assert_eq!(parser.current().kind, TokenKind::Eof);
        let method_span = parser
            .ast()
            .get(members[0])
            .position
            .unwrap()
            .span()
            .range();
        assert_eq!(method_span.end(), source.find("end f").unwrap() as u32 + 5);
        assert!(
            parser.diagnostics().is_empty(),
            "unexpected diagnostics: {:?}",
            parser.diagnostics()
        );
    }

    #[test]
    fn indented_template_hands_an_enclosing_end_marker_to_its_caller() {
        let source = "  member\nend Outer";
        let marker = source.find("end").unwrap() as u32;
        let mut names = NameInterner::new();
        let inner = names.intern("Inner");
        let outer = names.intern("Outer");
        let mut parser = parser_for(
            source,
            vec![
                token(TokenKind::Indent, 0, 0),
                token(TokenKind::Identifier, 2, 8),
                token(TokenKind::Newline, 8, 9),
                token(TokenKind::EndMarker, marker, marker + 3),
                token(TokenKind::Identifier, marker + 4, marker + 9),
                token(TokenKind::Eof, source.len() as u32, source.len() as u32),
            ],
            &mut names,
        );
        parser
            .end_marker_owners
            .push(Some(Name::new(outer, dotty_core::Namespace::Term)));

        let result = parser.parse_template_body_with_feedback_and_owner(
            TemplateBody::Indented,
            None,
            Some(Name::new(inner, dotty_core::Namespace::Term)),
            false,
        );

        assert_eq!(result.members.len(), 1);
        assert_eq!(parser.current().kind, TokenKind::EndMarker);
        assert!(
            parser.diagnostics().is_empty(),
            "the outer marker must not be diagnosed by the nested template: {:?}",
            parser.diagnostics()
        );
    }

    #[test]
    fn nested_indented_blocks_recognize_an_active_template_end_marker() {
        let source = "end Outer";
        let mut names = NameInterner::new();
        let outer = names.intern("Outer");
        let mut parser = parser_for(
            source,
            vec![
                token(TokenKind::EndMarker, 0, 3),
                token(TokenKind::Identifier, 4, 9),
                token(TokenKind::Eof, 9, 9),
            ],
            &mut names,
        );
        parser
            .end_marker_owners
            .push(Some(Name::new(outer, dotty_core::Namespace::Term)));

        assert!(parser.current_end_marker_matches_active_template());
        assert!(parser.diagnostics().is_empty());
    }

    #[test]
    fn compares_indentation_prefixes_instead_of_their_widths() {
        let mut names = NameInterner::new();
        let parser = parser_for(
            "\tinner\n value",
            vec![token(TokenKind::Identifier, 1, 6)],
            &mut names,
        );

        assert_eq!(parser.source_line_indent_prefix(1), "\t");
        assert_eq!(parser.source_line_indent_prefix(8), " ");
        assert!(
            !parser
                .source_line_indent_prefix(8)
                .starts_with(parser.source_line_indent_prefix(1))
        );
    }

    #[test]
    fn empty_template_body_has_no_synthetic_expression_member() {
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            "{}",
            vec![
                token(TokenKind::Punctuation(Punctuation::LeftBrace), 0, 1),
                token(TokenKind::Punctuation(Punctuation::RightBrace), 1, 2),
                token(TokenKind::Eof, 2, 2),
            ],
            &mut names,
        );

        let members = parser.parse_template_body(TemplateBody::Braced).members;

        assert!(members.is_empty());
        assert_eq!(parser.current().kind, TokenKind::Eof);
        assert!(parser.diagnostics().is_empty());
    }

    #[test]
    fn parses_a_template_self_arrow_without_creating_a_nested_layout_region() {
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            "{ self => value }",
            vec![
                token(TokenKind::Punctuation(Punctuation::LeftBrace), 0, 1),
                token(TokenKind::Identifier, 2, 6),
                token(TokenKind::Operator, 7, 9),
                token(TokenKind::Identifier, 10, 15),
                token(TokenKind::Punctuation(Punctuation::RightBrace), 16, 17),
                token(TokenKind::Eof, 17, 17),
            ],
            &mut names,
        );

        let result = parser.parse_template_body(TemplateBody::Braced);

        assert!(matches!(
            parser.ast().get(result.self_val.expect("self value")).kind,
            TreeKind::ValDef(_)
        ));
        assert_eq!(result.members.len(), 1);
        assert!(matches!(
            parser.ast().get(result.members[0]).kind,
            TreeKind::Ident(_)
        ));
        assert_eq!(parser.current().kind, TokenKind::Eof);
        assert!(parser.diagnostics().is_empty());
    }

    #[test]
    fn parses_a_template_self_type_with_a_unicode_arrow() {
        let source = "{ self: T ⇒ value }";
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            source,
            vec![
                token(TokenKind::Punctuation(Punctuation::LeftBrace), 0, 1),
                token(TokenKind::Identifier, 2, 6),
                token(TokenKind::Punctuation(Punctuation::Colon), 6, 7),
                token(TokenKind::Identifier, 8, 9),
                token(TokenKind::Operator, 10, 13),
                token(TokenKind::Identifier, 14, 19),
                token(TokenKind::Punctuation(Punctuation::RightBrace), 20, 21),
                token(TokenKind::Eof, 21, 21),
            ],
            &mut names,
        );

        let result = parser.parse_template_body(TemplateBody::Braced);

        assert!(result.self_val.is_some());
        assert_eq!(result.members.len(), 1);
        assert_eq!(parser.current().kind, TokenKind::Eof);
        assert!(
            parser.diagnostics().is_empty(),
            "{:?}",
            parser.diagnostics()
        );
    }

    #[test]
    fn parses_compound_self_types_without_losing_the_body_boundary() {
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            "{ self: A & B => value }",
            vec![
                token(TokenKind::Punctuation(Punctuation::LeftBrace), 0, 1),
                token(TokenKind::Identifier, 2, 6),
                token(TokenKind::Punctuation(Punctuation::Colon), 6, 7),
                token(TokenKind::Identifier, 8, 9),
                token(TokenKind::Operator, 10, 11),
                token(TokenKind::Identifier, 12, 13),
                token(TokenKind::Operator, 14, 16),
                token(TokenKind::Identifier, 17, 22),
                token(TokenKind::Punctuation(Punctuation::RightBrace), 23, 24),
                token(TokenKind::Eof, 24, 24),
            ],
            &mut names,
        );

        let result = parser.parse_template_body(TemplateBody::Braced);

        assert!(result.self_val.is_some());
        assert_eq!(result.members.len(), 1);
        assert_eq!(parser.current().kind, TokenKind::Eof);
        assert!(parser.diagnostics().is_empty());
    }

    #[test]
    fn parses_a_self_type_application_at_the_arrow() {
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            "{ self: Parent[T] => value }",
            vec![
                token(TokenKind::Punctuation(Punctuation::LeftBrace), 0, 1),
                token(TokenKind::Identifier, 2, 6),
                token(TokenKind::Punctuation(Punctuation::Colon), 6, 7),
                token(TokenKind::Identifier, 8, 14),
                token(TokenKind::Punctuation(Punctuation::LeftBracket), 14, 15),
                token(TokenKind::Identifier, 15, 16),
                token(TokenKind::Punctuation(Punctuation::RightBracket), 16, 17),
                token(TokenKind::Operator, 18, 20),
                token(TokenKind::Identifier, 21, 26),
                token(TokenKind::Punctuation(Punctuation::RightBrace), 27, 28),
                token(TokenKind::Eof, 28, 28),
            ],
            &mut names,
        );

        let result = parser.parse_template_body(TemplateBody::Braced);

        assert!(result.self_val.is_some());
        assert_eq!(result.members.len(), 1);
        assert_eq!(parser.current().kind, TokenKind::Eof);
        assert!(parser.diagnostics().is_empty());
    }

    #[test]
    fn parses_an_empty_capture_set_in_a_template_self_type() {
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            "{ this: ofBoolean^{} => value }",
            vec![
                token(TokenKind::Punctuation(Punctuation::LeftBrace), 0, 1),
                token(TokenKind::Keyword(HardKeyword::This), 2, 6),
                token(TokenKind::Punctuation(Punctuation::Colon), 6, 7),
                token(TokenKind::Identifier, 8, 17),
                token(TokenKind::Operator, 17, 18),
                token(TokenKind::Punctuation(Punctuation::LeftBrace), 18, 19),
                token(TokenKind::Punctuation(Punctuation::RightBrace), 19, 20),
                token(TokenKind::Operator, 21, 23),
                token(TokenKind::Identifier, 24, 29),
                token(TokenKind::Punctuation(Punctuation::RightBrace), 30, 31),
                token(TokenKind::Eof, 31, 31),
            ],
            &mut names,
        )
        .with_features(crate::ParserFeatures {
            capture_checking: true,
            ..crate::ParserFeatures::default()
        });

        let result = parser.parse_template_body(TemplateBody::Braced);

        assert!(
            result.self_val.is_some(),
            "current={:?}, diagnostics={:?}",
            parser.current().kind,
            parser.diagnostics()
        );
        assert_eq!(result.members.len(), 1);
        assert_eq!(parser.current().kind, TokenKind::Eof);
        let self_value = result.self_val.expect("self type should be retained");
        let TreeKind::ValDef(self_value) = &parser.ast().get(self_value).kind else {
            panic!("expected the template self value");
        };
        assert!(matches!(
            parser.ast().get(self_value.tpt).kind,
            TreeKind::Annotated(_)
        ));
        assert!(parser.diagnostics().is_empty());
    }

    #[test]
    fn parses_a_typed_this_self_arrow() {
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            "{ this: Parent => value }",
            vec![
                token(TokenKind::Punctuation(Punctuation::LeftBrace), 0, 1),
                token(TokenKind::Keyword(HardKeyword::This), 2, 6),
                token(TokenKind::Punctuation(Punctuation::Colon), 6, 7),
                token(TokenKind::Identifier, 8, 14),
                token(TokenKind::Operator, 15, 17),
                token(TokenKind::Identifier, 18, 23),
                token(TokenKind::Punctuation(Punctuation::RightBrace), 24, 25),
                token(TokenKind::Eof, 25, 25),
            ],
            &mut names,
        );

        let result = parser.parse_template_body(TemplateBody::Braced);

        let self_val = result.self_val.expect("self value");
        let TreeKind::ValDef(self_def) = &parser.ast().get(self_val).kind else {
            panic!("expected self ValDef");
        };
        assert!(matches!(
            parser.ast().get(self_def.tpt).kind,
            TreeKind::Ident(ident) if ident.name.is_type()
        ));
        assert_eq!(result.members.len(), 1);
        assert!(parser.diagnostics().is_empty());
    }

    #[test]
    fn rejects_an_untyped_this_self_arrow() {
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            "{ this => value }",
            vec![
                token(TokenKind::Punctuation(Punctuation::LeftBrace), 0, 1),
                token(TokenKind::Keyword(HardKeyword::This), 2, 6),
                token(TokenKind::Operator, 7, 9),
                token(TokenKind::Identifier, 10, 15),
                token(TokenKind::Punctuation(Punctuation::RightBrace), 16, 17),
                token(TokenKind::Eof, 17, 17),
            ],
            &mut names,
        );

        let result = parser.parse_template_body(TemplateBody::Braced);

        assert!(result.self_val.is_some());
        assert_eq!(result.members.len(), 1);
        assert_eq!(parser.current().kind, TokenKind::Eof);
        assert_eq!(parser.diagnostics().len(), 1);
        assert_eq!(
            parser.diagnostics()[0].kind(),
            ParseDiagnosticKind::ExpectedToken
        );
    }
}
