//! Expression typing orchestration and shared expression helpers.

use std::collections::HashSet;

use super::application::{
    InfixApplicationRequest, ResolvedApplication, ZeroArgumentSelectionError,
};
use super::{ExpressionContext, SourceTyper, TyperError, tree_kind_name};
use dotty_core::ast::*;
use dotty_core::types::*;
use dotty_core::*;

mod annotated;
mod assignment;
pub(super) mod blocks;
mod control_flow;
mod conversion;
pub(super) mod function;
mod match_expr;
mod new;
mod patterns;
mod references;
pub(super) use blocks::LocalMethodIndex;
pub(super) use function::{FunctionLiteralIndex, FunctionLiteralTypingContext};
pub(in crate::typer) use references::SelectedMemberRequest;

impl SourceTyper<'_> {
    pub(in crate::typer) fn record_typed_child(
        &mut self,
        source_tree: TreeId<Untyped>,
        typed: TreeId<Typed>,
        new_mappings: &mut Vec<(SourceId, TreeId<Untyped>)>,
    ) -> Result<(), TyperError> {
        self.typed_index
            .insert(self.source, source_tree, typed)
            .map_err(|error| TyperError::ConflictingTypedExpression {
                source: error.source,
                tree_index: error.untyped.index(),
                existing: error.existing.index(),
                attempted: error.attempted.index(),
            })?;
        new_mappings.push((self.source, source_tree));
        Ok(())
    }

    /// Returns the canonical widened type for supported constants.
    pub(in crate::typer) fn constant_underlying_type(
        &mut self,
        constant: &Constant,
    ) -> Result<Option<TypeId>, ResolutionError> {
        match constant {
            Constant::Unit => Ok(Some(self.definitions.unit)),
            Constant::Boolean(_) => Ok(Some(self.definitions.boolean)),
            Constant::Byte(_) => Ok(Some(self.definitions.byte)),
            Constant::Short(_) => Ok(Some(self.definitions.short)),
            Constant::Char(_) => Ok(Some(self.definitions.char)),
            Constant::Int(_) => Ok(Some(self.definitions.int)),
            Constant::Long(_) => Ok(Some(self.definitions.long)),
            Constant::FloatBits(_) => Ok(Some(self.definitions.float)),
            Constant::DoubleBits(_) => Ok(Some(self.definitions.double)),
            Constant::String(_) | Constant::StringUtf16(_) => {
                self.canonical_java_lang_string_type()
            }
            Constant::Null | Constant::Class(_) => Ok(None),
        }
    }

    fn canonical_java_lang_string_type(&mut self) -> Result<Option<TypeId>, ResolutionError> {
        let store_checkpoint = self.store.checkpoint();
        let resolver_checkpoint = self.resolver.checkpoint();
        let result = self.resolve_canonical_java_lang_string_type();
        if !matches!(result, Ok(Some(_))) {
            self.resolver.rollback_to(self.store, resolver_checkpoint);
            self.store.rollback_to(store_checkpoint);
        }
        result
    }

    fn resolve_canonical_java_lang_string_type(
        &mut self,
    ) -> Result<Option<TypeId>, ResolutionError> {
        let path = ["java", "lang"];
        let package = if let Some(package) = self.packages.symbol(&path) {
            package
        } else {
            let Some(package) = self.resolver.resolve_package(self.store, &path)? else {
                return Ok(None);
            };
            if !self.is_canonical_java_lang_package(package) {
                return Err(ResolutionError::Malformed {
                    reason: "java.lang package resolution returned a non-canonical package"
                        .to_owned(),
                });
            }
            package
        };
        if !self.is_canonical_java_lang_package(package) {
            return Err(ResolutionError::Malformed {
                reason: "registered java.lang package has a non-canonical owner chain".to_owned(),
            });
        }

        let name = Name::new(self.store.names.intern("String"), Namespace::Type);
        if let Some(scope) = self.packages.scope_of(package)
            && self.store.scopes.contains(scope)
        {
            let candidates = self.store.scopes.get(scope).lookup_all(&name);
            if !candidates.is_empty() {
                if candidates.len() > 1 {
                    return Err(ResolutionError::Ambiguous {
                        candidates: candidates.len(),
                    });
                }
                let canonical = candidates
                    .iter()
                    .copied()
                    .filter(|symbol| self.is_canonical_java_lang_string_symbol(*symbol))
                    .collect::<Vec<_>>();
                return match canonical.as_slice() {
                    [symbol] => Ok(Some(self.string_type_reference(*symbol))),
                    [] => Ok(None),
                    _ => Err(ResolutionError::Ambiguous {
                        candidates: canonical.len(),
                    }),
                };
            }
        }

        let prefix = self.package_type_prefix(package);
        let request = MemberRequest {
            prefix,
            name,
            selector: MemberSelector::Unique,
            space: MemberSpace::Prefix,
        };
        let Some(symbol) = self.resolver.resolve_member(self.store, &request)? else {
            return Ok(None);
        };
        if !self.store.symbols.contains(symbol) {
            return Err(ResolutionError::Malformed {
                reason: "java.lang.String resolution returned an unknown symbol".to_owned(),
            });
        }
        if !self.is_canonical_java_lang_string_symbol(symbol) {
            return Ok(None);
        }
        Ok(Some(self.string_type_reference(symbol)))
    }

    fn is_canonical_java_lang_package(&self, package: SymbolId) -> bool {
        if !self.store.symbols.contains(package) {
            return false;
        }
        let lang = self.store.symbols.get(package);
        if lang.kind != SymbolKind::Package
            || !lang.name.is_term()
            || self.store.names.resolve(lang.name.text()) != "lang"
        {
            return false;
        }
        let Some(java) = lang.owner else {
            return false;
        };
        if !self.store.symbols.contains(java) {
            return false;
        }
        let java_symbol = self.store.symbols.get(java);
        if java_symbol.kind != SymbolKind::Package
            || !java_symbol.name.is_term()
            || self.store.names.resolve(java_symbol.name.text()) != "java"
        {
            return false;
        }
        let Some(root) = java_symbol.owner else {
            return false;
        };
        if !self.store.symbols.contains(root) {
            return false;
        }
        let root_symbol = self.store.symbols.get(root);
        root_symbol.kind == SymbolKind::Package
            && root_symbol.name.is_term()
            && self.store.names.resolve(root_symbol.name.text()).is_empty()
            && root_symbol.owner.is_none()
    }

    fn string_type_reference(&mut self, symbol: SymbolId) -> TypeId {
        let prefix = self.type_symbol_prefix(symbol);
        self.store.types.alloc(Type::TypeRef {
            prefix,
            target: TypeRefTarget::Symbol(symbol),
        })
    }

    pub(super) fn type_prefix_expression(
        &mut self,
        tree: TreeId<Untyped>,
        prefix: dotty_core::ast::PrefixOp,
        position: Option<SourceSpan>,
        context: ExpressionContext,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
        new_mappings: &mut Vec<(SourceId, TreeId<Untyped>)>,
    ) -> Result<TreeId<Typed>, TyperError> {
        let unary_name = match self.store.names.resolve(prefix.op.text()) {
            "!" => "unary_!",
            "~" => "unary_~",
            "+" => "unary_+",
            "-" => "unary_-",
            _ => {
                return Err(TyperError::UnsupportedPrefixOperator {
                    source: self.source,
                    tree_index: tree.index(),
                    operator: prefix.op,
                });
            }
        };
        if !prefix.op.is_term() {
            return Err(TyperError::UnsupportedPrefixOperator {
                source: self.source,
                tree_index: tree.index(),
                operator: prefix.op,
            });
        }
        let unary_name = Name::new(self.store.names.intern(unary_name), Namespace::Term);
        let operand =
            self.type_value_expression_inner(prefix.operand, context, info_journal, new_mappings)?;
        self.type_zero_argument_selected_call(
            tree.index(),
            operand,
            unary_name,
            position,
            context,
            info_journal,
        )
        .map_err(|error| match error {
            ZeroArgumentSelectionError::Selection(error) => error,
            ZeroArgumentSelectionError::MethodNeedsArgumentList => {
                TyperError::PrefixMethodNeedsArgumentList {
                    source: self.source,
                    tree_index: tree.index(),
                    name: unary_name,
                }
            }
            ZeroArgumentSelectionError::PolymorphicDeferred => {
                TyperError::PrefixPolymorphicDeferred {
                    source: self.source,
                    tree_index: tree.index(),
                    name: unary_name,
                }
            }
        })
    }

    pub(super) fn type_infix_expression(
        &mut self,
        tree: TreeId<Untyped>,
        infix: dotty_core::ast::InfixOp,
        position: Option<SourceSpan>,
        context: ExpressionContext,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
        new_mappings: &mut Vec<(SourceId, TreeId<Untyped>)>,
    ) -> Result<TreeId<Typed>, TyperError> {
        let operator_text = self.store.names.resolve(infix.op.text()).to_owned();
        if operator_text.ends_with(':') {
            return Err(TyperError::RightAssociativeInfixDeferred {
                source: self.source,
                tree_index: tree.index(),
                operator: infix.op,
            });
        }

        let left =
            self.type_value_expression_inner(infix.left, context, info_journal, new_mappings)?;
        let receiver_type = self.typed_arena.get(left).ty;
        let request = |qualifier, receiver_type| InfixApplicationRequest {
            operator: infix.op,
            qualifier,
            receiver_type,
            argument_tree: infix.right,
            context,
            tree_index: tree.index(),
            position,
        };
        let resolved = match self.resolve_infix_application_function(
            request(left, receiver_type),
            info_journal,
            new_mappings,
        ) {
            Ok(resolved) => resolved,
            Err(error @ TyperError::MemberNotFound { .. }) if operator_text == "+=" => {
                if let Some(assignment) = self.type_mutable_local_plus_assign_fallback(
                    tree,
                    infix,
                    position,
                    left,
                    receiver_type,
                    context,
                    info_journal,
                    new_mappings,
                )? {
                    return Ok(assignment);
                }
                return Err(error);
            }
            Err(TyperError::MemberLookup(error)) => {
                let super::lookup::MemberLookupError::ReceiverNotClassLike { ty } = *error else {
                    return Err(TyperError::MemberLookup(error));
                };
                // Only adapt the receiver whose lookup failed. A failure in the
                // right operand or a member on a nontrivial bound has priority.
                if !self.unbounded_infix_parameter(ty)
                    || self.any_equality_operator_name(infix.op)
                    || self.widen_expression_type_journaled(receiver_type, info_journal, 0)? != ty
                {
                    return Err(TyperError::MemberLookup(error));
                }
                let Some(qualifier) = self.try_conversion(
                    infix.left,
                    left,
                    ty,
                    super::contextual::ConversionUse::Member {
                        name: infix.op,
                        site: tree.index(),
                    },
                    context,
                    info_journal,
                )?
                else {
                    return Err(TyperError::MemberLookup(error));
                };
                self.resolve_infix_application_function(
                    request(qualifier, self.typed_arena.get(qualifier).ty),
                    info_journal,
                    new_mappings,
                )?
            }
            Err(error) => return Err(error),
        };
        self.type_resolved_application(
            ResolvedApplication {
                tree_index: tree.index(),
                application_kind: ApplyKind::Regular,
                argument_trees: vec![infix.right],
                position,
                context,
                function: resolved.typed,
                callable: resolved.callable,
                typed_arguments: Some(resolved.arguments),
                is_constructor_application: false,
            },
            info_journal,
            new_mappings,
        )
    }

    fn unbounded_infix_parameter(&self, ty: TypeId) -> bool {
        let Some(symbol) = self
            .store
            .types
            .try_get(ty)
            .and_then(Type::reference_symbol)
        else {
            return false;
        };
        if !self.store.symbols.contains(symbol)
            || self.store.symbols.get(symbol).kind != SymbolKind::TypeParameter
        {
            return false;
        }
        let SymbolInfo::Complete(bounds) = *self.store.symbols.info(symbol) else {
            return false;
        };
        matches!(self.store.types.try_get(bounds), Some(Type::Bounds { high, .. })
            if self.is_canonical_any_receiver(*high))
    }

    #[allow(clippy::too_many_arguments)]
    fn type_mutable_local_plus_assign_fallback(
        &mut self,
        tree: TreeId<Untyped>,
        infix: dotty_core::ast::InfixOp,
        position: Option<SourceSpan>,
        left: TreeId<Typed>,
        receiver_type: TypeId,
        context: ExpressionContext,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
        new_mappings: &mut Vec<(SourceId, TreeId<Untyped>)>,
    ) -> Result<Option<TreeId<Typed>>, TyperError> {
        if !matches!(
            self.arena.try_get(infix.left).map(|node| &node.kind),
            Some(TreeKind::Ident(_))
        ) || !self.is_mutable_local_selection_receiver(left, receiver_type)
        {
            return Ok(None);
        }
        let widened_receiver_type =
            self.widen_expression_type_journaled(receiver_type, info_journal, 0)?;
        if !matches!(
            self.conforms(widened_receiver_type, self.definitions.int),
            Ok(true)
        ) {
            return Ok(None);
        }

        // A lexical extension named `+=` has precedence over the assignment
        // rewrite. Infix extension resolution is still unsupported, so leave
        // that case visible instead of silently rewriting around it.
        let name_candidates =
            match self.expression_term_candidates(infix.op, context, tree.index(), position) {
                Ok(candidates) => candidates,
                Err(TyperError::TermNameNotFound { .. }) => Vec::new(),
                Err(_) => return Ok(None),
            };
        if name_candidates.iter().any(|symbol| {
            self.store
                .symbols
                .get(*symbol)
                .flags
                .contains(SymbolFlags::EXTENSION)
        }) {
            return Ok(None);
        }

        let plus = dotty_core::Name::new(self.store.names.intern("+"), dotty_core::Namespace::Term);
        let sum_function = self.resolve_infix_application_function(
            InfixApplicationRequest {
                operator: plus,
                qualifier: left,
                receiver_type,
                argument_tree: infix.right,
                context,
                tree_index: tree.index(),
                position,
            },
            info_journal,
            new_mappings,
        )?;
        let sum = self.type_resolved_application(
            ResolvedApplication {
                tree_index: tree.index(),
                application_kind: ApplyKind::Regular,
                argument_trees: vec![infix.right],
                position,
                context,
                function: sum_function.typed,
                callable: sum_function.callable,
                typed_arguments: Some(sum_function.arguments),
                is_constructor_application: false,
            },
            info_journal,
            new_mappings,
        )?;
        if !matches!(
            self.conforms(self.typed_arena.get(sum).ty, widened_receiver_type),
            Ok(true)
        ) {
            return Ok(None);
        }

        Ok(Some(
            TypedAstBuilder::new(&mut self.typed_arena, &self.store.types).assign(
                left,
                sum,
                self.definitions.unit,
                position,
            ),
        ))
    }

    pub(super) fn type_parenthesized_expression(
        &mut self,
        inner: TreeId<Untyped>,
        context: ExpressionContext,
        following_using: Option<&[TreeId<Untyped>]>,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
        new_mappings: &mut Vec<(SourceId, TreeId<Untyped>)>,
    ) -> Result<TreeId<Typed>, TyperError> {
        // Parens is source-only. Dotty's typed tree keeps the enclosed
        // expression, including its position and own type, as the result.
        // Typing the inner tree records its source mapping. The
        // dispatcher records the wrapper against this same typed identity.
        self.type_expression_with_following_using(
            inner,
            context,
            following_using,
            info_journal,
            new_mappings,
        )
    }

    pub(in crate::typer) fn type_expression_expected_inner(
        &mut self,
        tree: TreeId<Untyped>,
        context: ExpressionContext,
        expected: TypeId,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
        new_mappings: &mut Vec<(SourceId, TreeId<Untyped>)>,
    ) -> Result<TreeId<Typed>, TyperError> {
        self.type_expression_expected_with_poly_binder(
            tree,
            context,
            expected,
            None,
            info_journal,
            new_mappings,
        )
    }

    pub(in crate::typer) fn type_expression_expected_with_poly_binder(
        &mut self,
        tree: TreeId<Untyped>,
        context: ExpressionContext,
        expected: TypeId,
        poly_binder: Option<TypeId>,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
        new_mappings: &mut Vec<(SourceId, TreeId<Untyped>)>,
    ) -> Result<TreeId<Typed>, TyperError> {
        if self.requires_context_abstraction(tree, expected)
            && self.typed_index.get(self.source, tree).is_none()
        {
            return self.synthesize_context_lambda(
                tree,
                expected,
                context,
                poly_binder,
                info_journal,
                new_mappings,
            );
        }
        let mut typed = match self.arena.try_get(tree).map(|node| &node.kind) {
            Some(TreeKind::Block(block))
                if !block.stats.is_empty() && self.is_function_literal_value(block.expr) =>
            {
                if let Some(typed) = self.typed_index.get(self.source, tree) {
                    self.validate_value_expression(tree, typed)?;
                    self.validate_cached_parent_argument_receiver_access(tree, typed)?;
                    typed
                } else {
                    self.type_block_expression_expected(
                        tree,
                        block.clone(),
                        self.arena.get(tree).position,
                        context,
                        expected,
                        poly_binder,
                        info_journal,
                        new_mappings,
                    )?
                }
            }
            Some(TreeKind::Block(block)) if block.stats.is_empty() => {
                if let Some(typed) = self.typed_index.get(self.source, tree) {
                    self.validate_value_expression(tree, typed)?;
                    self.validate_cached_parent_argument_receiver_access(tree, typed)?;
                    typed
                } else {
                    // At an expression root, retain the source block node while
                    // forwarding its expected type to the final expression.
                    // Value contexts such as application arguments keep Scala's
                    // transparent wrapper behavior below.
                    let expr = self.type_value_expression_expected_with_poly_binder(
                        block.expr,
                        context,
                        expected,
                        poly_binder,
                        info_journal,
                        new_mappings,
                    )?;
                    let ty = self.typed_arena.get(expr).ty;
                    let typed = TypedAstBuilder::new(&mut self.typed_arena, &self.store.types)
                        .block(Vec::new(), expr, ty, self.arena.get(tree).position);
                    self.typed_index
                        .insert(self.source, tree, typed)
                        .map_err(|error| TyperError::ConflictingTypedExpression {
                            source: error.source,
                            tree_index: error.untyped.index(),
                            existing: error.existing.index(),
                            attempted: error.attempted.index(),
                        })?;
                    new_mappings.push((self.source, tree));
                    typed
                }
            }
            _ => self.type_value_expression_expected_with_poly_binder(
                tree,
                context,
                expected,
                poly_binder,
                info_journal,
                new_mappings,
            )?,
        };
        if let Some(binder) = poly_binder
            && self.type_contains_param_ref(expected, binder)?
        {
            // The polymorphic application will instantiate this expectation
            // after argument typing has supplied its inference constraints.
            return Ok(typed);
        }
        let expression_type = self.typed_arena.get(typed).ty;
        let mut actual =
            self.adapt_expression_type_to_expected(expression_type, expected, info_journal)?;
        for (binder, parameters) in self.active_local_type_binders.iter().rev() {
            if !self.type_contains_param_ref(expected, *binder)? {
                continue;
            }
            let substitutions = parameters
                .iter()
                .enumerate()
                .map(|(index, symbol)| {
                    (
                        *symbol,
                        self.store.types.alloc(Type::ParamRef {
                            binder: *binder,
                            index: index as u32,
                        }),
                    )
                })
                .collect::<Vec<_>>();
            actual = dotty_core::types::substitute_type_symbols(self.store, actual, &substitutions)
                .map_err(|error| TyperError::TypeRebinding {
                    source: self.source,
                    tree_index: tree.index(),
                    error,
                })?;
        }
        let mut unit_adapted = false;
        // Scala adapts a value expression to Unit at an expected-Unit
        // expression boundary by evaluating it as a statement and returning
        // `()`. Keep the value-producing tree intact as the block's stat so
        // its selected symbols, source identity, and evaluation are retained.
        // This is deliberately not part of type conformance: no other
        // expected type (and no general subtype relation) is relaxed here.
        if expected == self.definitions.unit
            && actual != self.definitions.unit
            && actual != self.definitions.nothing_type
        {
            let unit_result = TypedAstBuilder::new(&mut self.typed_arena, &self.store.types)
                .literal(Constant::Unit, self.definitions.unit, None);
            let adapted = TypedAstBuilder::new(&mut self.typed_arena, &self.store.types).block(
                vec![typed],
                unit_result,
                self.definitions.unit,
                self.arena.get(tree).position,
            );
            typed = adapted;
            actual = self.definitions.unit;
            unit_adapted = true;
        }
        let mut completed_relation_types = std::collections::HashSet::new();
        self.complete_relation_type(actual, info_journal, &mut completed_relation_types, 0)?;
        self.complete_relation_type(expected, info_journal, &mut completed_relation_types, 0)?;
        match self.conforms(actual, expected) {
            Ok(true) => {
                // Publish the expected-context replacement only after the
                // final conformance check succeeds. This keeps a rare late
                // relation failure from leaving a stale typed-index entry.
                if unit_adapted && self.typed_index.get(self.source, tree).is_some() {
                    self.typed_index.remove(self.source, tree);
                    self.typed_index
                        .insert(self.source, tree, typed)
                        .map_err(|error| TyperError::ConflictingTypedExpression {
                            source: error.source,
                            tree_index: error.untyped.index(),
                            existing: error.existing.index(),
                            attempted: error.attempted.index(),
                        })?;
                }
                Ok(typed)
            }
            Ok(false) => self
                .try_implicit_conversion(tree, typed, actual, expected, context, info_journal)?
                .ok_or_else(|| {
                    TyperError::expected_type_mismatch(
                        self.store,
                        self.source,
                        tree.index(),
                        actual,
                        expected,
                    )
                }),
            Err(error) => Err(TyperError::ExpectedExpressionConformanceUnsupported {
                source: self.source,
                tree_index: tree.index(),
                actual,
                expected,
                error: Box::new(error),
                types: Box::new(crate::TypeComparisonTypes::capture(
                    self.store, actual, expected,
                )),
            }),
        }
    }

    pub(in crate::typer) fn type_value_expression_expected_inner(
        &mut self,
        tree: TreeId<Untyped>,
        context: ExpressionContext,
        expected: TypeId,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
        new_mappings: &mut Vec<(SourceId, TreeId<Untyped>)>,
    ) -> Result<TreeId<Typed>, TyperError> {
        self.type_value_expression_expected_with_poly_binder(
            tree,
            context,
            expected,
            None,
            info_journal,
            new_mappings,
        )
    }

    pub(in crate::typer) fn type_value_expression_expected_with_poly_binder(
        &mut self,
        tree: TreeId<Untyped>,
        context: ExpressionContext,
        expected: TypeId,
        poly_binder: Option<TypeId>,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
        new_mappings: &mut Vec<(SourceId, TreeId<Untyped>)>,
    ) -> Result<TreeId<Typed>, TyperError> {
        if let Some(typed) = self.typed_index.get(self.source, tree) {
            self.validate_value_expression(tree, typed)?;
            self.validate_cached_parent_argument_receiver_access(tree, typed)?;
            return Ok(typed);
        }
        if self.requires_context_abstraction(tree, expected) {
            return self.synthesize_context_lambda(
                tree,
                expected,
                context,
                poly_binder,
                info_journal,
                new_mappings,
            );
        }
        let node = self
            .arena
            .try_get(tree)
            .cloned()
            .ok_or(TyperError::TreeOutsideArena {
                source: self.source,
                tree_index: tree.index(),
            })?;
        let typed = match node.kind {
            TreeKind::PhaseSpecific(UntypedNode::Function(function)) => {
                // Keep both Function1 components available even when the
                // lambda's input is explicitly annotated: the output may
                // still be needed to type a nested function literal.
                let kind = self.literal_function_kind(&function);
                let expected_function1 = self.function1_parts(expected, tree.index(), kind)?;
                let expected_function1 = if let Some((input, output)) = expected_function1 {
                    let output_contains_poly_parameter = match poly_binder {
                        Some(binder) => self.type_contains_param_ref(output, binder)?,
                        None => false,
                    };
                    let output_is_nested_function1 = self
                        .ordinary_function1_parts(output, tree.index())?
                        .is_some();
                    if output_contains_poly_parameter && !output_is_nested_function1 {
                        // Preserve the expected input for parameter inference,
                        // but let a polymorphic output be inferred from the
                        // lambda body before checking it against the binder.
                        Some((input, None))
                    } else {
                        // A nested Function1 still receives its own expected
                        // type; its output is filtered at that lambda boundary.
                        Some((input, Some(output)))
                    }
                } else {
                    None
                };
                self.type_function_literal(
                    tree,
                    function,
                    FunctionLiteralTypingContext {
                        context,
                        expected_function1,
                        poly_binder,
                    },
                    info_journal,
                    new_mappings,
                )?
            }
            TreeKind::PhaseSpecific(UntypedNode::Parens(parens)) => self
                .type_value_expression_expected_with_poly_binder(
                    parens.inner,
                    context,
                    expected,
                    poly_binder,
                    info_journal,
                    new_mappings,
                )?,
            TreeKind::Block(block)
                if !block.stats.is_empty() && self.is_function_literal_value(block.expr) =>
            {
                return self.type_expression_expected_with_poly_binder(
                    tree,
                    context,
                    expected,
                    poly_binder,
                    info_journal,
                    new_mappings,
                );
            }
            TreeKind::Block(block) if block.stats.is_empty() => self
                .type_value_expression_expected_with_poly_binder(
                    block.expr,
                    context,
                    expected,
                    poly_binder,
                    info_journal,
                    new_mappings,
                )?,
            TreeKind::Ident(_) | TreeKind::Select(_) | TreeKind::Apply(_) => {
                let saved = self.value_expectation.replace((tree, expected));
                let result =
                    self.type_value_expression_inner(tree, context, info_journal, new_mappings);
                self.value_expectation = saved;
                return result;
            }
            _ => {
                return self.type_value_expression_inner(tree, context, info_journal, new_mappings);
            }
        };
        self.validate_value_expression(tree, typed)?;
        self.typed_index
            .insert(self.source, tree, typed)
            .map_err(|error| TyperError::ConflictingTypedExpression {
                source: error.source,
                tree_index: error.untyped.index(),
                existing: error.existing.index(),
                attempted: error.attempted.index(),
            })?;
        new_mappings.push((self.source, tree));
        Ok(typed)
    }

    fn requires_context_abstraction(&self, tree: TreeId<Untyped>, expected: TypeId) -> bool {
        self.is_applied_context_function(expected) && !self.is_function_literal_value(tree)
    }

    pub(in crate::typer) fn is_function_literal_value(&self, tree: TreeId<Untyped>) -> bool {
        match self.arena.try_get(tree).map(|node| &node.kind) {
            Some(TreeKind::PhaseSpecific(UntypedNode::Function(_))) => true,
            Some(TreeKind::PhaseSpecific(UntypedNode::Parens(parens))) => {
                self.is_function_literal_value(parens.inner)
            }
            Some(TreeKind::Block(block)) => self.is_function_literal_value(block.expr),
            _ => false,
        }
    }

    /// Preserves an exact constant only when the expected type contains a
    /// singleton alternative that needs the literal's identity. Ordinary
    /// expectations continue through normal expression widening.
    pub(in crate::typer) fn adapt_expression_type_to_expected(
        &mut self,
        expression_type: TypeId,
        expected: TypeId,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
    ) -> Result<TypeId, TyperError> {
        if matches!(
            self.store.types.try_get(expression_type),
            Some(Type::Constant(_))
        ) && self.expected_type_contains_constant(expected, 0)?
        {
            Ok(expression_type)
        } else {
            self.widen_expression_type_journaled(expression_type, info_journal, 0)
        }
    }

    /// Selects between an expression's exact and already computed widened
    /// types without performing additional semantic mutations.
    pub(in crate::typer) fn adapt_pre_widened_expression_type_to_expected(
        &mut self,
        expression_type: TypeId,
        widened_type: TypeId,
        expected: TypeId,
    ) -> Result<TypeId, TyperError> {
        if matches!(
            self.store.types.try_get(expression_type),
            Some(Type::Constant(_))
        ) && self.expected_type_contains_constant(expected, 0)?
        {
            Ok(expression_type)
        } else {
            Ok(widened_type)
        }
    }

    fn expected_type_contains_constant(
        &mut self,
        expected: TypeId,
        depth: usize,
    ) -> Result<bool, TyperError> {
        self.expected_type_contains_constant_inner(expected, depth, &mut HashSet::new())
    }

    fn expected_type_contains_constant_inner(
        &mut self,
        expected: TypeId,
        depth: usize,
        absent: &mut HashSet<(TypeId, usize)>,
    ) -> Result<bool, TyperError> {
        if depth >= crate::types::MAX_TYPE_NORMALIZATION_DEPTH {
            return Err(TyperError::TypeNormalization(
                crate::types::TypeNormalizeError::TooDeep,
            ));
        }
        // Memoize only completed negative searches. Include the depth so a
        // shallower visit cannot hide an error on a deeper reuse of that node.
        // Shared union DAGs otherwise expand into exponentially many visits.
        let key = (expected, depth);
        if absent.contains(&key) {
            return Ok(false);
        }
        let expected = crate::types::TypeNormalizer::new(self.store)
            .normalize_for_lookup(expected)
            .map_err(TyperError::TypeNormalization)?;
        let Some(node) = self.store.types.try_get(expected).cloned() else {
            return Err(TyperError::TypeNormalization(
                if self.store.types.contains(expected) {
                    crate::types::TypeNormalizeError::UnfilledType { ty: expected }
                } else {
                    crate::types::TypeNormalizeError::InvalidType { ty: expected }
                },
            ));
        };
        let Type::Or { left, right } = node else {
            // Simple expectations need no memo table allocation.
            return Ok(matches!(node, Type::Constant(_)));
        };
        let found = self.expected_type_contains_constant_inner(left, depth + 1, absent)?
            || self.expected_type_contains_constant_inner(right, depth + 1, absent)?;
        if !found {
            absent.insert(key);
        }
        Ok(found)
    }

    pub(in crate::typer) fn retain_member_type(&mut self, reference: TypeId, ty: TypeId) {
        let Some(Type::TermRef {
            target: TermRefTarget::Symbol(member),
            ..
        }) = self.store.types.try_get(reference)
        else {
            return;
        };
        if !self.store.symbols.contains(*member)
            || !matches!(
                self.store.symbols.get(*member).kind,
                SymbolKind::Method | SymbolKind::Field
            )
        {
            return;
        }
        let SymbolInfo::Complete(declaration) = *self.store.symbols.info(*member) else {
            return;
        };
        self.type_index.member_types.insert(
            reference,
            dotty_core::MemberReferenceType {
                member: *member,
                declaration,
                ty,
            },
        );
    }

    pub(in crate::typer) fn widen_expression_type_journaled(
        &mut self,
        ty: TypeId,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
        depth: usize,
    ) -> Result<TypeId, TyperError> {
        // Substitution can allocate a fresh Poly binder. Reuse this exact
        // reference's committed projection so later widening cannot invalidate
        // MethodInstantiation evidence bound to the earlier result.
        if depth < crate::types::MAX_TYPE_NORMALIZATION_DEPTH
            && let Some(view) = self.type_index.member_type(ty)
            && self.store.symbols.contains(view.member)
            && self.store.symbols.info(view.member) == &SymbolInfo::Complete(view.declaration)
            && self.store.types.try_get(view.ty).is_some()
        {
            return Ok(view.ty);
        }
        let result = self.widen_expression_type_inner(ty, info_journal, depth)?;
        self.retain_member_type(ty, result);
        Ok(result)
    }

    pub(in crate::typer) fn widen_expression_type_inner(
        &mut self,
        ty: TypeId,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
        depth: usize,
    ) -> Result<TypeId, TyperError> {
        if depth >= crate::types::MAX_TYPE_NORMALIZATION_DEPTH {
            return Err(TyperError::TypeNormalization(
                crate::types::TypeNormalizeError::TooDeep,
            ));
        }
        let Some(expression_type) = self.store.types.try_get(ty).cloned() else {
            return Err(TyperError::TypeNormalization(
                if self.store.types.contains(ty) {
                    crate::types::TypeNormalizeError::UnfilledType { ty }
                } else {
                    crate::types::TypeNormalizeError::InvalidType { ty }
                },
            ));
        };
        match expression_type {
            Type::Constant(value) => self
                .constant_underlying_type(&value)
                .map_err(|error| TyperError::StringTypeResolution { error })?
                .ok_or(TyperError::ExpressionTypeCannotBeWidened { ty }),
            Type::TermRef { prefix, target } => {
                let TermRefTarget::Symbol(symbol) = target else {
                    return Err(TyperError::ExpressionTypeCannotBeWidened { ty });
                };
                if !self.store.symbols.contains(symbol) {
                    return Err(TyperError::UnknownSymbol { symbol });
                }
                let kind = self.store.symbols.get(symbol).kind;
                if kind == SymbolKind::Object {
                    let module_class = self.module_class_of_object(symbol)?;
                    let module_prefix = if prefix == self.definitions.no_prefix {
                        self.type_symbol_prefix(module_class)
                    } else {
                        prefix
                    };
                    return Ok(self.store.types.alloc(Type::TypeRef {
                        prefix: module_prefix,
                        target: TypeRefTarget::Symbol(module_class),
                    }));
                }
                // Canonical AnyRef identity members deliberately do not live
                // in ordinary class member scopes. Preserve the verified
                // selection through application widening instead of looking
                // the compiler-owned symbol up a second time.
                if self.is_any_ref_identity_symbol(symbol) {
                    let receiver =
                        self.widen_expression_type_journaled(prefix, info_journal, depth + 1)?;
                    let receiver = self.this_type_receiver_view(receiver)?;
                    let name = self.store.symbols.get(symbol).name;
                    if self.any_ref_identity_symbol_for_receiver(receiver, name)? == Some(symbol)
                        && !self.source_declares_member_in_source_hierarchy(
                            receiver,
                            name,
                            info_journal,
                        )?
                    {
                        return self.completed_expression_symbol_info(symbol, info_journal);
                    }
                    return Err(TyperError::TermReferencePrefixMismatch {
                        symbol,
                        prefix: receiver,
                    });
                }
                if !matches!(
                    kind,
                    SymbolKind::Field
                        | SymbolKind::Value
                        | SymbolKind::Variable
                        | SymbolKind::Parameter
                        | SymbolKind::Local
                        | SymbolKind::Method
                ) {
                    return Err(TyperError::TermReferenceCannotBeWidened { symbol, kind });
                }
                // TASTy represents a parameterless method with ExprType. Retain
                // the selected TermRef in the tree and widen it to the result
                // after substituting the receiver's type arguments.
                let parameterless_method = kind == SymbolKind::Method
                    && matches!(
                        self.store.symbols.get(symbol).origin,
                        dotty_core::SymbolOrigin::Tasty(_)
                    );
                if prefix == self.definitions.no_prefix {
                    let info = self.completed_expression_symbol_info(symbol, info_journal)?;
                    if (kind == SymbolKind::Parameter || parameterless_method)
                        && let Some(Type::ByName { result }) = self.store.types.try_get(info)
                    {
                        return Ok(*result);
                    }
                    if self.store.export_target(symbol) == Some(info) {
                        return self.widen_expression_type_journaled(info, info_journal, depth + 1);
                    }
                    Ok(info)
                } else {
                    let super_type = match self.store.types.try_get(prefix) {
                        Some(Type::SuperType { super_type, .. }) => Some(*super_type),
                        _ => None,
                    };
                    if let Some(super_type) = super_type {
                        let name = self.store.symbols.get(symbol).name;
                        let candidates = self
                            .lookup_members_journaled(super_type, name, info_journal)
                            .map_err(|error| TyperError::MemberLookup(Box::new(error)))?;
                        let candidate = candidates
                            .into_iter()
                            .find(|candidate| candidate.symbol == symbol)
                            .ok_or(TyperError::TermReferencePrefixMismatch {
                                symbol,
                                prefix: super_type,
                            })?;
                        return self.member_type_on_journaled(&candidate, info_journal);
                    }
                    let receiver =
                        self.widen_expression_type_journaled(prefix, info_journal, depth + 1)?;
                    let receiver = self.this_type_receiver_view(receiver)?;
                    // Hidden copy getters use the declaring-class view of their copy method.
                    let lookup_symbol = self
                        .store
                        .default_getter_origin(symbol)
                        .filter(|(method, _)| self.generated_case_class_for_copy(*method).is_some())
                        .map_or(symbol, |(method, _)| method);
                    let name = self.store.symbols.get(lookup_symbol).name;
                    let candidates = self
                        .lookup_members_journaled(receiver, name, info_journal)
                        .map_err(|error| TyperError::MemberLookup(Box::new(error)))?;
                    let candidate = match candidates
                        .into_iter()
                        .find(|candidate| candidate.symbol == lookup_symbol)
                    {
                        Some(candidate) => candidate,
                        None => self
                            .lookup_overload_members_journaled(receiver, name, info_journal)
                            .map_err(|error| TyperError::MemberLookup(Box::new(error)))?
                            .into_iter()
                            .find(|candidate| candidate.symbol == lookup_symbol)
                            .ok_or(TyperError::TermReferencePrefixMismatch {
                                symbol,
                                prefix: receiver,
                            })?,
                    };
                    let candidate = crate::MemberCandidate {
                        symbol,
                        ..candidate
                    };
                    let member_type = self.member_type_on_journaled(&candidate, info_journal)?;
                    let member_type =
                        if matches!(self.store.types.try_get(prefix), Some(Type::TermRef { .. }))
                            && matches!(
                                self.store.symbols.get(candidate.declaring_class).kind,
                                SymbolKind::Class | SymbolKind::Trait
                            )
                            && self.source_tree_for_symbol(symbol).is_some()
                            && self.is_stable_selection_prefix(prefix)?
                        {
                            dotty_core::types::substitute_this_type(
                                self.store,
                                member_type,
                                candidate.declaring_class,
                                prefix,
                            )
                            .map_err(|error| {
                                TyperError::MemberPrefixRebinding {
                                    symbol,
                                    prefix,
                                    error,
                                }
                            })?
                        } else {
                            member_type
                        };
                    if (parameterless_method
                        || self.definitions.any_hash_code_symbol(self.store) == Some(symbol))
                        && let Some(Type::ByName { result }) = self.store.types.try_get(member_type)
                    {
                        return Ok(*result);
                    }
                    // A stable exported value has the singleton result of its delegate.
                    if self.store.export_target(symbol) == Some(member_type) {
                        return self.widen_expression_type_journaled(
                            member_type,
                            info_journal,
                            depth + 1,
                        );
                    }
                    Ok(member_type)
                }
            }
            Type::NoType | Type::NoPrefix | Type::Error(_) => {
                Err(TyperError::ExpressionTypeCannotBeWidened { ty })
            }
            Type::Repeated { .. } => Err(TyperError::ExpressionTypeCannotBeWidened { ty }),
            _ => Ok(ty),
        }
    }

    pub(in crate::typer) fn reify_type_argument(
        &mut self,
        source_tree: TreeId<Untyped>,
        ty: TypeId,
        new_mappings: &mut Vec<(SourceId, TreeId<Untyped>)>,
    ) -> Result<TreeId<Typed>, TyperError> {
        if let Some(typed) = self.typed_index.get(self.source, source_tree) {
            return Ok(typed);
        }
        let Some(source_node) = self.arena.try_get(source_tree) else {
            return Err(TyperError::TreeOutsideArena {
                source: self.source,
                tree_index: source_tree.index(),
            });
        };
        let supported = self.reifiable_argument_syntax(source_tree, ty);
        if !supported {
            return Err(TyperError::TypeArgumentTreeCannotBeReified {
                source: self.source,
                tree_index: source_tree.index(),
                tree_kind: tree_kind_name(&source_node.kind),
            });
        }
        let typed = TypedAstBuilder::new(&mut self.typed_arena, &self.store.types)
            .type_tree(ty, source_node.position);
        self.typed_index
            .insert(self.source, source_tree, typed)
            .map_err(|error| TyperError::ConflictingTypedExpression {
                source: error.source,
                tree_index: error.untyped.index(),
                existing: error.existing.index(),
                attempted: error.attempted.index(),
            })?;
        new_mappings.push((self.source, source_tree));
        Ok(typed)
    }

    // The argument has already been projected and checked against its bounds.
    // Preserve one exact source/typed root, as for named and applied arguments.
    // Strip only parentheses; other unsupported syntax cannot enter through a
    // wrapper. The existing normalization budget also bounds malformed cycles.
    fn reifiable_argument_syntax(&self, mut tree: TreeId<Untyped>, ty: TypeId) -> bool {
        for _ in 0..crate::types::MAX_TYPE_NORMALIZATION_DEPTH {
            let Some(node) = self.arena.try_get(tree) else {
                return false;
            };
            match &node.kind {
                TreeKind::PhaseSpecific(UntypedNode::Parens(parens)) => tree = parens.inner,
                TreeKind::PhaseSpecific(UntypedNode::InfixOp(infix)) => {
                    return infix.op.is_type()
                        && matches!(
                            (
                                self.store.names.try_resolve(infix.op.text()),
                                self.store.types.try_get(ty)
                            ),
                            (Some("|"), Some(Type::Or { .. }))
                                | (Some("&"), Some(Type::And { .. }))
                        );
                }
                TreeKind::PhaseSpecific(
                    UntypedNode::Function(_)
                    | UntypedNode::FunctionWithMods(_)
                    | UntypedNode::Tuple(_),
                ) => {
                    // The type projector has already authenticated syntax, family,
                    // arity and argument order. Reify only that exact cached root;
                    // neither resolve a constructor again nor treat a lambda as a type.
                    return self.type_index.type_at(self.source, tree) == Some(ty)
                        && matches!(self.store.types.try_get(ty), Some(Type::Applied { .. }));
                }
                TreeKind::Ident(ident) => return ident.name.is_type(),
                TreeKind::Select(selection) => return selection.name.is_type(),
                TreeKind::AppliedTypeTree(_) | TreeKind::SingletonTypeTree(_) => return true,
                _ => return false,
            }
        }
        false
    }

    pub(in crate::typer) fn reify_type_ascription_tree(
        &mut self,
        source_tree: TreeId<Untyped>,
        ty: TypeId,
        new_mappings: &mut Vec<(SourceId, TreeId<Untyped>)>,
    ) -> Result<TreeId<Typed>, TyperError> {
        if let Some(typed) = self.typed_index.get(self.source, source_tree) {
            let node = self.typed_arena.get(typed);
            if matches!(node.kind, TreeKind::TypeTree(_)) && node.ty == ty {
                return Ok(typed);
            }
            let source_node = self.arena.try_get(source_tree);
            return Err(TyperError::TypeAscriptionTreeCannotBeReified {
                source: self.source,
                tree_index: source_tree.index(),
                tree_kind: source_node.map_or("tree outside source arena", |node| {
                    tree_kind_name(&node.kind)
                }),
            });
        }
        let Some(source_node) = self.arena.try_get(source_tree) else {
            return Err(TyperError::TreeOutsideArena {
                source: self.source,
                tree_index: source_tree.index(),
            });
        };
        let supported = match &source_node.kind {
            TreeKind::Ident(ident) => ident.name.is_type(),
            TreeKind::Select(selection) => selection.name.is_type(),
            TreeKind::AppliedTypeTree(_) | TreeKind::ByNameTypeTree(_) => true,
            TreeKind::PhaseSpecific(UntypedNode::Parens(_)) => true,
            _ => false,
        };
        if !supported {
            return Err(TyperError::TypeAscriptionTreeCannotBeReified {
                source: self.source,
                tree_index: source_tree.index(),
                tree_kind: tree_kind_name(&source_node.kind),
            });
        }
        let typed = TypedAstBuilder::new(&mut self.typed_arena, &self.store.types)
            .type_tree(ty, source_node.position);
        self.typed_index
            .insert(self.source, source_tree, typed)
            .map_err(|error| TyperError::ConflictingTypedExpression {
                source: error.source,
                tree_index: error.untyped.index(),
                existing: error.existing.index(),
                attempted: error.attempted.index(),
            })?;
        new_mappings.push((self.source, source_tree));
        Ok(typed)
    }
    pub(in crate::typer) fn type_ascription_expression(
        &mut self,
        _tree: TreeId<Untyped>,
        ascription: dotty_core::ast::TypedExpr<Untyped>,
        position: Option<SourceSpan>,
        context: ExpressionContext,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
        new_mappings: &mut Vec<(SourceId, TreeId<Untyped>)>,
    ) -> Result<TreeId<Typed>, TyperError> {
        let type_context = self.expression_type_context(context)?;
        let expected =
            self.type_of_tpt_inner_journaled(ascription.tpt, type_context, info_journal)?;
        let expr = self.type_expression_expected_inner(
            ascription.expr,
            context,
            expected,
            info_journal,
            new_mappings,
        )?;
        let tpt = self.reify_type_ascription_tree(ascription.tpt, expected, new_mappings)?;
        Ok(
            TypedAstBuilder::new(&mut self.typed_arena, &self.store.types)
                .typed_expr(expr, tpt, expected, position),
        )
    }
}
