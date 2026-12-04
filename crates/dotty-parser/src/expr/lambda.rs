use dotty_core::ast::{Block, Function, Literal, Modifiers, UntypedNode, ValDef};
use dotty_core::{
    Constant, Punctuation, SourceSpan, Span, TermName, TextRange, TokenKind, TreeId, TreeKind,
    Untyped,
};

use super::can_start_expr;
use crate::{ExpressionIssue, Location, ParseIssue, ParseKind, Parser};

impl<'src, 'names, S> Parser<'src, 'names, S>
where
    S: dotty_core::TokenSource,
{
    pub(crate) fn starts_legacy_implicit_block_lambda(&mut self) -> bool {
        if self.current().kind != TokenKind::Keyword(dotty_core::HardKeyword::Implicit)
            || self.implicit_prefix_starts_definition()
        {
            return false;
        }

        match self.cursor.lookahead(1).kind {
            TokenKind::Identifier | TokenKind::BackquotedIdentifier => true,
            TokenKind::Punctuation(Punctuation::LeftParen) => {
                self.lambda_arrow_after_parenthesized_params_at(1)
            }
            _ => false,
        }
    }

    pub(super) fn starts_legacy_implicit_expression_lambda(&mut self) -> bool {
        if self.current().kind != TokenKind::Keyword(dotty_core::HardKeyword::Implicit)
            || self.implicit_prefix_starts_definition()
        {
            return false;
        }

        match self.cursor.lookahead(1).kind {
            TokenKind::Identifier | TokenKind::BackquotedIdentifier => self.lookahead_is_arrow(2),
            TokenKind::Punctuation(Punctuation::LeftParen) => {
                self.lambda_arrow_after_parenthesized_params_at(1)
            }
            _ => false,
        }
    }

    /// `implicit` starts a legacy block lambda only if it is not followed by
    /// additional definition modifiers and a local definition keyword. Soft
    /// modifiers such as `inline` are lexed as identifiers, so the statement
    /// parser must account for them before claiming the construct as a lambda.
    fn implicit_prefix_starts_definition(&mut self) -> bool {
        let mut offset = 1;
        while offset <= 8 {
            let kind = self.cursor.lookahead(offset).kind;
            if matches!(kind, TokenKind::Newline | TokenKind::Newlines) {
                offset += 1;
                continue;
            }
            if matches!(
                kind,
                TokenKind::Keyword(
                    dotty_core::HardKeyword::Val
                        | dotty_core::HardKeyword::Var
                        | dotty_core::HardKeyword::Def
                        | dotty_core::HardKeyword::Type
                        | dotty_core::HardKeyword::Class
                        | dotty_core::HardKeyword::Trait
                        | dotty_core::HardKeyword::Object
                        | dotty_core::HardKeyword::Enum
                        | dotty_core::HardKeyword::Given
                ) | TokenKind::CaseClass
                    | TokenKind::CaseObject
            ) {
                return true;
            }

            let is_soft_modifier = kind == TokenKind::Identifier
                && ["inline", "transparent", "open", "infix", "opaque", "erased"]
                    .iter()
                    .any(|modifier| self.lookahead_text_is(offset, modifier));
            if crate::modifiers::is_hard_modifier(kind) || is_soft_modifier {
                offset += 1;
            } else {
                return false;
            }
        }
        false
    }

    pub(crate) fn parse_legacy_implicit_block_lambda(
        &mut self,
        mark: crate::Mark,
    ) -> TreeId<Untyped> {
        self.advance(); // `implicit`
        let params = if self.current().kind == TokenKind::Punctuation(Punctuation::LeftParen) {
            self.parse_parenthesized_fun_params()
        } else {
            vec![self.parse_binding_with_infix_type()]
        };
        for parameter in &params {
            if let TreeKind::ValDef(definition) = &mut self.ast.get_mut(*parameter).kind {
                definition
                    .metadata
                    .modifiers
                    .push(dotty_core::ast::Modifier::Implicit);
            }
        }

        let body = if self.current_is_arrow() {
            if self.arrow_starts_indented_body() {
                self.observe_arrow_indented();
            }
            self.advance();
            self.parse_lambda_body()
        } else {
            self.report_issue(ParseIssue::Expression(
                ExpressionIssue::ExpectedLegacyLambdaArrow {
                    found: self.current().kind,
                },
            ));
            let parameter_end = params
                .last()
                .and_then(|parameter| self.ast.get(*parameter).position)
                .map(|position| position.span().range().end())
                .unwrap_or_else(|| self.current().span.start());
            while !matches!(
                self.current().kind,
                TokenKind::Newline
                    | TokenKind::Newlines
                    | TokenKind::Outdent
                    | TokenKind::Punctuation(Punctuation::RightBrace | Punctuation::Semicolon)
                    | TokenKind::Eof
            ) {
                let checkpoint = self.cursor.checkpoint();
                self.advance();
                if !self.cursor.progressed_since(checkpoint) {
                    break;
                }
            }
            let span = self.zero_width_span(parameter_end);
            let unit = self.alloc(
                TreeKind::Literal(Literal {
                    value: Constant::Unit,
                }),
                Some(span),
            );
            self.alloc(
                TreeKind::Block(Block {
                    stats: Vec::new(),
                    expr: unit,
                }),
                Some(span),
            )
        };
        self.alloc_from(
            mark,
            TreeKind::PhaseSpecific(UntypedNode::Function(Function { params, body })),
        )
    }

    pub(super) fn starts_lambda(&mut self) -> bool {
        match self.current().kind {
            TokenKind::Identifier | TokenKind::BackquotedIdentifier => {
                self.lookahead_is_arrow(1) || self.lookahead_is_context_arrow(1)
            }
            TokenKind::Punctuation(Punctuation::LeftParen) => {
                // A binding starts with a name. A second opening paren starts
                // a grouped expression, which will check its own lambda head.
                self.cursor.lookahead(1).kind != TokenKind::Punctuation(Punctuation::LeftParen)
                    && self.lambda_arrow_after_parenthesized_params()
            }
            _ => false,
        }
    }

    fn lambda_arrow_after_parenthesized_params(&mut self) -> bool {
        self.lambda_arrow_after_parenthesized_params_at(0)
    }

    fn lambda_arrow_after_parenthesized_params_at(&mut self, start: usize) -> bool {
        let mut depth = 0usize;
        let mut offset = start;
        loop {
            let token = self.cursor.lookahead(offset);
            match token.kind {
                TokenKind::Punctuation(Punctuation::LeftParen) => depth += 1,
                TokenKind::Punctuation(Punctuation::RightParen) => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return self.lookahead_is_arrow(offset + 1)
                            || self.lookahead_is_context_arrow(offset + 1);
                    }
                }
                TokenKind::Eof => return false,
                _ => {}
            }
            offset = offset.saturating_add(1);
        }
    }

    fn lookahead_text_is(&mut self, offset: usize, expected: &str) -> bool {
        self.source.slice(self.cursor.lookahead(offset).span).ok() == Some(expected)
    }

    pub(super) fn parse_lambda(&mut self, mark: crate::Mark) -> TreeId<Untyped> {
        let params = self.parse_fun_params();
        let context_arrow = self.current_is_context_arrow();
        if context_arrow && params.is_empty() {
            self.report_issue(ParseIssue::Expression(
                ExpressionIssue::ContextFunctionRequiresParameter {
                    found: self.current().kind,
                },
            ));
        }
        if context_arrow {
            self.add_given_to_params(&params);
        }

        if self.current_is_arrow() || context_arrow {
            if self.arrow_starts_indented_body() {
                self.observe_arrow_indented();
            }
            self.advance();
        } else {
            self.report_issue(ParseIssue::Expression(
                ExpressionIssue::ExpectedLambdaArrow {
                    found: self.current().kind,
                },
            ));
        }

        let body = self.parse_lambda_body();
        self.alloc_from(
            mark,
            TreeKind::PhaseSpecific(UntypedNode::Function(Function { params, body })),
        )
    }

    fn parse_fun_params(&mut self) -> Vec<TreeId<Untyped>> {
        if self.current().kind == TokenKind::Punctuation(Punctuation::LeftParen) {
            self.parse_parenthesized_fun_params()
        } else {
            vec![self.parse_binding()]
        }
    }

    fn parse_parenthesized_fun_params(&mut self) -> Vec<TreeId<Untyped>> {
        self.advance();
        if self.accept(TokenKind::Punctuation(Punctuation::RightParen)) {
            return Vec::new();
        }

        let mut params = Vec::new();
        loop {
            if self.current().kind == TokenKind::Punctuation(Punctuation::Comma) {
                self.report_issue(ParseIssue::Expression(
                    ExpressionIssue::ExpectedLambdaParameter {
                        found: self.current().kind,
                    },
                ));
                self.advance();
                continue;
            }
            if self.current().kind == TokenKind::Punctuation(Punctuation::RightParen) {
                self.advance();
                break;
            }
            if self.current().kind == TokenKind::Eof
                || self.current_is_arrow()
                || self.current_is_context_arrow()
            {
                self.report_issue(ParseIssue::Expression(
                    ExpressionIssue::ExpectedLambdaParameterCloseParen {
                        found: self.current().kind,
                    },
                ));
                break;
            }

            params.push(self.parse_binding());
            if self.accept(TokenKind::Punctuation(Punctuation::Comma)) {
                continue;
            }
            if self.accept(TokenKind::Punctuation(Punctuation::RightParen)) {
                break;
            }

            self.report_issue(ParseIssue::Expression(
                ExpressionIssue::ExpectedLambdaParameterSeparator {
                    found: self.current().kind,
                },
            ));
            self.recover_lambda_params();
            if self.accept(TokenKind::Punctuation(Punctuation::Comma)) {
                continue;
            }
            if self.accept(TokenKind::Punctuation(Punctuation::RightParen))
                || self.current().kind == TokenKind::Eof
                || self.current_is_arrow()
                || self.current_is_context_arrow()
            {
                break;
            }
        }
        params
    }

    fn parse_binding(&mut self) -> TreeId<Untyped> {
        self.parse_binding_with_type(false)
    }

    fn parse_binding_with_infix_type(&mut self) -> TreeId<Untyped> {
        self.parse_binding_with_type(true)
    }

    fn parse_binding_with_type(&mut self, infix_type: bool) -> TreeId<Untyped> {
        let mark = self.mark();
        let name = if self.current().kind != TokenKind::BackquotedIdentifier
            && self.current().kind == TokenKind::Identifier
            && self.current_text_is("_")
        {
            self.advance();
            self.fresh_wildcard_param_name()
        } else if matches!(
            self.current().kind,
            TokenKind::Identifier | TokenKind::BackquotedIdentifier
        ) {
            match self.intern_current_term_name() {
                Ok(name) => {
                    self.advance();
                    name
                }
                Err(_) => self.missing_binding_name(),
            }
        } else {
            self.report_issue(ParseIssue::Expression(
                ExpressionIssue::ExpectedLambdaParameterName {
                    found: self.current().kind,
                },
            ));
            self.missing_binding_name()
        };

        let type_tree = if self.accept_lambda_colon() {
            self.with_parse_kind(ParseKind::Type, |parser| {
                if infix_type {
                    parser.parse_infix_type()
                } else {
                    parser.type_expr()
                }
            })
        } else {
            self.synthetic_type_tree_at(mark.start())
        };

        self.alloc_from(
            mark,
            TreeKind::ValDef(ValDef {
                name,
                tpt: type_tree,
                rhs: None,
                metadata: Modifiers::default(),
            }),
        )
    }

    fn missing_binding_name(&mut self) -> TermName {
        if self.current().kind != TokenKind::Eof
            && !matches!(
                self.current().kind,
                TokenKind::Punctuation(Punctuation::Comma | Punctuation::RightParen)
            )
            && !self.current_is_arrow()
            && !self.current_is_context_arrow()
        {
            self.advance();
        }
        self.fresh_wildcard_param_name()
    }

    fn accept_lambda_colon(&mut self) -> bool {
        matches!(
            self.current().kind,
            TokenKind::ColonOp | TokenKind::ColonFollow | TokenKind::ColonEol
        ) && {
            self.advance();
            true
        }
    }

    fn recover_lambda_params(&mut self) {
        while !matches!(
            self.current().kind,
            TokenKind::Punctuation(Punctuation::Comma | Punctuation::RightParen) | TokenKind::Eof
        ) && !self.current_is_arrow()
            && !self.current_is_context_arrow()
        {
            let checkpoint = self.cursor.checkpoint();
            self.advance();
            if !self.cursor.progressed_since(checkpoint) {
                break;
            }
        }
    }

    fn add_given_to_params(&mut self, params: &[TreeId<Untyped>]) {
        for parameter in params {
            if let TreeKind::ValDef(definition) = &mut self.ast.get_mut(*parameter).kind {
                definition
                    .metadata
                    .modifiers
                    .push(dotty_core::ast::Modifier::Given);
            }
        }
    }

    fn parse_lambda_body(&mut self) -> TreeId<Untyped> {
        self.consume_lambda_newlines();
        if self.context.location == Location::InBlock && self.definition_after_newlines().is_some()
        {
            let position = self.current_span();
            self.report_issue(ParseIssue::Expression(
                ExpressionIssue::ExpectedLambdaBody {
                    found: self.current().kind,
                },
            ));
            return self.error_expr(position);
        }
        if self.current().kind == TokenKind::Indent {
            if self.context.location == Location::InBlock
                && self.context.block_end == Some(TokenKind::Outdent)
            {
                return self.parse_lambda_indented_block_body();
            }
            if self.context.location == Location::InBlock {
                return self.parse_feedback_indented_block_preserving_block();
            }
            return self.parse_feedback_indented_block();
        }

        if self.context.location == Location::InBlock {
            if self.context.case_body {
                return self
                    .parse_lambda_block_body(self.context.block_end.unwrap_or(TokenKind::Eof));
            }

            if self.context.block_end == Some(TokenKind::Outdent) {
                // An inline lambda in an indented statement sequence owns
                // the rest of that sequence as its body, through (but not
                // including) the enclosing Outdent.
                if let Some(indent_offset) = self.feedback_block_indent {
                    return self.parse_lambda_feedback_block_body(indent_offset);
                }
                return self.parse_lambda_block_body(TokenKind::Outdent);
            }

            if let Some(end) = self.context.block_end {
                return self.parse_lambda_block_body(end);
            }

            let mark = self.mark();
            let expr = self.expr();
            return self.alloc_from(
                mark,
                TreeKind::Block(dotty_core::ast::Block {
                    stats: Vec::new(),
                    expr,
                }),
            );
        }

        if can_start_expr(self.current().kind) {
            self.expr()
        } else {
            let position = self.current_span();
            self.report_issue(ParseIssue::Expression(
                ExpressionIssue::ExpectedLambdaBody {
                    found: self.current().kind,
                },
            ));
            self.error_expr(position)
        }
    }

    fn parse_lambda_block_body(&mut self, end: TokenKind) -> TreeId<Untyped> {
        let mark = self.mark();
        let (stats, expr) = self.parse_expression_block_body(end);
        self.alloc_from(
            mark,
            TreeKind::Block(dotty_core::ast::Block { stats, expr }),
        )
    }

    fn parse_lambda_feedback_block_body(&mut self, indent_offset: u32) -> TreeId<Untyped> {
        let mark = self.mark();
        let (stats, expr) = self.parse_region_feedback_expression_block_body(indent_offset);
        self.alloc_from(
            mark,
            TreeKind::Block(dotty_core::ast::Block { stats, expr }),
        )
    }

    fn parse_lambda_indented_block_body(&mut self) -> TreeId<Untyped> {
        let body = self.parse_feedback_indented_block_preserving_block();
        if let Some(indent_offset) = self.feedback_block_indent {
            self.observe_outdented_region(indent_offset);
        }
        let closes_enclosing_argument = self.is_within_comma_delimited_expression()
            && matches!(
                self.current().kind,
                TokenKind::Punctuation(
                    Punctuation::Comma | Punctuation::RightParen | Punctuation::RightBrace
                )
            );
        let closes_for_enumerator =
            self.for_enumerator_rhs && self.current_starts_multiline_for_enumerator();
        if matches!(self.current().kind, TokenKind::Outdent | TokenKind::Eof)
            || closes_enclosing_argument
            || closes_for_enumerator
        {
            return body;
        }

        let (tail_stats, expr) = if let Some(indent_offset) = self.feedback_block_indent {
            self.parse_region_feedback_expression_block_body(indent_offset)
        } else {
            self.parse_expression_block_body(TokenKind::Outdent)
        };
        let mark = crate::Mark {
            start: self
                .ast
                .get(body)
                .position
                .map(|position| position.span().range().start())
                .unwrap_or_else(|| self.mark().start),
        };
        // Preserve nested statement sequences as a block so their local
        // definitions remain scoped to the lambda body. Dotty does flatten
        // the synthetic one-expression block used for an inline lambda body.
        let body_statement = match &self.ast.get(body).kind {
            TreeKind::Block(block) if block.stats.is_empty() => block.expr,
            _ => body,
        };
        let mut stats = vec![body_statement];
        stats.extend(tail_stats);
        self.alloc_from(
            mark,
            TreeKind::Block(dotty_core::ast::Block { stats, expr }),
        )
    }

    pub(super) fn consume_lambda_newlines(&mut self) {
        // A valid scanner cannot produce more newline tokens than source bytes.
        // Keep lookahead bounded even for a malformed TokenSource that repeats
        // its current token at every offset.
        let max_lookahead = self.source.as_str().len();
        let mut next_offset = 0;
        while next_offset < max_lookahead
            && matches!(
                self.cursor.lookahead(next_offset).kind,
                TokenKind::Newline | TokenKind::Newlines
            )
        {
            next_offset = next_offset.saturating_add(1);
        }

        if next_offset == 0 {
            return;
        }

        let next_kind = self.cursor.lookahead(next_offset).kind;
        if next_kind != TokenKind::Indent && !can_start_expr(next_kind) {
            return;
        }

        while matches!(
            self.current().kind,
            TokenKind::Newline | TokenKind::Newlines
        ) {
            let checkpoint = self.cursor.checkpoint();
            self.advance();
            if !self.cursor.progressed_since(checkpoint) {
                break;
            }
        }
    }

    pub(super) fn arrow_starts_indented_body(&mut self) -> bool {
        let mut body_offset = 1;
        while matches!(
            self.cursor.lookahead(body_offset).kind,
            TokenKind::Newline | TokenKind::Newlines
        ) {
            body_offset += 1;
        }
        if self.cursor.lookahead(body_offset).kind == TokenKind::Indent {
            body_offset += 1;
        }

        let body = self.cursor.lookahead(body_offset).clone();
        let body_start = body.span.start();
        let arrow_end = self.current().span.end();
        let has_line_break = self
            .line_break_in_gap(arrow_end, body_start)
            .unwrap_or(false);
        has_line_break && self.can_start_block_stat(&body)
    }

    pub(super) fn fresh_wildcard_param_name(&mut self) -> TermName {
        let index = self.next_wildcard_param;
        self.next_wildcard_param = self.next_wildcard_param.saturating_add(1);
        let name = format!("$lambda_wildcard_{index}");
        TermName::new(self.names.intern(&name))
    }

    pub(crate) fn synthetic_type_tree_at(&mut self, start: u32) -> TreeId<Untyped> {
        let range = TextRange::new(start, start).expect("zero-width synthetic type range");
        self.alloc(
            TreeKind::TypeTree(dotty_core::ast::TypeTree),
            Some(SourceSpan::new(self.source_id, Span::without_point(range))),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compilation_unit::tests::{parser_for, token};
    use dotty_core::ast::{Function, ValDef};
    use dotty_core::{HardKeyword, NameInterner, TextRange, Token, TokenValue};

    #[test]
    fn parenthesized_lambda_parameters_stop_at_eof_before_or_after_a_binding() {
        for (text, expected_params, missing_close) in
            [("(", 0, true), ("(a", 1, false), ("(a,", 1, true)]
        {
            let mut names = NameInterner::new();
            let tokens =
                std::iter::once(token(TokenKind::Punctuation(Punctuation::LeftParen), 0, 1))
                    .chain((text.len() > 1).then(|| token(TokenKind::Identifier, 1, 2)))
                    .chain(
                        (text.len() > 2)
                            .then(|| token(TokenKind::Punctuation(Punctuation::Comma), 2, 3)),
                    )
                    .chain(std::iter::once(token(
                        TokenKind::Eof,
                        text.len() as u32,
                        text.len() as u32,
                    )))
                    .collect();
            let mut parser = parser_for(text, tokens, &mut names);
            let params = parser.parse_parenthesized_fun_params();
            assert_eq!(params.len(), expected_params);
            let [diagnostic] = parser.diagnostics() else {
                panic!("expected one EOF report")
            };
            assert_eq!(
                diagnostic.span(),
                TextRange::new(text.len() as u32, text.len() as u32).unwrap()
            );
            let expected = if missing_close {
                ExpressionIssue::ExpectedLambdaParameterCloseParen {
                    found: TokenKind::Eof,
                }
            } else {
                ExpressionIssue::ExpectedLambdaParameterSeparator {
                    found: TokenKind::Eof,
                }
            };
            assert_eq!(diagnostic.issue(), &ParseIssue::Expression(expected));
        }
    }

    #[test]
    fn parses_a_single_parameter_function_literal() {
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            "x => x",
            vec![
                token(TokenKind::Identifier, 0, 1),
                Token {
                    kind: TokenKind::Operator,
                    span: TextRange::new(2, 4).unwrap(),
                    value: TokenValue::None,
                },
                token(TokenKind::Identifier, 5, 6),
                token(TokenKind::Eof, 6, 6),
            ],
            &mut names,
        );

        let tree = parser.expr();
        let TreeKind::PhaseSpecific(UntypedNode::Function(Function { params, body })) =
            parser.ast().get(tree).kind.clone()
        else {
            panic!("expected a function literal");
        };
        assert_eq!(params.len(), 1);
        assert!(matches!(
            parser.ast().get(params[0]).kind,
            TreeKind::ValDef(_)
        ));
        assert!(matches!(parser.ast().get(body).kind, TreeKind::Ident(_)));
        assert_eq!(
            parser.ast().get(tree).position.unwrap().span().range(),
            TextRange::new(0, 6).unwrap()
        );
        assert!(parser.diagnostics().is_empty());
    }

    #[test]
    fn parses_a_single_parameter_function_literal_with_a_unicode_arrow() {
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            "x ⇒ x",
            vec![
                token(TokenKind::Identifier, 0, 1),
                token(TokenKind::Operator, 2, 5),
                token(TokenKind::Identifier, 6, 7),
                token(TokenKind::Eof, 7, 7),
            ],
            &mut names,
        );

        let tree = parser.expr();
        let TreeKind::PhaseSpecific(UntypedNode::Function(Function { params, body })) =
            &parser.ast().get(tree).kind
        else {
            panic!("expected a function literal");
        };
        assert_eq!(params.len(), 1);
        assert!(matches!(parser.ast().get(*body).kind, TreeKind::Ident(_)));
        assert!(
            parser.diagnostics().is_empty(),
            "{:?}",
            parser.diagnostics()
        );
        assert_eq!(parser.current().kind, TokenKind::Eof);
    }

    #[test]
    fn parses_a_legacy_implicit_lambda_as_an_application_argument() {
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            "f(implicit unsafe => unsafe.run())",
            vec![
                token(TokenKind::Identifier, 0, 1),
                token(TokenKind::Punctuation(Punctuation::LeftParen), 1, 2),
                token(TokenKind::Keyword(HardKeyword::Implicit), 2, 10),
                token(TokenKind::Identifier, 11, 17),
                Token {
                    kind: TokenKind::Operator,
                    span: TextRange::new(18, 20).unwrap(),
                    value: TokenValue::None,
                },
                token(TokenKind::Identifier, 21, 27),
                token(TokenKind::Punctuation(Punctuation::Dot), 27, 28),
                token(TokenKind::Identifier, 28, 31),
                token(TokenKind::Punctuation(Punctuation::LeftParen), 31, 32),
                token(TokenKind::Punctuation(Punctuation::RightParen), 32, 33),
                token(TokenKind::Punctuation(Punctuation::RightParen), 33, 34),
                token(TokenKind::Eof, 34, 34),
            ],
            &mut names,
        );

        let tree = parser.expr();
        let TreeKind::Apply(application) = &parser.ast().get(tree).kind else {
            panic!("expected an application");
        };
        let TreeKind::PhaseSpecific(UntypedNode::Function(function)) =
            &parser.ast().get(application.args[0]).kind
        else {
            panic!("expected the legacy lambda argument");
        };
        let TreeKind::ValDef(parameter) = &parser.ast().get(function.params[0]).kind else {
            panic!("expected a lambda parameter");
        };
        assert!(
            parameter
                .metadata
                .modifiers
                .contains(&dotty_core::ast::Modifier::Implicit)
        );
        assert!(parser.diagnostics().is_empty());
        assert_eq!(parser.current().kind, TokenKind::Eof);
    }

    #[test]
    fn parses_a_legacy_implicit_lambda_with_a_unicode_arrow() {
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            "implicit x ⇒ x",
            vec![
                token(TokenKind::Keyword(HardKeyword::Implicit), 0, 8),
                token(TokenKind::Identifier, 9, 10),
                token(TokenKind::Operator, 11, 14),
                token(TokenKind::Identifier, 15, 16),
                token(TokenKind::Eof, 16, 16),
            ],
            &mut names,
        );

        let tree = parser.expr();
        let TreeKind::PhaseSpecific(UntypedNode::Function(function)) = &parser.ast().get(tree).kind
        else {
            panic!("expected a legacy implicit function literal");
        };
        let TreeKind::ValDef(parameter) = &parser.ast().get(function.params[0]).kind else {
            panic!("expected an implicit function parameter");
        };
        assert!(
            parameter
                .metadata
                .modifiers
                .contains(&dotty_core::ast::Modifier::Implicit)
        );
        assert!(matches!(
            parser.ast().get(function.body).kind,
            TreeKind::Ident(_)
        ));
        assert!(
            parser.diagnostics().is_empty(),
            "{:?}",
            parser.diagnostics()
        );
        assert_eq!(parser.current().kind, TokenKind::Eof);
    }

    #[test]
    fn parses_parenthesized_legacy_implicit_lambda_parameters() {
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            "implicit (x: Int) => x",
            vec![
                token(TokenKind::Keyword(HardKeyword::Implicit), 0, 8),
                token(TokenKind::Punctuation(Punctuation::LeftParen), 9, 10),
                token(TokenKind::Identifier, 10, 11),
                token(TokenKind::ColonOp, 11, 12),
                token(TokenKind::Identifier, 13, 16),
                token(TokenKind::Punctuation(Punctuation::RightParen), 16, 17),
                Token {
                    kind: TokenKind::Operator,
                    span: TextRange::new(18, 20).unwrap(),
                    value: TokenValue::None,
                },
                token(TokenKind::Identifier, 21, 22),
                token(TokenKind::Eof, 22, 22),
            ],
            &mut names,
        );

        let tree = parser.expr();
        let TreeKind::PhaseSpecific(UntypedNode::Function(Function { params, body })) =
            &parser.ast().get(tree).kind
        else {
            panic!("expected a legacy implicit function literal");
        };
        let [parameter] = params.as_slice() else {
            panic!("expected one parenthesized parameter");
        };
        let TreeKind::ValDef(parameter) = &parser.ast().get(*parameter).kind else {
            panic!("expected a function parameter definition");
        };
        assert!(
            parameter
                .metadata
                .modifiers
                .contains(&dotty_core::ast::Modifier::Implicit)
        );
        let TreeKind::Ident(parameter_type) = &parser.ast().get(parameter.tpt).kind else {
            panic!("expected the parameter type");
        };
        assert_eq!(parser.names.resolve(parameter_type.name.text()), "Int");
        assert!(matches!(parser.ast().get(*body).kind, TreeKind::Ident(_)));
        assert!(parser.diagnostics().is_empty());
        assert_eq!(parser.current().kind, TokenKind::Eof);
    }

    #[test]
    fn closes_a_feedback_lambda_body_at_its_enclosing_parenthesis() {
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            "x =>\n  y)",
            vec![
                token(TokenKind::Identifier, 0, 1),
                Token {
                    kind: TokenKind::Operator,
                    span: TextRange::new(2, 4).unwrap(),
                    value: TokenValue::None,
                },
                token(TokenKind::Newline, 4, 5),
                token(TokenKind::Indent, 7, 7),
                token(TokenKind::Identifier, 7, 8),
                token(TokenKind::Punctuation(Punctuation::RightParen), 8, 9),
                token(TokenKind::Eof, 9, 9),
            ],
            &mut names,
        );

        let tree = parser.expr();
        let TreeKind::PhaseSpecific(UntypedNode::Function(function)) = &parser.ast().get(tree).kind
        else {
            panic!("expected a function literal");
        };

        assert!(matches!(
            parser.ast().get(function.body).kind,
            TreeKind::Ident(_)
        ));
        assert_eq!(
            parser.current().kind,
            TokenKind::Punctuation(Punctuation::RightParen)
        );
        assert!(parser.diagnostics().is_empty());
    }

    #[test]
    fn parses_a_lambda_body_after_a_newline_without_an_indent_token() {
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            "x =>\n  y)",
            vec![
                token(TokenKind::Identifier, 0, 1),
                Token {
                    kind: TokenKind::Operator,
                    span: TextRange::new(2, 4).unwrap(),
                    value: TokenValue::None,
                },
                token(TokenKind::Newline, 4, 5),
                token(TokenKind::Identifier, 7, 8),
                token(TokenKind::Punctuation(Punctuation::RightParen), 8, 9),
                token(TokenKind::Eof, 9, 9),
            ],
            &mut names,
        );

        let tree = parser.expr();
        let TreeKind::PhaseSpecific(UntypedNode::Function(function)) = &parser.ast().get(tree).kind
        else {
            panic!("expected a function literal");
        };

        assert!(matches!(
            parser.ast().get(function.body).kind,
            TreeKind::Ident(_)
        ));
        assert_eq!(
            parser.current().kind,
            TokenKind::Punctuation(Punctuation::RightParen)
        );
        assert!(parser.diagnostics().is_empty());
    }

    #[test]
    fn does_not_consume_a_lambda_newline_before_a_closing_parenthesis() {
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            "x =>\n)",
            vec![
                token(TokenKind::Identifier, 0, 1),
                Token {
                    kind: TokenKind::Operator,
                    span: TextRange::new(2, 4).unwrap(),
                    value: TokenValue::None,
                },
                token(TokenKind::Newline, 4, 5),
                token(TokenKind::Punctuation(Punctuation::RightParen), 5, 6),
                token(TokenKind::Eof, 6, 6),
            ],
            &mut names,
        );

        let tree = parser.expr();

        assert!(matches!(
            parser.ast().get(tree).kind,
            TreeKind::PhaseSpecific(UntypedNode::Function(_))
        ));
        assert_eq!(parser.current().kind, TokenKind::Newline);
        let diagnostic = parser
            .diagnostics()
            .last()
            .expect("missing body diagnostic");
        assert_eq!(
            diagnostic.issue(),
            &ParseIssue::Expression(ExpressionIssue::ExpectedLambdaBody {
                found: TokenKind::Newline,
            })
        );
        assert_eq!(diagnostic.span(), TextRange::new(4, 5).unwrap());
    }

    #[test]
    fn closes_a_feedback_lambda_body_at_its_enclosing_brace() {
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            "x =>\n  y}",
            vec![
                token(TokenKind::Identifier, 0, 1),
                Token {
                    kind: TokenKind::Operator,
                    span: TextRange::new(2, 4).unwrap(),
                    value: TokenValue::None,
                },
                token(TokenKind::Newline, 4, 5),
                token(TokenKind::Indent, 7, 7),
                token(TokenKind::Identifier, 7, 8),
                token(TokenKind::Punctuation(Punctuation::RightBrace), 8, 9),
                token(TokenKind::Eof, 9, 9),
            ],
            &mut names,
        );

        let tree = parser.expr();
        let TreeKind::PhaseSpecific(UntypedNode::Function(function)) = &parser.ast().get(tree).kind
        else {
            panic!("expected a function literal");
        };

        assert!(matches!(
            parser.ast().get(function.body).kind,
            TreeKind::Ident(_)
        ));
        assert_eq!(
            parser.current().kind,
            TokenKind::Punctuation(Punctuation::RightBrace)
        );
        assert!(parser.diagnostics().is_empty());
    }

    #[test]
    fn parses_empty_parenthesized_function_parameters() {
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            "() => unit",
            vec![
                token(TokenKind::Punctuation(Punctuation::LeftParen), 0, 1),
                token(TokenKind::Punctuation(Punctuation::RightParen), 1, 2),
                Token {
                    kind: TokenKind::Operator,
                    span: TextRange::new(3, 5).unwrap(),
                    value: TokenValue::None,
                },
                token(TokenKind::Identifier, 6, 10),
                token(TokenKind::Eof, 10, 10),
            ],
            &mut names,
        );

        let tree = parser.expr();
        let TreeKind::PhaseSpecific(UntypedNode::Function(ref function)) =
            parser.ast().get(tree).kind
        else {
            panic!("expected a function literal");
        };
        assert!(function.params.is_empty());
        assert!(matches!(
            parser.ast().get(function.body).kind,
            TreeKind::Ident(_)
        ));
        assert!(parser.diagnostics().is_empty());
    }

    #[test]
    fn parses_typed_function_parameters_with_type_namespace_names() {
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            "(x: A, y: pkg.B) => y",
            vec![
                token(TokenKind::Punctuation(Punctuation::LeftParen), 0, 1),
                token(TokenKind::Identifier, 1, 2),
                token(TokenKind::ColonOp, 2, 3),
                token(TokenKind::Identifier, 4, 5),
                token(TokenKind::Punctuation(Punctuation::Comma), 5, 6),
                token(TokenKind::Identifier, 7, 8),
                token(TokenKind::ColonOp, 8, 9),
                token(TokenKind::Identifier, 10, 13),
                token(TokenKind::Punctuation(Punctuation::Dot), 13, 14),
                token(TokenKind::Identifier, 14, 15),
                token(TokenKind::Punctuation(Punctuation::RightParen), 15, 16),
                Token {
                    kind: TokenKind::Operator,
                    span: TextRange::new(17, 19).unwrap(),
                    value: TokenValue::None,
                },
                token(TokenKind::Identifier, 20, 21),
                token(TokenKind::Eof, 21, 21),
            ],
            &mut names,
        );

        let tree = parser.expr();
        let TreeKind::PhaseSpecific(UntypedNode::Function(ref function)) =
            parser.ast().get(tree).kind
        else {
            panic!("expected a function literal");
        };
        assert_eq!(function.params.len(), 2);
        for parameter in &function.params {
            let TreeKind::ValDef(ValDef { rhs, .. }) = &parser.ast().get(*parameter).kind else {
                panic!("expected a ValDef parameter");
            };
            assert!(rhs.is_none());
        }
        let TreeKind::Select(selection) = parser
            .ast()
            .get(match parser.ast().get(function.params[1]).kind {
                TreeKind::ValDef(ref definition) => definition.tpt,
                _ => unreachable!(),
            })
            .kind
        else {
            panic!("expected a qualified type tree");
        };
        assert!(selection.name.is_type());
        assert!(parser.diagnostics().is_empty());
    }

    #[test]
    fn parses_a_context_function_literal_with_given_parameter_metadata() {
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            "ctx ?=> use(ctx)",
            vec![
                token(TokenKind::Identifier, 0, 3),
                Token {
                    kind: TokenKind::Operator,
                    span: TextRange::new(4, 7).unwrap(),
                    value: TokenValue::None,
                },
                token(TokenKind::Identifier, 8, 11),
                token(TokenKind::Punctuation(Punctuation::LeftParen), 11, 12),
                token(TokenKind::Identifier, 12, 15),
                token(TokenKind::Punctuation(Punctuation::RightParen), 15, 16),
                token(TokenKind::Eof, 16, 16),
            ],
            &mut names,
        );

        let tree = parser.expr();
        let TreeKind::PhaseSpecific(UntypedNode::Function(ref function)) =
            parser.ast().get(tree).kind
        else {
            panic!("expected a context function literal");
        };
        let TreeKind::ValDef(parameter) = &parser.ast().get(function.params[0]).kind else {
            panic!("expected a ValDef parameter");
        };
        assert_eq!(
            parameter.metadata.modifiers,
            vec![dotty_core::ast::Modifier::Given]
        );
        assert!(parser.diagnostics().is_empty());
    }

    #[test]
    fn diagnoses_an_empty_context_function_parameter_list() {
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            "() ?=> body",
            vec![
                token(TokenKind::Punctuation(Punctuation::LeftParen), 0, 1),
                token(TokenKind::Punctuation(Punctuation::RightParen), 1, 2),
                Token {
                    kind: TokenKind::Operator,
                    span: TextRange::new(3, 6).unwrap(),
                    value: TokenValue::None,
                },
                token(TokenKind::Identifier, 7, 11),
                token(TokenKind::Eof, 11, 11),
            ],
            &mut names,
        );

        let tree = parser.expr();
        assert!(matches!(
            parser.ast().get(tree).kind,
            TreeKind::PhaseSpecific(UntypedNode::Function(_))
        ));
        let diagnostic = parser
            .diagnostics()
            .last()
            .expect("missing parameter diagnostic");
        assert_eq!(
            diagnostic.issue(),
            &ParseIssue::Expression(ExpressionIssue::ContextFunctionRequiresParameter {
                found: TokenKind::Operator,
            })
        );
        assert_eq!(diagnostic.span(), TextRange::new(3, 6).unwrap());
    }

    #[test]
    fn missing_lambda_body_reports_a_diagnostic_and_reaches_eof() {
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            "x =>",
            vec![
                token(TokenKind::Identifier, 0, 1),
                Token {
                    kind: TokenKind::Operator,
                    span: TextRange::new(2, 4).unwrap(),
                    value: TokenValue::None,
                },
                token(TokenKind::Eof, 4, 4),
            ],
            &mut names,
        );

        let tree = parser.expr();

        assert!(matches!(
            parser.ast().get(tree).kind,
            TreeKind::PhaseSpecific(UntypedNode::Function(_))
        ));
        assert_eq!(parser.current().kind, TokenKind::Eof);
        assert_eq!(
            parser.diagnostics()[0].issue(),
            &ParseIssue::Expression(ExpressionIssue::ExpectedLambdaBody {
                found: TokenKind::Eof,
            })
        );
        assert_eq!(
            parser.diagnostics()[0].span(),
            TextRange::new(4, 4).unwrap()
        );
    }

    #[test]
    fn malformed_lambda_parameters_report_a_diagnostic_and_consume_the_input() {
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            "(x y) => x",
            vec![
                token(TokenKind::Punctuation(Punctuation::LeftParen), 0, 1),
                token(TokenKind::Identifier, 1, 2),
                token(TokenKind::Identifier, 3, 4),
                token(TokenKind::Punctuation(Punctuation::RightParen), 4, 5),
                Token {
                    kind: TokenKind::Operator,
                    span: TextRange::new(6, 8).unwrap(),
                    value: TokenValue::None,
                },
                token(TokenKind::Identifier, 9, 10),
                token(TokenKind::Eof, 10, 10),
            ],
            &mut names,
        );

        let tree = parser.expr();

        assert!(matches!(
            parser.ast().get(tree).kind,
            TreeKind::PhaseSpecific(UntypedNode::Function(_))
        ));
        assert_eq!(parser.current().kind, TokenKind::Eof);
        assert_eq!(
            parser.diagnostics()[0].issue(),
            &ParseIssue::Expression(ExpressionIssue::ExpectedLambdaParameterSeparator {
                found: TokenKind::Identifier,
            })
        );
        assert_eq!(
            parser.diagnostics()[0].span(),
            TextRange::new(3, 4).unwrap()
        );
    }

    #[test]
    fn lambda_body_in_a_case_region_uses_a_block() {
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            "x => x",
            vec![
                token(TokenKind::Identifier, 0, 1),
                Token {
                    kind: TokenKind::Operator,
                    span: TextRange::new(2, 4).unwrap(),
                    value: TokenValue::None,
                },
                token(TokenKind::Identifier, 5, 6),
                token(TokenKind::Eof, 6, 6),
            ],
            &mut names,
        );

        let tree = parser.with_location(Location::InBlock, |parser| parser.expr());
        let TreeKind::PhaseSpecific(UntypedNode::Function(ref function)) =
            parser.ast().get(tree).kind
        else {
            panic!("expected a function literal");
        };

        assert!(matches!(
            parser.ast().get(function.body).kind,
            TreeKind::Block(_)
        ));
        assert!(parser.diagnostics().is_empty());
    }

    #[test]
    fn lambda_inside_a_braced_block_keeps_its_block_without_consuming_delimiter() {
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            "x => x}",
            vec![
                token(TokenKind::Identifier, 0, 1),
                Token {
                    kind: TokenKind::Operator,
                    span: TextRange::new(2, 4).unwrap(),
                    value: TokenValue::None,
                },
                token(TokenKind::Identifier, 5, 6),
                token(TokenKind::Punctuation(Punctuation::RightBrace), 6, 7),
                token(TokenKind::Eof, 7, 7),
            ],
            &mut names,
        );

        let tree = parser.with_block_end(
            Some(TokenKind::Punctuation(Punctuation::RightBrace)),
            |parser| parser.with_location(Location::InBlock, |parser| parser.expr()),
        );
        let TreeKind::PhaseSpecific(UntypedNode::Function(function)) = &parser.ast().get(tree).kind
        else {
            panic!("expected a function literal");
        };
        let TreeKind::Block(dotty_core::ast::Block { stats, expr }) =
            &parser.ast().get(function.body).kind
        else {
            panic!("expected a one-expression block body");
        };
        assert!(stats.is_empty());
        assert!(matches!(parser.ast().get(*expr).kind, TreeKind::Ident(_)));
        assert_eq!(
            parser.current().kind,
            TokenKind::Punctuation(Punctuation::RightBrace)
        );
        assert!(parser.diagnostics().is_empty());
    }

    #[test]
    fn indented_single_expression_lambda_in_braces_preserves_the_body_block() {
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            "{ x =>\n  x\n}",
            vec![
                token(TokenKind::Punctuation(Punctuation::LeftBrace), 0, 1),
                token(TokenKind::Identifier, 2, 3),
                token(TokenKind::Operator, 4, 6),
                token(TokenKind::Indent, 9, 9),
                token(TokenKind::Identifier, 9, 10),
                token(TokenKind::Outdent, 11, 11),
                token(TokenKind::Punctuation(Punctuation::RightBrace), 11, 12),
                token(TokenKind::Eof, 12, 12),
            ],
            &mut names,
        );
        let root = parser.simple_expr();
        let TreeKind::Block(outer) = &parser.ast().get(root).kind else {
            panic!("expected the braced block");
        };
        let TreeKind::PhaseSpecific(UntypedNode::Function(function)) =
            &parser.ast().get(outer.expr).kind
        else {
            panic!("expected the lambda");
        };
        let body = parser.ast().get(function.body);
        let TreeKind::Block(block) = &body.kind else {
            panic!("expected the indented lambda body to retain its block");
        };
        assert!(block.stats.is_empty());
        assert!(matches!(
            parser.ast().get(block.expr).kind,
            TreeKind::Ident(_)
        ));
        assert_eq!(
            body.position.unwrap().span().range(),
            TextRange::new(9, 10).unwrap()
        );
        assert_eq!(parser.current().kind, TokenKind::Eof);
        assert!(parser.diagnostics().is_empty());
    }

    #[test]
    fn lambda_case_body_leaves_the_next_case_boundary_available() {
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            "x => first; second case",
            vec![
                token(TokenKind::Identifier, 0, 1),
                Token {
                    kind: TokenKind::Operator,
                    span: TextRange::new(2, 4).unwrap(),
                    value: TokenValue::None,
                },
                token(TokenKind::Identifier, 5, 10),
                token(TokenKind::Punctuation(Punctuation::Semicolon), 10, 11),
                token(TokenKind::Identifier, 12, 18),
                token(TokenKind::Keyword(dotty_core::HardKeyword::Case), 19, 23),
                token(TokenKind::Eof, 23, 23),
            ],
            &mut names,
        );

        let tree = parser.with_case_body(|parser| {
            parser.with_location(Location::InBlock, |parser| parser.expr())
        });
        let TreeKind::PhaseSpecific(UntypedNode::Function(ref function)) =
            parser.ast().get(tree).kind
        else {
            panic!("expected a function literal");
        };
        let TreeKind::Block(ref body) = parser.ast().get(function.body).kind else {
            panic!("expected the lambda body to be a block");
        };

        assert_eq!(body.stats.len(), 1);
        assert!(matches!(
            parser.ast().get(body.expr).kind,
            TreeKind::Ident(_)
        ));
        assert_eq!(
            parser.current().kind,
            TokenKind::Keyword(dotty_core::HardKeyword::Case)
        );
        assert!(parser.diagnostics().is_empty());
    }

    #[test]
    fn lambda_case_body_leaves_a_closing_brace_available() {
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            "x => first; second }",
            vec![
                token(TokenKind::Identifier, 0, 1),
                Token {
                    kind: TokenKind::Operator,
                    span: TextRange::new(2, 4).unwrap(),
                    value: TokenValue::None,
                },
                token(TokenKind::Identifier, 5, 10),
                token(TokenKind::Punctuation(Punctuation::Semicolon), 10, 11),
                token(TokenKind::Identifier, 12, 18),
                token(TokenKind::Punctuation(Punctuation::RightBrace), 19, 20),
                token(TokenKind::Eof, 20, 20),
            ],
            &mut names,
        );

        let tree = parser.with_case_body(|parser| {
            parser.with_location(Location::InBlock, |parser| parser.expr())
        });
        let TreeKind::PhaseSpecific(UntypedNode::Function(ref function)) =
            parser.ast().get(tree).kind
        else {
            panic!("expected a function literal");
        };
        let TreeKind::Block(ref body) = parser.ast().get(function.body).kind else {
            panic!("expected the lambda body to be a block");
        };

        assert_eq!(body.stats.len(), 1);
        assert!(matches!(
            parser.ast().get(body.expr).kind,
            TreeKind::Ident(_)
        ));
        assert_eq!(
            parser.current().kind,
            TokenKind::Punctuation(Punctuation::RightBrace)
        );
        assert!(parser.diagnostics().is_empty());
    }

    #[test]
    fn lambda_case_body_leaves_an_outdent_available() {
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            "x => first; second\n",
            vec![
                token(TokenKind::Identifier, 0, 1),
                Token {
                    kind: TokenKind::Operator,
                    span: TextRange::new(2, 4).unwrap(),
                    value: TokenValue::None,
                },
                token(TokenKind::Identifier, 5, 10),
                token(TokenKind::Punctuation(Punctuation::Semicolon), 10, 11),
                token(TokenKind::Identifier, 12, 18),
                token(TokenKind::Newline, 18, 19),
                token(TokenKind::Outdent, 19, 19),
                token(TokenKind::Eof, 19, 19),
            ],
            &mut names,
        );

        let tree = parser.with_case_body(|parser| {
            parser.with_location(Location::InBlock, |parser| parser.expr())
        });
        let TreeKind::PhaseSpecific(UntypedNode::Function(ref function)) =
            parser.ast().get(tree).kind
        else {
            panic!("expected a function literal");
        };
        let TreeKind::Block(ref body) = parser.ast().get(function.body).kind else {
            panic!("expected the lambda body to be a block");
        };

        assert_eq!(body.stats.len(), 1);
        assert!(matches!(
            parser.ast().get(body.expr).kind,
            TreeKind::Ident(_)
        ));
        assert_eq!(parser.current().kind, TokenKind::Outdent);
        assert!(parser.diagnostics().is_empty());
    }

    #[test]
    fn lambda_in_a_braced_block_owns_the_remaining_block_body() {
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            "{ x => first\n second }",
            vec![
                token(TokenKind::Punctuation(Punctuation::LeftBrace), 0, 1),
                token(TokenKind::Identifier, 2, 3),
                Token {
                    kind: TokenKind::Operator,
                    span: TextRange::new(4, 6).unwrap(),
                    value: TokenValue::None,
                },
                token(TokenKind::Identifier, 7, 12),
                token(TokenKind::Newline, 12, 13),
                token(TokenKind::Identifier, 14, 20),
                token(TokenKind::Punctuation(Punctuation::RightBrace), 21, 22),
                token(TokenKind::Eof, 22, 22),
            ],
            &mut names,
        );

        let tree = parser.simple_expr();
        let TreeKind::Block(ref outer) = parser.ast().get(tree).kind else {
            panic!("expected an outer block");
        };
        let TreeKind::PhaseSpecific(UntypedNode::Function(ref function)) =
            parser.ast().get(outer.expr).kind
        else {
            panic!("expected a function literal as the block result");
        };
        let TreeKind::Block(ref body) = parser.ast().get(function.body).kind else {
            panic!("expected the lambda to own a block body");
        };
        assert_eq!(body.stats.len(), 1);
        assert!(matches!(
            parser.ast().get(body.stats[0]).kind,
            TreeKind::Ident(_)
        ));
        assert!(matches!(
            parser.ast().get(body.expr).kind,
            TreeKind::Ident(_)
        ));
        assert!(parser.diagnostics().is_empty());
    }

    #[test]
    fn lambda_with_an_indented_body_consumes_the_layout_region() {
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            "x =>\n  first\n  second",
            vec![
                token(TokenKind::Identifier, 0, 1),
                Token {
                    kind: TokenKind::Operator,
                    span: TextRange::new(2, 4).unwrap(),
                    value: TokenValue::None,
                },
                token(TokenKind::Newline, 4, 5),
                token(TokenKind::Indent, 5, 5),
                token(TokenKind::Identifier, 7, 12),
                token(TokenKind::Newline, 12, 13),
                token(TokenKind::Identifier, 15, 21),
                token(TokenKind::Outdent, 21, 21),
                token(TokenKind::Eof, 21, 21),
            ],
            &mut names,
        );

        let tree = parser.expr();
        let TreeKind::PhaseSpecific(UntypedNode::Function(ref function)) =
            parser.ast().get(tree).kind
        else {
            panic!("expected a function literal");
        };
        assert!(matches!(
            parser.ast().get(function.body).kind,
            TreeKind::Block(_)
        ));
        assert_eq!(parser.current().kind, TokenKind::Eof);
        assert!(parser.diagnostics().is_empty());
    }

    #[test]
    fn lambda_arrow_opens_layout_for_a_local_definition_body() {
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            "x =>\n  val y = 1\n  y",
            vec![
                token(TokenKind::Identifier, 0, 1),
                Token {
                    kind: TokenKind::Operator,
                    span: TextRange::new(2, 4).unwrap(),
                    value: TokenValue::None,
                },
                token(TokenKind::Newline, 4, 5),
                token(TokenKind::Keyword(HardKeyword::Val), 7, 10),
                token(TokenKind::Identifier, 11, 12),
                token(TokenKind::Operator, 13, 14),
                token(TokenKind::IntegerLiteral, 15, 16),
                token(TokenKind::Newline, 16, 17),
                token(TokenKind::Identifier, 19, 20),
                token(TokenKind::Outdent, 20, 20),
                token(TokenKind::Eof, 20, 20),
            ],
            &mut names,
        );

        parser.advance();
        assert!(parser.arrow_starts_indented_body());
    }

    #[test]
    fn lambda_arrow_opens_layout_for_an_import_block_stat() {
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            "x =>\n  import scala.util.*\n  x",
            vec![
                token(TokenKind::Identifier, 0, 1),
                Token {
                    kind: TokenKind::Operator,
                    span: TextRange::new(2, 4).unwrap(),
                    value: TokenValue::None,
                },
                token(TokenKind::Newline, 4, 5),
                token(TokenKind::Keyword(HardKeyword::Import), 7, 13),
            ],
            &mut names,
        );

        parser.advance();
        assert!(parser.arrow_starts_indented_body());
    }

    #[test]
    fn lambda_arrow_opens_layout_for_a_local_case_class() {
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            "x =>\n  case class C()",
            vec![
                token(TokenKind::Identifier, 0, 1),
                Token {
                    kind: TokenKind::Operator,
                    span: TextRange::new(2, 4).unwrap(),
                    value: TokenValue::None,
                },
                token(TokenKind::Newline, 4, 5),
                token(TokenKind::CaseClass, 7, 17),
            ],
            &mut names,
        );

        parser.advance();
        assert!(parser.arrow_starts_indented_body());
    }

    #[test]
    fn lambda_arrow_opens_layout_for_a_local_case_object() {
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            "x =>\n  case object C",
            vec![
                token(TokenKind::Identifier, 0, 1),
                Token {
                    kind: TokenKind::Operator,
                    span: TextRange::new(2, 4).unwrap(),
                    value: TokenValue::None,
                },
                token(TokenKind::Newline, 4, 5),
                token(TokenKind::CaseObject, 7, 18),
            ],
            &mut names,
        );

        parser.advance();
        assert!(parser.arrow_starts_indented_body());
    }

    #[test]
    fn parses_local_definitions_in_an_indented_lambda_body() {
        let mut names = NameInterner::new();
        let mut parser = parser_for(
            "x =>\n  val y = 1\n  y",
            vec![
                token(TokenKind::Identifier, 0, 1),
                Token {
                    kind: TokenKind::Operator,
                    span: TextRange::new(2, 4).unwrap(),
                    value: TokenValue::None,
                },
                token(TokenKind::Newline, 4, 5),
                token(TokenKind::Indent, 7, 7),
                token(TokenKind::Keyword(HardKeyword::Val), 7, 10),
                token(TokenKind::Identifier, 11, 12),
                token(TokenKind::Operator, 13, 14),
                token(TokenKind::IntegerLiteral, 15, 16),
                token(TokenKind::Newline, 16, 17),
                token(TokenKind::Identifier, 19, 20),
                token(TokenKind::Outdent, 20, 20),
                token(TokenKind::Eof, 20, 20),
            ],
            &mut names,
        );

        let tree = parser.expr();
        let TreeKind::PhaseSpecific(UntypedNode::Function(function)) = &parser.ast().get(tree).kind
        else {
            panic!("expected a function literal");
        };
        let TreeKind::Block(body) = &parser.ast().get(function.body).kind else {
            panic!("expected a block lambda body");
        };
        assert_eq!(body.stats.len(), 1);
        assert!(matches!(
            parser.ast().get(body.stats[0]).kind,
            TreeKind::ValDef(_)
        ));
        assert!(matches!(
            parser.ast().get(body.expr).kind,
            TreeKind::Ident(_)
        ));
        assert_eq!(parser.current().kind, TokenKind::Eof);
        assert!(parser.diagnostics().is_empty());
    }
}
