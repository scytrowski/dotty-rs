//! Explicit type arguments shared by checked overload resolution and prefix inspection.
use super::*;

/// One accessible method after checking a written leading type application.
/// IDs belong to this driver's semantic session. This is provisional data:
/// no overload has been selected and no source callee or value application is
/// committed. Copy semantic types before releasing the driver/store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExplicitTypeApplicationCandidate {
    /// Original method declaration, preserving lookup order and ownership.
    pub method: SymbolId,
    /// Original callable after receiver adaptation, before method substitution.
    pub receiver_type: TypeId,
    /// Shared written semantic arguments in source order; for an accepted candidate
    /// this is also its leading binder order.
    pub arguments: std::sync::Arc<[TypeId]>,
    /// Substituted callable, or a definite candidate-local rejection. Unsupported
    /// bounds/relations fail the whole inspection rather than discarding a
    /// potentially competing candidate.
    pub callable: Result<TypeId, OverloadRejection>,
}

impl SourceTyper<'_> {
    /// Prepares accessible candidates of an original `TypeApply` in this driver's
    /// source and lexical context, without reading any value operands. Supports
    /// bare methods and stable selected receivers, including receiver-adapted
    /// generic source methods. Arguments are resolved once, then checked against
    /// each leading Poly binder, including arity and substituted bounds.
    ///
    /// An empty result means lookup found no accessible ordinary methods; it does
    /// not substitute compiler intrinsics or extension lookup. The result
    /// preserves lookup order and definite typed rejections. Applicable inherited
    /// members hidden by an applicable override are removed using the existing
    /// owner/type checks; a rejected candidate cannot hide an applicable method.
    /// It never
    /// chooses an overload or records a checked mapping for the function/type
    /// application. Successful inspection can retain semantic allocations and
    /// checked receiver expressions in this session. Failures restore typed and
    /// semantic state using the ordinary expression transaction. Use a disposable
    /// inspection driver when the enclosing body is incomplete. Wrong trees or
    /// unsupported function shapes return `UnsupportedExpression`; invalid tree
    /// IDs return `TreeOutsideArena`. All trees, contexts and IDs must belong to
    /// this session; foreign same-slot arena IDs cannot be authenticated.
    pub fn explicit_type_application_candidates(
        &mut self,
        application: TreeId<Untyped>,
        context: ExpressionContext,
    ) -> Result<Vec<ExplicitTypeApplicationCandidate>, TyperError> {
        let scope = self.enclosing_method_type_scope(context)?;
        if let Some(scope) = scope {
            self.active_local_type_scopes.push(scope);
        }
        let result = self.run_expression_transaction(|typer, journal, mappings| {
            let (app, _) = typer.explicit_syntax(application)?;
            let methods = typer.explicit_methods(app.function, context, journal, mappings)?;
            typer.prepare_explicit_candidates(application, &app, &methods, context, journal)
        });
        if scope.is_some() {
            self.active_local_type_scopes.pop();
        }
        result
    }

    fn explicit_syntax(
        &self,
        tree: TreeId<Untyped>,
    ) -> Result<(dotty_core::ast::TypeApply<Untyped>, Option<SourceSpan>), TyperError> {
        let node = self
            .arena
            .try_get(tree)
            .ok_or(TyperError::TreeOutsideArena {
                source: self.source,
                tree_index: tree.index(),
            })?;
        match &node.kind {
            TreeKind::TypeApply(app) => Ok((app.clone(), node.position)),
            _ => Err(self.unsupported_explicit_candidates(tree)),
        }
    }
    fn unsupported_explicit_candidates(&self, tree: TreeId<Untyped>) -> TyperError {
        TyperError::UnsupportedExpression {
            source: self.source,
            tree_index: tree.index(),
            expression_kind: "explicit type application outside bare/stable method references",
        }
    }
    fn explicit_methods(
        &mut self,
        tree: TreeId<Untyped>,
        context: ExpressionContext,
        journal: &mut Vec<(SymbolId, SymbolInfo)>,
        mappings: &mut Vec<(SourceId, TreeId<Untyped>)>,
    ) -> Result<Vec<ApplicationCandidate>, TyperError> {
        let node = self
            .arena
            .try_get(tree)
            .cloned()
            .ok_or(TyperError::TreeOutsideArena {
                source: self.source,
                tree_index: tree.index(),
            })?;
        let candidates = match node.kind {
            TreeKind::Ident(ident) => {
                let symbols = match self.expression_term_candidates_with_inherited(
                    ident.name,
                    context,
                    tree.index(),
                    node.position,
                    journal,
                ) {
                    Ok(symbols) => symbols,
                    // Intrinsics such as summon are handled by the ordinary
                    // single-callee path, outside ordinary lexical buckets.
                    Err(TyperError::TermNameNotFound { .. }) => Vec::new(),
                    Err(error) => return Err(error),
                };
                let mut candidates = Vec::new();
                for symbol in symbols {
                    if self.store.symbols.get(symbol).owner.is_some_and(|owner| {
                        matches!(
                            self.store.symbols.get(owner).kind,
                            SymbolKind::Class | SymbolKind::Trait | SymbolKind::ModuleClass
                        )
                    }) && !self.is_member_accessible_at(symbol, tree, context)?
                    {
                        continue;
                    }
                    let callable = self.completed_expression_symbol_info(symbol, journal)?;
                    candidates.push(ApplicationCandidate {
                        symbol,
                        callable,
                        member: None,
                        rejection: None,
                        instantiation: None,
                    });
                }
                candidates
            }
            TreeKind::Select(selection) if selection.name.is_term() => {
                let qualifier = self.type_selection_qualifier(
                    selection.qualifier,
                    context,
                    tree.index(),
                    node.position,
                    journal,
                    mappings,
                )?;
                let receiver = self.typed_arena.get(qualifier).ty;
                let java_class = self.is_java_class_qualifier(qualifier);
                if !java_class {
                    self.require_stable_application_selection_prefix(
                        qualifier,
                        receiver,
                        tree.index(),
                    )?;
                }
                let widened = self.widen_expression_type_journaled(receiver, journal, 0)?;
                let view = self.this_type_receiver_view(widened)?;
                let members = self
                    .lookup_overload_members_journaled(view, selection.name, journal)
                    .map_err(|e| TyperError::MemberLookup(Box::new(e)))?;
                let mut candidates = Vec::new();
                for member in members {
                    if java_class
                        && !self
                            .store
                            .symbols
                            .get(member.symbol)
                            .flags
                            .contains(SymbolFlags::STATIC)
                    {
                        continue;
                    }
                    if !self.is_selected_member_accessible(
                        member.symbol,
                        member.declaring_class,
                        context,
                        tree.index(),
                    )? {
                        continue;
                    }
                    let callable = self.member_type_on_journaled(&member, journal)?;
                    candidates.push(ApplicationCandidate {
                        symbol: member.symbol,
                        callable,
                        member: Some(member),
                        rejection: None,
                        instantiation: None,
                    });
                }
                candidates
            }
            _ => return Err(self.unsupported_explicit_candidates(tree)),
        };
        Ok(candidates)
    }
    fn prepare_explicit_candidates(
        &mut self,
        tree: TreeId<Untyped>,
        app: &dotty_core::ast::TypeApply<Untyped>,
        candidates: &[ApplicationCandidate],
        context: ExpressionContext,
        journal: &mut Vec<(SymbolId, SymbolInfo)>,
    ) -> Result<Vec<ExplicitTypeApplicationCandidate>, TyperError> {
        if candidates
            .iter()
            .any(|c| self.store.symbols.get(c.symbol).kind != SymbolKind::Method)
        {
            return Err(TyperError::MixedApplicationCandidateKinds {
                source: self.source,
                tree_index: tree.index(),
                candidates: candidates.iter().map(|c| c.symbol).collect(),
            });
        }
        let arguments: std::sync::Arc<[TypeId]> = app
            .args
            .iter()
            .map(|&a| self.type_of_tpt_inner_journaled(a, context.lexical, journal))
            .collect::<Result<Vec<_>, _>>()?
            .into();
        let mut result = Vec::with_capacity(candidates.len());
        for candidate in candidates {
            let callable = match self.store.types.try_get(candidate.callable).cloned() {
                Some(Type::Poly(poly)) if poly.params.len() == arguments.len() => {
                    let instantiated = dotty_core::types::instantiate_poly(
                        self.store,
                        candidate.callable,
                        &arguments,
                    )
                    .map_err(TyperError::PolyInstantiation)?;
                    let mut failure = None;
                    for (parameter_index, (&argument, &bounds)) in
                        arguments.iter().zip(&instantiated.bounds).enumerate()
                    {
                        match self.check_explicit_type_argument_bounds(
                            argument,
                            bounds,
                            parameter_index,
                            tree.index(),
                            journal,
                        ) {
                            Ok(()) => {}
                            Err(TyperError::ExplicitTypeArgumentBoundViolation {
                                side, ..
                            }) => {
                                failure = Some(OverloadRejection::TypeArgumentBoundViolation {
                                    parameter_index,
                                    side,
                                });
                                break;
                            }
                            Err(error) => return Err(error),
                        }
                    }
                    failure.map_or(Ok(instantiated.result), Err)
                }
                Some(Type::Poly(poly)) => Err(OverloadRejection::TypeArgumentArityMismatch {
                    expected: poly.params.len(),
                    actual: arguments.len(),
                }),
                _ => Err(OverloadRejection::NotPolymorphic),
            };
            result.push(ExplicitTypeApplicationCandidate {
                method: candidate.symbol,
                receiver_type: candidate.callable,
                arguments: arguments.clone(),
                callable,
            });
        }
        // Only methods accepting the explicit list may hide inherited methods.
        // A monomorphic child must not erase a generic base after substitution.
        let mut applicable: Vec<_> = candidates
            .iter()
            .zip(&result)
            .filter_map(|(original, prepared)| {
                let callable = prepared.callable.as_ref().ok()?;
                let mut candidate = original.clone();
                candidate.callable = *callable;
                Some(candidate)
            })
            .collect();
        self.remove_overridden_overload_candidates(&mut applicable, tree.index())?;
        let retained: std::collections::HashSet<_> = applicable
            .iter()
            .map(|candidate| candidate.symbol)
            .collect();
        result.retain(|candidate| {
            candidate.callable.is_err() || retained.contains(&candidate.method)
        });
        Ok(result)
    }
}

impl SourceTyper<'_> {
    pub(in crate::typer) fn resolve_explicit_overloaded_application(
        &mut self,
        request: ApplicationRequest<'_>,
        journal: &mut Vec<(SymbolId, SymbolInfo)>,
        mappings: &mut Vec<(SourceId, TreeId<Untyped>)>,
    ) -> Result<Option<ResolvedApplicationFunction>, TyperError> {
        if !matches!(
            self.arena.try_get(request.function_tree).map(|n| &n.kind),
            Some(TreeKind::TypeApply(_))
        ) {
            return Ok(None);
        }
        let (app, position) = self.explicit_syntax(request.function_tree)?;
        if !matches!(
            self.arena.try_get(app.function).map(|n| &n.kind),
            Some(TreeKind::Ident(_) | TreeKind::Select(_))
        ) {
            return Ok(None);
        }
        // A unique function retains the established single-callee path.
        let mut methods =
            self.explicit_methods(app.function, request.context, journal, mappings)?;
        if methods.len() <= 1 {
            return Ok(None);
        }
        if self.has_named_arguments(request.argument_trees) {
            return Err(TyperError::UnsupportedExpression {
                source: self.source,
                tree_index: request.tree_index,
                expression_kind: "named arguments of explicit overloaded methods",
            });
        }
        let prepared = self.prepare_explicit_candidates(
            request.function_tree,
            &app,
            &methods,
            request.context,
            journal,
        )?;
        if prepared.iter().all(|candidate| candidate.callable.is_err()) {
            return Err(TyperError::OverloadApplicationNoApplicable {
                source: self.source,
                tree_index: request.tree_index,
                candidates: prepared
                    .into_iter()
                    .filter_map(|candidate| {
                        candidate
                            .callable
                            .err()
                            .map(|reason| (candidate.method, reason))
                    })
                    .collect(),
            });
        }
        let by_method: std::collections::HashMap<_, _> = prepared
            .iter()
            .map(|candidate| (candidate.method, candidate))
            .collect();
        methods.retain_mut(|method| {
            let Some(candidate) = by_method.get(&method.symbol) else {
                return false;
            };
            match &candidate.callable {
                Ok(callable) => method.callable = *callable,
                Err(reason) => method.rejection = Some(reason.clone()),
            }
            true
        });
        let mut arguments = Vec::with_capacity(request.argument_trees.len());
        for &tree in request.argument_trees {
            let typed =
                self.type_value_expression_inner(tree, request.context, journal, mappings)?;
            let own_type = self.typed_arena.get(typed).ty;
            let widened_type = self.widen_expression_type_journaled(own_type, journal, 0)?;
            arguments.push(TypedArgument {
                typed,
                own_type,
                widened_type,
            });
        }
        let mut completed = std::collections::HashSet::new();
        for argument in &arguments {
            self.complete_relation_type(argument.widened_type, journal, &mut completed, 0)?;
        }
        for method in &methods {
            if let Some(Type::Method(method)) = self.store.types.try_get(method.callable) {
                let types = method.params.iter().map(|p| p.ty).collect::<Vec<_>>();
                for ty in types {
                    self.complete_relation_type(ty, journal, &mut completed, 0)?;
                }
            }
        }
        let winner = self.choose_overload_candidate(
            &mut methods,
            &arguments,
            request.tree_index,
            request.application_kind,
        )?;
        let evidence = prepared.iter().find(|c| c.method == winner.symbol).ok_or(
            TyperError::MalformedOverloadCandidate {
                symbol: winner.symbol,
                callable: winner.callable,
            },
        )?;
        let function_node = self.arena.get(app.function).clone();
        let function = match function_node.kind {
            TreeKind::Ident(ident) => self.type_resolved_identifier_expression(
                winner.symbol,
                ident,
                function_node.position,
                request.context,
                app.function.index(),
                journal,
            )?,
            TreeKind::Select(selection) => {
                let qualifier = self.type_selection_qualifier(
                    selection.qualifier,
                    request.context,
                    app.function.index(),
                    function_node.position,
                    journal,
                    mappings,
                )?;
                let prefix = self.typed_arena.get(qualifier).ty;
                let reference = self.store.types.alloc(Type::TermRef {
                    prefix,
                    target: TermRefTarget::Symbol(winner.symbol),
                });
                TypedAstBuilder::new(&mut self.typed_arena, &self.store.types).select(
                    qualifier,
                    selection.name,
                    selection.backquoted,
                    reference,
                    function_node.position,
                )
            }
            _ => return Err(self.unsupported_explicit_candidates(request.function_tree)),
        };
        self.record_typed_child(app.function, function, mappings)?;
        self.retain_member_type(self.typed_arena.get(function).ty, evidence.receiver_type);
        let mut type_arguments = Vec::with_capacity(app.args.len());
        for (&source, &ty) in app.args.iter().zip(evidence.arguments.iter()) {
            type_arguments.push(self.reify_type_argument(source, ty, mappings)?);
        }
        let callee = TypedAstBuilder::new(&mut self.typed_arena, &self.store.types).type_apply(
            function,
            type_arguments,
            winner.callable,
            position,
        );
        self.record_typed_child(request.function_tree, callee, mappings)?;
        self.typed_index.record_method_instantiation(
            callee,
            dotty_core::MethodInstantiation {
                function,
                binder: evidence.receiver_type,
                arguments: evidence.arguments.as_ref().into(),
                callable: winner.callable,
                origin: dotty_core::TypeArgumentOrigin::Explicit,
            },
        );
        Ok(Some(ResolvedApplicationFunction {
            typed: callee,
            callable: winner.callable,
            arguments,
            argument_trees: None,
        }))
    }
}
