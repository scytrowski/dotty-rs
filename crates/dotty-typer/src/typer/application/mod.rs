//! Method and constructor application, overload resolution, and inference.

use dotty_core::names::Namespace;

use super::expression::SelectedMemberRequest;
use super::*;

pub(super) mod constructors;
pub use constructors::ConstructorCandidate;
mod explicit;
mod inference;
pub use explicit::ExplicitTypeApplicationCandidate;
mod named;
pub(in crate::typer) mod overload;
pub(in crate::typer) use inference::{InferenceLocation, PolyApplicationInference};

#[derive(Clone)]
pub(in crate::typer) struct ApplicationCandidate {
    pub(in crate::typer) symbol: SymbolId,
    pub(in crate::typer) callable: TypeId,
    pub(in crate::typer) member: Option<MemberCandidate>,
    pub(in crate::typer) rejection: Option<OverloadRejection>,
    pub(in crate::typer) instantiation: Option<InferredMethodInstantiation>,
}

#[derive(Clone)]
pub(in crate::typer) struct InferredMethodInstantiation {
    binder: TypeId,
    arguments: Box<[TypeId]>,
    callable: TypeId,
}

impl InferredMethodInstantiation {
    fn with_function(self, function: TreeId<Typed>) -> dotty_core::MethodInstantiation {
        dotty_core::MethodInstantiation {
            function,
            binder: self.binder,
            arguments: self.arguments,
            callable: self.callable,
            origin: dotty_core::TypeArgumentOrigin::Inferred,
        }
    }
}

pub(in crate::typer) struct ResolvedApplicationFunction {
    pub(in crate::typer) typed: TreeId<Typed>,
    pub(in crate::typer) callable: TypeId,
    pub(in crate::typer) arguments: Vec<TypedArgument>,
    pub(in crate::typer) argument_trees: Option<Vec<TreeId<Untyped>>>,
}

pub(in crate::typer) struct ResolvedApplication {
    pub(in crate::typer) tree_index: u32,
    pub(in crate::typer) application_kind: ApplyKind,
    pub(in crate::typer) argument_trees: Vec<TreeId<Untyped>>,
    pub(in crate::typer) position: Option<SourceSpan>,
    pub(in crate::typer) context: ExpressionContext,
    pub(in crate::typer) function: TreeId<Typed>,
    pub(in crate::typer) callable: TypeId,
    pub(in crate::typer) typed_arguments: Option<Vec<TypedArgument>>,
    pub(in crate::typer) is_constructor_application: bool,
}

pub(in crate::typer) struct InfixApplicationRequest {
    pub(in crate::typer) operator: Name,
    pub(in crate::typer) qualifier: TreeId<Typed>,
    pub(in crate::typer) receiver_type: TypeId,
    pub(in crate::typer) argument_tree: TreeId<Untyped>,
    pub(in crate::typer) context: ExpressionContext,
    pub(in crate::typer) tree_index: u32,
    pub(in crate::typer) position: Option<SourceSpan>,
}

#[derive(Clone, Copy)]
pub(in crate::typer) struct ApplicationRequest<'a> {
    pub(in crate::typer) function_tree: TreeId<Untyped>,
    pub(in crate::typer) argument_trees: &'a [TreeId<Untyped>],
    pub(in crate::typer) following_using: Option<&'a [TreeId<Untyped>]>,
    pub(in crate::typer) application_kind: ApplyKind,
    pub(in crate::typer) context: ExpressionContext,
    pub(in crate::typer) tree_index: u32,
}

#[derive(Clone, Copy)]
pub(in crate::typer) struct TypedArgument {
    pub(in crate::typer) typed: TreeId<Typed>,
    pub(in crate::typer) own_type: TypeId,
    pub(in crate::typer) widened_type: TypeId,
}

/// A selected member cannot be used without source argument syntax.
pub(in crate::typer) enum ZeroArgumentSelectionError {
    Selection(TyperError),
    MethodNeedsArgumentList,
    PolymorphicDeferred,
}

impl SourceTyper<'_> {
    /// Types only the function of a positioned source value application. Earlier
    /// applications on its function spine are checked normally; this application's
    /// operands are not inspected, so recovered missing operands are permitted.
    /// Unlike typing that prefix as a value, this preserves a trailing contextual
    /// method clause for the following written `using` list.
    ///
    /// Use the canonical application and lexical context of this driver's source,
    /// normally inside [`Self::inspect_method_expression`]. The function spine must
    /// fit [`dotty_core::ast::SourceApplicationChain`]'s 64-application subset.
    /// Existing mappings are reused; a fresh inspection driver avoids prior value
    /// adaptation of the same source node. The returned tree and source mappings
    /// require this driver's arena. Widen its type to inspect the remaining callable.
    /// Generic arguments must be explicit or inferable from completed applications;
    /// this does not perform inference from the unfinished operands.
    /// A unique public source primary constructor with one required ordinary
    /// clause is supported when its owner arguments are already known. Generic
    /// constructors retain their substitution in `constructor_instantiation`;
    /// widening their TermRef alone does not provide that concrete callable.
    /// Raw generic construction without known arguments is rejected.
    ///
    /// Failed prefix typing returns the original [`TyperError`] and restores typed
    /// and semantic state. Successful allocations remain in this session, following
    /// the ordinary expression-transaction contract. Unsupported syntax returns
    /// [`TyperError::UnsupportedExpression`]; absent roots return
    /// [`TyperError::TreeOutsideArena`]. No checked mapping is recorded for the
    /// target application itself.
    pub fn type_application_function(
        &mut self,
        application: TreeId<Untyped>,
        context: ExpressionContext,
    ) -> Result<TreeId<Typed>, TyperError> {
        let node = self
            .arena
            .try_get(application)
            .ok_or(TyperError::TreeOutsideArena {
                source: self.source,
                tree_index: application.index(),
            })?;
        let source = self.source;
        let unsupported = || TyperError::UnsupportedExpression {
            source,
            tree_index: application.index(),
            expression_kind: "application function outside the bounded source spine",
        };
        let TreeKind::Apply(call) = &node.kind else {
            return Err(unsupported());
        };
        if dotty_core::ast::SourceApplicationChain::capture(self.arena, self.source, application)
            .is_none()
        {
            return Err(unsupported());
        }
        let function = call.function;
        let using = call.kind == ApplyKind::Using;
        let application_kind = call.kind;
        let method_scope = self.enclosing_method_type_scope(context)?;
        if let Some(scope) = method_scope {
            self.active_local_type_scopes.push(scope);
        }
        let result = self.run_expression_transaction(|typer, journal, mappings| {
            if let Some(TreeKind::Select(select)) = typer.arena.try_get(function).map(|n| &n.kind)
                && matches!(typer.arena.try_get(select.qualifier).map(|n| &n.kind), Some(TreeKind::New(_)))
                && typer.store.names.resolve(select.name.text()) == "<init>"
            {
                // Type only an explicit receiver. A raw generic New cannot
                // infer its arguments from this deliberately unchecked list.
                let qualifier = typer.type_expression_inner(select.qualifier, context, journal, mappings)?;
                let instance = typer.typed_arena.get(qualifier).ty;
                let candidates = typer.constructors_of_inner(instance,journal)?;
                let supported = matches!(candidates.as_slice(), [candidate]
                    if typer.store.source_primary_constructor(candidate.owner).is_some_and(|p| p.constructor == candidate.symbol)
                        && typer.store.symbols.required_primary_clause(candidate.symbol).is_some()
                        && typer.store.symbols.get(candidate.symbol).visibility == dotty_core::Visibility::Public);
                if !supported || application_kind != ApplyKind::Regular { return Err(unsupported()); }
                let resolved = typer.resolve_constructor_application_function(ApplicationRequest {
                    function_tree:function, argument_trees:&[], following_using:None,
                    application_kind, context, tree_index:application.index(),
                }, journal, mappings)?;
                return resolved.map(|(function,_,_)| function).ok_or_else(unsupported);
            }
            let typed = typer.type_expression_with_following_using(
                function,
                context,
                using.then_some(&[][..]),
                journal,
                mappings,
            )?;
            typer.validate_value_expression(function, typed)?;
            Ok(typed)
        });
        if method_scope.is_some() {
            self.active_local_type_scopes.pop();
        }
        result
    }

    fn rebind_active_type_parameter_symbols(
        &mut self,
        ty: TypeId,
        actual: TypeId,
        tree_index: u32,
    ) -> Result<TypeId, TyperError> {
        let binders = self.active_local_type_binders.clone();
        let mut rebound = ty;
        for (binder, parameters) in binders.iter().rev() {
            if !self.type_contains_param_ref(actual, *binder)? {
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
            rebound =
                dotty_core::types::substitute_type_symbols(self.store, rebound, &substitutions)
                    .map_err(|error| TyperError::TypeRebinding {
                        source: self.source,
                        tree_index,
                        error,
                    })?;
        }
        Ok(rebound)
    }

    fn this_type_application_argument_view(
        &mut self,
        actual: TypeId,
        expected: TypeId,
    ) -> Result<TypeId, TyperError> {
        let receiver_view = self.this_type_receiver_view(actual)?;
        if receiver_view == actual {
            return Ok(actual);
        }
        match self.conforms(actual, expected) {
            Ok(true) => Ok(actual),
            Ok(false) | Err(_) => Ok(receiver_view),
        }
    }

    /// Selects a member used without an argument list. Parameterless methods
    /// and values retain their exact selected reference; methods with a clause
    /// and polymorphic results need syntax/inference this call does not supply.
    pub(in crate::typer) fn type_zero_argument_selected_call(
        &mut self,
        tree_index: u32,
        qualifier: TreeId<Typed>,
        name: Name,
        position: Option<SourceSpan>,
        context: ExpressionContext,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
    ) -> Result<TreeId<Typed>, ZeroArgumentSelectionError> {
        let selected = self
            .type_selected_member_on_qualifier(
                SelectedMemberRequest {
                    source_qualifier: None,
                    tree_index,
                    qualifier,
                    name,
                    backquoted: false,
                    position,
                    context,
                },
                info_journal,
            )
            .map_err(ZeroArgumentSelectionError::Selection)?;
        let selected_type = self.typed_arena.get(selected).ty;
        let callable = self
            .widen_expression_type_journaled(selected_type, info_journal, 0)
            .map_err(ZeroArgumentSelectionError::Selection)?;
        match self.store.types.try_get(callable) {
            Some(Type::Method(_)) => Err(ZeroArgumentSelectionError::MethodNeedsArgumentList),
            Some(Type::Poly(_)) => Err(ZeroArgumentSelectionError::PolymorphicDeferred),
            _ => Ok(selected),
        }
    }

    pub(in crate::typer) fn type_application(
        &mut self,
        tree: TreeId<Untyped>,
        application: dotty_core::ast::Apply<Untyped>,
        following_using: Option<&[TreeId<Untyped>]>,
        context: ExpressionContext,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
        new_mappings: &mut Vec<(SourceId, TreeId<Untyped>)>,
    ) -> Result<TreeId<Typed>, TyperError> {
        let position = self.arena.get(tree).position;
        if application.args.len() == 1 {
            self.prepare_source_owner_for_qualified_this_argument(
                application.function,
                application.args[0],
                context,
                tree.index(),
                info_journal,
                new_mappings,
            )?;
        }
        let explicit_super_selection = matches!(
            self.arena
                .try_get(application.function)
                .map(|tree| &tree.kind),
            Some(TreeKind::Select(selection))
                if matches!(
                    self.arena
                        .try_get(selection.qualifier)
                        .map(|tree| &tree.kind),
                    Some(TreeKind::Super(_))
                )
        );
        let request = ApplicationRequest {
            function_tree: application.function,
            argument_trees: &application.args,
            following_using,
            application_kind: application.kind,
            context,
            tree_index: tree.index(),
        };
        let constructor_function = if explicit_super_selection {
            None
        } else {
            self.resolve_constructor_application_function(request, info_journal, new_mappings)?
        };
        let is_constructor_application = constructor_function.is_some();
        let resolved_function = if explicit_super_selection || constructor_function.is_some() {
            None
        } else if let Some(explicit) =
            self.resolve_explicit_overloaded_application(request, info_journal, new_mappings)?
        {
            Some(explicit)
        } else {
            self.resolve_overloaded_application_function(request, info_journal, new_mappings)?
        };
        let (function, callable, typed_arguments, resolved_argument_trees) =
            if let Some((function, callable, arguments)) = constructor_function {
                (function, callable, arguments, None)
            } else if let Some(resolved) = resolved_function {
                (
                    resolved.typed,
                    resolved.callable,
                    Some(resolved.arguments),
                    resolved.argument_trees,
                )
            } else {
                // Keep a Java nullary method selection as a method reference
                // here: explicit `f()` syntax must not be auto-applied before
                // the application consumes it.
                let function = self.type_expression_with_following_using(
                    application.function,
                    context,
                    (application.kind == ApplyKind::Using).then_some(application.args.as_slice()),
                    info_journal,
                    new_mappings,
                )?;
                self.validate_value_expression(application.function, function)?;
                let function_type = self.typed_arena.get(function).ty;
                let callable =
                    self.widen_expression_type_journaled(function_type, info_journal, 0)?;
                // In f(x) a context function supplies its own arguments first.
                // The written argument belongs to the resulting callable.
                let (function, callable) = if application.kind == ApplyKind::Regular
                    && self.is_applied_context_function(callable)
                {
                    let applied = self.apply_context_function_at_value(
                        application.function,
                        function,
                        context,
                        info_journal,
                    )?;
                    (applied, self.typed_arena.get(applied).ty)
                } else {
                    (function, callable)
                };
                let (function, callable) =
                    self.resolve_apply_function(function, callable, request, info_journal)?;
                (function, callable, None, None)
            };
        // Keep bindings from inferred clauses around the entire written call.
        // A later default getter may replay the arguments bound here.
        let mut shared = Vec::new();
        let (function, callable) = if application.kind == ApplyKind::Regular
            && let Some(Type::Method(clause)) = self.store.types.try_get(callable)
            && clause.kind == MethodKind::Contextual
            && (!is_constructor_application
                || matches!(
                    self.store.types.try_get(clause.result),
                    Some(Type::Method(_))
                )) {
            let adapted = self.supply_contextual_clauses(
                application.function,
                function,
                callable,
                context,
                &mut shared,
                info_journal,
            )?;
            let result_type = self.typed_arena.get(adapted).ty;
            let result_type = self.widen_expression_type_journaled(result_type, info_journal, 0)?;
            self.resolve_apply_function(adapted, result_type, request, info_journal)?
        } else {
            (function, callable)
        };
        let applied = self.type_resolved_application(
            ResolvedApplication {
                tree_index: tree.index(),
                application_kind: application.kind,
                argument_trees: resolved_argument_trees
                    .unwrap_or_else(|| application.args.to_vec()),
                position,
                context,
                function,
                callable,
                typed_arguments,
                is_constructor_application,
            },
            info_journal,
            new_mappings,
        )?;
        Ok(self.bind_default_operands(shared, applied, position))
    }

    pub(in crate::typer) fn prepare_source_owner_for_qualified_this_argument(
        &mut self,
        function_tree: TreeId<Untyped>,
        argument_tree: TreeId<Untyped>,
        context: ExpressionContext,
        tree_index: u32,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
        new_mappings: &mut Vec<(SourceId, TreeId<Untyped>)>,
    ) -> Result<(), TyperError> {
        let Some(TreeKind::Select(selection)) =
            self.arena.try_get(function_tree).map(|node| &node.kind)
        else {
            return Ok(());
        };
        if self.store.names.resolve(selection.name.text()) != "toArray" {
            return Ok(());
        }
        if !self.is_scala_runtime_tuples_path(selection.qualifier) {
            return Ok(());
        }
        let qualifier = match self.arena.try_get(argument_tree).map(|node| &node.kind) {
            Some(TreeKind::This(this)) => this.qual,
            _ => return Ok(()),
        };
        let owner = self.enclosing_this_owner(qualifier, context.owner, tree_index)?;
        if !self.is_authenticated_source_tuple_owner(owner) {
            return Ok(());
        }
        let receiver =
            self.type_expression_inner(selection.qualifier, context, info_journal, new_mappings)?;
        if !self.is_canonical_external_tuples_receiver(receiver, tree_index)? {
            return Ok(());
        }
        self.prepare_authenticated_source_owner(owner, info_journal)
    }

    fn is_scala_runtime_tuples_path(&self, tree: TreeId<Untyped>) -> bool {
        fn collect_path(
            arena: &AstArena<Untyped>,
            tree: TreeId<Untyped>,
            output: &mut Vec<dotty_core::NameId>,
        ) -> bool {
            match arena.try_get(tree).map(|node| &node.kind) {
                Some(TreeKind::Ident(identifier)) => {
                    output.push(identifier.name.text());
                    true
                }
                Some(TreeKind::Select(selection)) => {
                    if !collect_path(arena, selection.qualifier, output) {
                        return false;
                    }
                    output.push(selection.name.text());
                    true
                }
                _ => false,
            }
        }

        let mut names = Vec::new();
        if !collect_path(self.arena, tree, &mut names) {
            return false;
        }
        let mut path = names
            .into_iter()
            .map(|name| self.store.names.resolve(name).to_owned())
            .collect::<Vec<_>>();
        if path.first().is_some_and(|name| name == "_root_") {
            path.remove(0);
        }
        matches!(
            path.as_slice(),
            [runtime, tuples] if runtime == "runtime" && tuples == "Tuples"
        ) || matches!(
            path.as_slice(),
            [scala, runtime, tuples]
                if scala == "scala" && runtime == "runtime" && tuples == "Tuples"
        )
    }

    fn is_authenticated_source_tuple_owner(&self, owner: SymbolId) -> bool {
        if !self.store.symbols.contains(owner)
            || !matches!(
                self.store.symbols.get(owner).kind,
                SymbolKind::Class | SymbolKind::Trait
            )
        {
            return false;
        }
        if self
            .store
            .names
            .resolve(self.store.symbols.get(owner).name.text())
            != "Tuple"
            || self.store.symbols.get(owner).owner != self.packages.symbol(&["scala"])
        {
            return false;
        }
        let authenticated = match self.index.definition_of(owner) {
            Some(SourceDefinition::Canonical { source, tree })
                if source == self.source && self.index.symbol_at(source, tree) == Some(owner) =>
            {
                true
            }
            Some(SourceDefinition::Derived { source, tree })
                if source == self.source
                    && self.store.symbols.get(owner).kind == SymbolKind::ModuleClass
                    && self.store.symbols.get(owner).owner.is_some_and(|parent| {
                        self.index.derived_symbol_at(parent, source, tree) == Some(owner)
                    }) =>
            {
                true
            }
            _ => false,
        };
        authenticated && self.is_current_source_symbol(owner)
    }

    fn is_canonical_external_tuples_receiver(
        &mut self,
        receiver: TreeId<Typed>,
        tree_index: u32,
    ) -> Result<bool, TyperError> {
        let Some(Type::TermRef {
            target: TermRefTarget::Symbol(object),
            ..
        }) = self.store.types.try_get(self.typed_arena.get(receiver).ty)
        else {
            return Ok(false);
        };
        let object = *object;
        if !self.store.symbols.contains(object)
            || self.store.symbols.get(object).kind != SymbolKind::Object
            || !matches!(
                self.store.symbols.get(object).origin,
                SymbolOrigin::Tasty(_)
            )
            || self
                .store
                .names
                .resolve(self.store.symbols.get(object).name.text())
                != "Tuples"
        {
            return Ok(false);
        }
        let Some(package) = self.store.symbols.get(object).owner else {
            return Ok(false);
        };
        if self.package_path(package) != ["scala", "runtime"] {
            return Ok(false);
        }
        let runtime_path = ["scala".to_owned(), "runtime".to_owned()];
        let Some(canonical_package) = self.resolve_external_package(&runtime_path, tree_index)?
        else {
            return Ok(false);
        };
        if package != canonical_package {
            return Ok(false);
        }
        let Some(module_class) = self
            .resolver
            .module_class_of_object(self.store, object)
            .map_err(|error| TyperError::SymbolResolution {
                source: self.source,
                tree_index,
                error,
            })?
        else {
            return Ok(false);
        };
        Ok(self.store.symbols.contains(module_class)
            && self.store.symbols.get(module_class).kind == SymbolKind::ModuleClass
            && self.store.symbols.get(module_class).owner == Some(package)
            && matches!(
                self.store.symbols.get(module_class).origin,
                SymbolOrigin::Tasty(_)
            ))
    }

    pub(in crate::typer) fn prepare_authenticated_source_owner(
        &mut self,
        owner: SymbolId,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
    ) -> Result<(), TyperError> {
        if !self.is_authenticated_source_tuple_owner(owner) {
            return Ok(());
        }
        self.index
            .scope_of(owner)
            .ok_or(TyperError::MissingClassScope { symbol: owner })?;
        match *self.store.symbols.info(owner) {
            SymbolInfo::Missing => {
                self.complete_symbol_inner(owner, info_journal)?;
            }
            SymbolInfo::Complete(info) => self.validate_existing_class_info(owner, info)?,
            SymbolInfo::Deferred(_) => {
                return Err(TyperError::DeferredSymbolCompletion { symbol: owner });
            }
            SymbolInfo::Error => return Err(TyperError::SymbolAlreadyErrored { symbol: owner }),
        }
        Ok(())
    }

    pub(super) fn resolve_apply_function(
        &mut self,
        function: TreeId<Typed>,
        callable: TypeId,
        request: ApplicationRequest<'_>,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
    ) -> Result<(TreeId<Typed>, TypeId), TyperError> {
        let (class, receiver, applied_arity) = match self.store.types.try_get(callable) {
            Some(Type::TypeRef {
                target: TypeRefTarget::Symbol(class),
                ..
            }) => (*class, callable, None),
            Some(Type::Applied { tycon, args }) => {
                let Some(Type::TypeRef {
                    target: TypeRefTarget::Symbol(class),
                    ..
                }) = self.store.types.try_get(*tycon)
                else {
                    return Ok((function, callable));
                };
                (*class, callable, Some(args.len().saturating_sub(1)))
            }
            _ => return Ok((function, callable)),
        };
        if !self.store.symbols.contains(class) {
            return Ok((function, callable));
        }
        let declaration = self.store.symbols.get(class);
        let class_kind = declaration.kind;
        let class_origin = declaration.origin;
        let class_owner = declaration.owner;
        let canonical_function = if matches!(class_origin, SymbolOrigin::Tasty(_)) {
            applied_arity
                .map(|arity| {
                    self.source_function_class(
                        SourceFunctionKind::Ordinary,
                        arity,
                        request.tree_index,
                    )
                })
                .transpose()?
                .filter(|canonical| {
                    *canonical == class
                        && class_kind == SymbolKind::Trait
                        && class_owner.is_some_and(|owner| {
                            self.store.symbols.contains(owner)
                                && self.store.symbols.get(owner).kind == SymbolKind::Package
                        })
                })
                .map(|_| class)
        } else {
            None
        };
        let apply_name = Name::new(self.store.names.intern("apply"), Namespace::Term);
        if class_kind == SymbolKind::ModuleClass
            && self.deferred_case_class_for_module_class(class).is_some()
        {
            return Err(TyperError::OverloadedSelectionDeferred {
                source: self.source,
                tree_index: request.tree_index,
                name: apply_name,
            });
        }
        let receiver = match class_kind {
            SymbolKind::ModuleClass => self.this_type_receiver_view(callable)?,
            SymbolKind::Class | SymbolKind::Trait
                if matches!(
                    class_origin,
                    SymbolOrigin::Source(_) | SymbolOrigin::Tasty(_)
                ) || self.synthesized_context_function_arity(class).is_some() =>
            {
                receiver
            }
            _ => return Ok((function, callable)),
        };
        let mut candidates = self
            .lookup_members_journaled(receiver, apply_name, info_journal)
            .map_err(|error| TyperError::MemberLookup(Box::new(error)))?;
        if candidates.len() > 1 {
            let callable_types = candidates
                .iter()
                .map(|candidate| self.member_type_on_journaled(candidate, info_journal))
                .collect::<Result<Vec<_>, TyperError>>()?;
            let methods = callable_types
                .iter()
                .map(|callable| match self.store.types.try_get(*callable) {
                    Some(Type::Method(method)) => Some(method.clone()),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>();
            if let Some(methods) = methods {
                let same_callable = methods.iter().skip(1).all(|method| {
                    if method.kind != methods[0].kind
                        || method.params.len() != methods[0].params.len()
                        || method
                            .params
                            .iter()
                            .zip(&methods[0].params)
                            .any(|(left, right)| {
                                left.erased != right.erased || left.varargs != right.varargs
                            })
                    {
                        return false;
                    }
                    let same_parameters =
                        method
                            .params
                            .iter()
                            .zip(&methods[0].params)
                            .all(|(left, right)| {
                                let forward = self.is_subtype(left.ty, right.ty);
                                let backward = self.is_subtype(right.ty, left.ty);
                                matches!((forward, backward), (Ok(true), Ok(true)))
                            });
                    let same_result = matches!(
                        (
                            self.is_subtype(method.result, methods[0].result),
                            self.is_subtype(methods[0].result, method.result)
                        ),
                        (Ok(true), Ok(true))
                    );
                    same_parameters && same_result
                });
                if same_callable {
                    let nearest_depth = candidates
                        .iter()
                        .map(|candidate| candidate.inheritance_depth)
                        .min();
                    if let Some(nearest_depth) = nearest_depth {
                        let mut nearest = candidates
                            .iter()
                            .filter(|candidate| candidate.inheritance_depth == nearest_depth);
                        if let Some(candidate) = nearest.next()
                            && nearest.next().is_none()
                        {
                            let selected = candidate.symbol;
                            candidates.retain(|candidate| candidate.symbol == selected);
                        }
                    }
                }
            }
        }
        let [candidate] = candidates.as_slice() else {
            return if candidates.is_empty() {
                Ok((function, callable))
            } else {
                Err(TyperError::OverloadedSelectionDeferred {
                    source: self.source,
                    tree_index: request.tree_index,
                    name: apply_name,
                })
            };
        };
        if self.store.symbols.get(candidate.symbol).kind != SymbolKind::Method {
            return Ok((function, callable));
        }
        if canonical_function == Some(class) && candidate.declaring_class != class {
            return Ok((function, callable));
        }
        let accessible = self.is_selected_member_accessible(
            candidate.symbol,
            candidate.declaring_class,
            request.context,
            request.tree_index,
        )?;
        if !accessible {
            return Ok((function, callable));
        }

        let member_type = if canonical_function == Some(class) {
            match self.member_type_on_journaled(candidate, info_journal) {
                Ok(member_type) => member_type,
                Err(TyperError::ExternalGenericInstantiationDeferred { .. }) => {
                    self.canonical_function_member_type(candidate, class, applied_arity.unwrap())?
                }
                Err(error) => return Err(error),
            }
        } else {
            self.member_type_on_journaled(candidate, info_journal)?
        };
        let is_callable_method = match self.store.types.try_get(member_type) {
            Some(Type::Method(_)) => true,
            Some(Type::Poly(poly)) => {
                matches!(self.store.types.try_get(poly.result), Some(Type::Method(_)))
            }
            _ => false,
        };
        if !is_callable_method {
            return Ok((function, callable));
        }

        let position = self
            .arena
            .try_get(request.function_tree)
            .and_then(|tree| tree.position);
        let selected_type = self.store.types.alloc(Type::TermRef {
            prefix: receiver,
            target: TermRefTarget::Symbol(candidate.symbol),
        });
        let selected_function = TypedAstBuilder::new(&mut self.typed_arena, &self.store.types)
            .select(function, apply_name, false, selected_type, position);
        Ok((selected_function, member_type))
    }

    fn canonical_function_member_type(
        &mut self,
        candidate: &MemberCandidate,
        class: SymbolId,
        arity: usize,
    ) -> Result<TypeId, TyperError> {
        if candidate.declaring_class != class || !self.store.symbols.contains(candidate.symbol) {
            return Err(TyperError::MemberTypeUnavailable {
                symbol: candidate.symbol,
            });
        }
        let SymbolInfo::Complete(declaration) = *self.store.symbols.info(candidate.symbol) else {
            return Err(TyperError::MemberTypeUnavailable {
                symbol: candidate.symbol,
            });
        };
        let (mut method, type_arguments) = match (
            self.store.types.try_get(declaration),
            self.store.types.try_get(candidate.receiver_view),
        ) {
            (
                Some(Type::Method(method)),
                Some(Type::Applied {
                    tycon,
                    args: type_arguments,
                }),
            ) if matches!(
                self.store.types.try_get(*tycon),
                Some(Type::TypeRef {
                    target: TypeRefTarget::Symbol(receiver_class),
                    ..
                }) if *receiver_class == class
            ) =>
            {
                (method.clone(), type_arguments.clone())
            }
            _ => {
                return Err(TyperError::MemberTypeUnavailable {
                    symbol: candidate.symbol,
                });
            }
        };
        if method.params.len() != arity || type_arguments.len() != arity + 1 {
            return Err(TyperError::MemberTypeUnavailable {
                symbol: candidate.symbol,
            });
        }
        let class_parameters = self
            .external_class_type_parameters(class)
            .unwrap_or_default();
        let is_class_parameter = |ty: TypeId, index: usize| {
            self.is_tasty_class_parameter_marker(ty, index)
                || class_parameters.get(index).is_some_and(|parameter| {
                    matches!(
                        self.store.types.try_get(ty),
                        Some(Type::TypeRef {
                            target: TypeRefTarget::Symbol(symbol),
                            ..
                        }) if symbol == parameter
                    )
                })
        };
        if method.kind != MethodKind::Plain
            || method
                .params
                .iter()
                .enumerate()
                .any(|(index, parameter)| !is_class_parameter(parameter.ty, index))
            || !is_class_parameter(method.result, arity)
        {
            return Err(TyperError::MemberTypeUnavailable {
                symbol: candidate.symbol,
            });
        }

        // Accept either the legacy marker or the exact class-parameter
        // symbol reference emitted by the generic TASTy class loader. Ordinary
        // Error types (including missing dependencies and malformed references)
        // remain failures.
        for (parameter, ty) in method.params.iter_mut().zip(&type_arguments) {
            parameter.ty = *ty;
        }
        method.result = type_arguments[arity];
        Ok(self.store.types.alloc(Type::Method(method)))
    }

    pub(in crate::typer) fn is_tasty_class_parameter_marker(
        &self,
        ty: TypeId,
        index: usize,
    ) -> bool {
        let Some(Type::Error(error)) = self.store.types.try_get(ty) else {
            return false;
        };
        self.store.names.resolve(error.message)
            == format!("unresolved .tasty class type parameter reference: #{index}")
    }

    fn strict_ordinary_clause(&self, signature: TypeId) -> bool {
        let Some(Type::Method(method)) = self.store.types.try_get(signature) else {
            return false;
        };
        method.kind == MethodKind::Plain
            && !matches!(
                self.store.types.get(method.result),
                Type::Method(_) | Type::Poly(_)
            )
            && method.params.iter().all(|p| {
                !p.erased
                    && !p.varargs
                    && !matches!(self.store.types.get(p.ty), Type::ByName { .. })
            })
    }

    fn ordinary_default_method(&self, symbol: SymbolId) -> bool {
        let entry = self.store.symbols.get(symbol);
        matches!(entry.origin, SymbolOrigin::Source(_))
            && !entry.flags.contains(SymbolFlags::SYNTHETIC)
            && matches!(entry.info, SymbolInfo::Complete(ty) if self.strict_ordinary_clause(ty))
    }

    pub(in crate::typer) fn type_resolved_application(
        &mut self,
        request: ResolvedApplication,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
        new_mappings: &mut Vec<(SourceId, TreeId<Untyped>)>,
    ) -> Result<TreeId<Typed>, TyperError> {
        let ResolvedApplication {
            tree_index,
            application_kind,
            argument_trees,
            position,
            context,
            mut function,
            mut callable,
            mut typed_arguments,
            is_constructor_application,
        } = request;
        let named =
            self.bind_named_arguments(application_kind, callable, &argument_trees, tree_index)?;
        let mut inferred_witnesses = HashMap::new();
        let mut instantiation = None;
        let named_signature = match self.store.types.try_get(callable) {
            Some(Type::Poly(poly)) => poly.result,
            _ => callable,
        };
        if application_kind == ApplyKind::Regular
            && named.is_some()
            && (!self.strict_ordinary_clause(named_signature)
                || !self.direct_named_method(function, callable))
        {
            return Err(TyperError::UnsupportedExpression {
                source: self.source,
                tree_index,
                expression_kind: "named arguments outside a direct strict ordinary method",
            });
        }
        if let Some(Type::Poly(poly)) = self.store.types.try_get(callable).cloned() {
            if named.is_some()
                && application_kind == ApplyKind::Regular
                && let Some(Type::Method(method)) = self.store.types.try_get(poly.result)
                && method.params.len() != argument_trees.len()
            {
                return Err(TyperError::ApplicationArityMismatch {
                    source: self.source,
                    tree_index,
                    expected: method.params.len(),
                    actual: argument_trees.len(),
                });
            }
            let arguments = if let Some(arguments) = typed_arguments.take() {
                arguments
            } else {
                let mut operands: Vec<_> = argument_trees.iter().copied().enumerate().collect();
                if let Some(slots) = &named {
                    for (ordinal, slot) in slots.iter().enumerate() {
                        if let Some(arg) = slot {
                            operands[arg.written] = (ordinal, arg.value);
                        }
                    }
                }
                let mut arguments = Vec::with_capacity(operands.len());
                for (ordinal, argument_tree) in operands {
                    let is_lambda = self.is_function_literal_value(argument_tree);
                    let typed = if is_lambda {
                        if let Some(Type::Method(method)) = self.store.types.try_get(poly.result)
                            && let Some(param) = method.params.get(ordinal)
                        {
                            let expected = match self.store.types.try_get(param.ty) {
                                Some(Type::ByName { result }) => *result,
                                _ => param.ty,
                            };
                            self.type_value_expression_expected_with_poly_binder(
                                argument_tree,
                                context,
                                expected,
                                Some(callable),
                                info_journal,
                                new_mappings,
                            )?
                        } else {
                            self.type_value_expression_inner(
                                argument_tree,
                                context,
                                info_journal,
                                new_mappings,
                            )?
                        }
                    } else {
                        self.type_value_expression_inner(
                            argument_tree,
                            context,
                            info_journal,
                            new_mappings,
                        )?
                    };
                    let own_type = self.typed_arena.get(typed).ty;
                    let widened_type =
                        self.widen_expression_type_journaled(own_type, info_journal, 0)?;
                    arguments.push(TypedArgument {
                        typed,
                        own_type,
                        widened_type,
                    });
                }
                arguments
            };
            let unused_covariant_parameter = if is_constructor_application {
                None
            } else {
                match self.store.types.try_get(self.typed_arena.get(function).ty) {
                    Some(Type::TermRef {
                        target: TermRefTarget::Symbol(symbol),
                        ..
                    }) => self.unused_covariant_generated_apply_parameter(
                        *symbol, callable, &poly, &arguments,
                    ),
                    _ => None,
                }
            };
            let copy_defaults = self.copy_default_inference_types(
                self.typed_arena.get(function).ty,
                &poly,
                arguments.len(),
                tree_index,
                info_journal,
            )?;
            let inference = PolyApplicationInference {
                binder: callable,
                poly: &poly,
                arguments: &arguments,
                application_kind,
                tree_index,
                unused_covariant_parameter,
            };
            let mut constraints = self.collect_application_constraints(
                &inference,
                named.as_deref(),
                copy_defaults.as_deref().unwrap_or_default(),
                info_journal,
            )?;
            if let Some(slots) = &named
                && constraints.contains(&None)
                && let Some(Type::Method(method)) = self.store.types.try_get(poly.result).cloned()
            {
                for (ordinal, (slot, param)) in slots.iter().zip(&method.params).enumerate() {
                    if !constraints.contains(&None) {
                        break;
                    }
                    if slot.is_some() || self.has_omitted_default(function, ordinal, param.ty) {
                        continue;
                    }
                    let expected = self.partially_inferred_formal(
                        &inference,
                        ordinal,
                        param.ty,
                        &constraints,
                    )?;
                    if !self.type_contains_param_ref(expected, callable)? {
                        let parameter = dotty_core::MethodParam {
                            ty: expected,
                            ..*param
                        };
                        let witness = self.search_contextual_argument(
                            &parameter,
                            context,
                            tree_index,
                            info_journal,
                        )?;
                        inferred_witnesses.insert(ordinal, witness);
                    } else if let Some(witness) = self.infer_omitted_witness(
                        expected,
                        &inference,
                        &mut constraints,
                        context,
                        info_journal,
                    )? {
                        inferred_witnesses.insert(ordinal, witness);
                    }
                }
            }
            let type_arguments = self.finish_application_inference(&inference, constraints)?;
            let instantiated =
                dotty_core::types::instantiate_poly(self.store, callable, &type_arguments)
                    .map_err(TyperError::PolyInstantiation)?;
            for (parameter_index, (argument, bounds)) in type_arguments
                .iter()
                .copied()
                .zip(instantiated.bounds.iter().copied())
                .enumerate()
            {
                self.check_explicit_type_argument_bounds(
                    argument,
                    bounds,
                    parameter_index,
                    tree_index,
                    info_journal,
                )
                .map_err(|error| match error {
                    TyperError::ExplicitTypeArgumentBoundViolation {
                        parameter_index,
                        argument,
                        bound,
                        side,
                        ..
                    } => TyperError::InferredTypeArgumentBoundViolation {
                        source: self.source,
                        tree_index,
                        parameter_index,
                        argument,
                        bound,
                        side,
                    },
                    TyperError::UnsupportedExplicitTypeArgumentBounds {
                        parameter_index,
                        bounds,
                        ..
                    } => TyperError::UnsupportedInferredTypeArgumentBounds {
                        source: self.source,
                        tree_index,
                        parameter_index,
                        argument,
                        bounds,
                    },
                    TyperError::ExplicitTypeArgumentBoundCheckUnsupported {
                        parameter_index,
                        argument,
                        bound,
                        error,
                        ..
                    } => TyperError::InferredTypeArgumentBoundCheckUnsupported {
                        source: self.source,
                        tree_index,
                        parameter_index,
                        argument,
                        bound,
                        error,
                    },
                    error => error,
                })?;
            }
            let reference = function;
            if copy_defaults.is_some() || named.is_some() {
                let mut b = TypedAstBuilder::new(&mut self.typed_arena, &self.store.types);
                let targs = type_arguments
                    .iter()
                    .map(|&ty| b.type_tree(ty, position))
                    .collect();
                function = b.type_apply(function, targs, instantiated.result, position);
            }
            instantiation = Some(dotty_core::MethodInstantiation {
                function: reference,
                binder: callable,
                arguments: type_arguments.into_boxed_slice(),
                callable: instantiated.result,
                origin: dotty_core::TypeArgumentOrigin::Inferred,
            });
            callable = instantiated.result;
            typed_arguments = Some(arguments);
        }
        let method = match self.store.types.try_get(callable) {
            Some(Type::Method(method)) => method.clone(),
            _ => {
                return Err(TyperError::ApplicationCalleeNotMethod {
                    source: self.source,
                    tree_index,
                    ty: callable,
                });
            }
        };
        if !application_kind_accepts(application_kind, method.kind) {
            return Err(TyperError::ApplicationMethodKindMismatch {
                source: self.source,
                tree_index,
                application_kind,
                method_kind: method.kind,
            });
        }
        let mut shared = Vec::new();
        let partial_using = application_kind == ApplyKind::Using
            && !argument_trees.is_empty()
            && argument_trees.len() < method.params.len();
        let original_function = function;
        let partial_ordinary = if application_kind == ApplyKind::Regular
            && !is_constructor_application
            && argument_trees.len() < method.params.len()
            && matches!(
                self.typed_arena.get(function).kind,
                TreeKind::Ident(_) | TreeKind::Select(_)
            ) {
            self.store
                .types
                .get(self.typed_arena.get(function).ty)
                .reference_symbol()
                .filter(|&symbol| {
                    self.ordinary_default_method(symbol)
                        && (named.is_some()
                            || (0..method.params.len())
                                .any(|i| self.store.default_getter(symbol, i).is_some()))
                })
        } else {
            None
        };
        if is_constructor_application
            && application_kind == ApplyKind::Regular
            && let Some(slots) = &named
            && let Some(parameter_index) = slots.iter().position(Option::is_none)
            && let Some(constructor) = self
                .store
                .types
                .get(self.typed_arena.get(function).ty)
                .reference_symbol()
        {
            return Err(TyperError::MissingRequiredArgument {
                source: self.source,
                tree_index,
                method: constructor,
                parameter_index,
                parameter_name: self
                    .store
                    .names
                    .resolve(method.params[parameter_index].name.as_name().text())
                    .into(),
            });
        }
        let mut defaulted = Vec::new();
        let defaults = if argument_trees.len() == method.params.len()
            || partial_using
            || partial_ordinary.is_some()
        {
            Vec::new()
        } else if argument_trees.len() < method.params.len()
            && method.kind == MethodKind::Plain
            && application_kind == ApplyKind::Regular
            && !is_constructor_application
            && named.is_none()
        {
            self.trailing_ordinary_defaults(
                &mut function,
                &method,
                argument_trees.len(),
                context,
                tree_index,
                &mut shared,
                info_journal,
            )?
        } else {
            return Err(TyperError::ApplicationArityMismatch {
                source: self.source,
                tree_index,
                expected: method.params.len(),
                actual: argument_trees.len(),
            });
        };
        for (parameter_index, parameter) in method.params.iter().enumerate() {
            if parameter.erased {
                return Err(TyperError::ErasedApplicationParameterDeferred {
                    source: self.source,
                    tree_index,
                    parameter_index,
                });
            }
            if parameter.varargs {
                return Err(TyperError::VarargsApplicationParameterDeferred {
                    source: self.source,
                    tree_index,
                    parameter_index,
                });
            }
        }
        if method.kind == MethodKind::Plain
            && self.type_contains_param_ref(method.result, callable)?
        {
            return Err(TyperError::DependentMethodApplicationDeferred {
                source: self.source,
                tree_index,
                binder: callable,
                result: method.result,
            });
        }
        let mut arguments = Vec::with_capacity(argument_trees.len());
        let canonical_identity_application = matches!(
            self.store.types.try_get(self.typed_arena.get(function).ty),
            Some(Type::TermRef {
                target: TermRefTarget::Symbol(symbol),
                ..
            }) if self.is_any_ref_identity_symbol(*symbol)
        );
        let count = if partial_using || partial_ordinary.is_some() {
            method.params.len()
        } else {
            argument_trees.len()
        };
        for (argument_index, parameter) in method.params.iter().take(count).enumerate() {
            let formal_ty = if method.kind == MethodKind::Plain {
                parameter.ty
            } else {
                self.contextual_parameter_type(callable, parameter.ty, &arguments, tree_index)?
            };
            let slot = named.as_ref().and_then(|s| s[argument_index].as_ref());
            let (written, argument_tree) = match slot {
                Some(a) => (a.written, &a.value),
                None if named.is_some() || argument_index >= argument_trees.len() => {
                    if let Some(symbol) = partial_ordinary {
                        let getter = self
                            .store
                            .default_getter(symbol, argument_index)
                            .ok_or_else(|| TyperError::MissingRequiredArgument {
                                source: self.source,
                                tree_index,
                                method: symbol,
                                parameter_index: argument_index,
                                parameter_name: self
                                    .store
                                    .names
                                    .resolve(parameter.name.as_name().text())
                                    .into(),
                            })?;
                        arguments.push(self.apply_first_clause_default(
                            &mut function,
                            getter,
                            parameter.ty,
                            &mut shared,
                            context,
                            tree_index,
                            info_journal,
                        )?);
                        defaulted.push(dotty_core::DefaultedArgument {
                            formal: argument_index,
                            getter,
                        });
                        continue;
                    }
                    if let Some(witness) = inferred_witnesses.remove(&argument_index) {
                        arguments.push(witness);
                        continue;
                    }
                    let parameter = dotty_core::MethodParam {
                        ty: formal_ty,
                        ..*parameter
                    };
                    arguments.push(self.omitted_using_argument(
                        &mut function,
                        argument_index,
                        &parameter,
                        context,
                        tree_index,
                        position,
                        &mut shared,
                        info_journal,
                    )?);
                    continue;
                }
                None => (argument_index, &argument_trees[argument_index]),
            };
            let expected_type = match self.store.types.try_get(formal_ty) {
                Some(Type::ByName { result }) => *result,
                _ => formal_ty,
            };
            let (mut argument, actual) = if let Some(typed_arguments) = &typed_arguments {
                let typed_argument = typed_arguments[written];
                debug_assert_eq!(
                    self.typed_arena.get(typed_argument.typed).ty,
                    typed_argument.own_type
                );
                let argument_type = if canonical_identity_application {
                    if let Some(view) =
                        self.any_ref_identity_argument_view(typed_argument.own_type)?
                    {
                        view
                    } else {
                        let widened = self.widen_expression_type_journaled(
                            typed_argument.own_type,
                            info_journal,
                            0,
                        )?;
                        self.any_ref_identity_argument_view(widened)?
                            .unwrap_or(widened)
                    }
                } else {
                    typed_argument.own_type
                };
                let actual = self.adapt_expression_type_to_expected(
                    argument_type,
                    expected_type,
                    info_journal,
                )?;
                (
                    typed_argument.typed,
                    self.this_type_application_argument_view(actual, expected_type)?,
                )
            } else {
                let argument = self.type_value_expression_expected_inner(
                    *argument_tree,
                    context,
                    expected_type,
                    info_journal,
                    new_mappings,
                )?;
                let argument_type = self.typed_arena.get(argument).ty;
                let actual = self.adapt_expression_type_to_expected(
                    argument_type,
                    expected_type,
                    info_journal,
                )?;
                (
                    argument,
                    self.this_type_application_argument_view(actual, expected_type)?,
                )
            };
            let expected_type =
                self.rebind_active_type_parameter_symbols(expected_type, actual, tree_index)?;
            // A selected abstract type and a transparent member alias have the
            // same symbol kind. The completed bounds distinguish them.
            for ty in [actual, expected_type] {
                if let Some(member) = self.projected_type_member(ty)
                    && self.is_current_source_symbol(member)
                    && matches!(self.store.symbols.info(member), SymbolInfo::Missing)
                {
                    self.complete_symbol_inner(member, info_journal)?;
                }
            }
            // Complete missing source class signatures before deciding whether the argument needs a conversion.
            let mut relation = self.conforms(actual, expected_type);
            if matches!(relation, Err(TypeRelationError::ClassInfoUnavailable {
                symbol, state: crate::types::SymbolInfoState::Missing,
            }) if self.is_current_source_symbol(symbol))
            {
                let mut seen = HashSet::new();
                self.complete_relation_type(actual, info_journal, &mut seen, 0)?;
                self.complete_relation_type(expected_type, info_journal, &mut seen, 0)?;
                relation = self.conforms(actual, expected_type);
            }
            match relation {
                Ok(true) => {}
                Ok(false)
                    if is_constructor_application
                        && self.constructor_argument_types_equivalent(
                            actual,
                            parameter.ty,
                            info_journal,
                            0,
                        )? => {}
                Ok(false) => {
                    argument = self
                        .try_implicit_conversion(
                            *argument_tree,
                            argument,
                            actual,
                            expected_type,
                            context,
                            info_journal,
                        )?
                        .ok_or_else(|| {
                            TyperError::argument_type_mismatch(
                                self.store,
                                self.source,
                                tree_index,
                                written,
                                actual,
                                expected_type,
                            )
                        })?;
                }
                Err(error) => {
                    return Err(TyperError::ApplicationArgumentConformanceUnsupported {
                        source: self.source,
                        tree_index,
                        argument_index: written,
                        argument_tree: Some(*argument_tree),
                        actual,
                        expected: expected_type,
                        error: Box::new(error),
                        types: Box::new(crate::TypeComparisonTypes::capture(
                            self.store,
                            actual,
                            expected_type,
                        )),
                    });
                }
            }
            if *argument_tree != argument_trees[written] {
                self.record_typed_child(argument_trees[written], argument, new_mappings)?;
            }
            arguments.push(argument);
        }
        arguments.extend(defaults);
        if application_kind == ApplyKind::Regular
            && method.kind == MethodKind::Implicit
            && let Some(span) = argument_trees
                .first()
                .and_then(|tree| self.arena.get(*tree).position)
                .or(position)
        {
            self.diagnostics.push(TyperDiagnostic::with_issue(
                dotty_core::DiagnosticSeverity::Warning,
                span.span().range(),
                TyperWarning::ImplicitClauseWithoutUsing,
            ));
        }
        let call = if method.kind != MethodKind::Plain {
            self.finish_contextual_call(
                function,
                callable,
                method.result,
                arguments,
                application_kind,
                position,
                tree_index,
            )?
        } else {
            TypedAstBuilder::new(&mut self.typed_arena, &self.store.types).apply_with_kind(
                function,
                arguments,
                application_kind,
                method.result,
                position,
            )
        };
        // Compute dependent result paths before lifting strict operands.
        if let Some(slots) = &named
            && slots
                .iter()
                .enumerate()
                .any(|(i, a)| a.as_ref().is_some_and(|a| i != a.written))
        {
            self.order_named_operands(
                call,
                slots,
                &method,
                &mut shared,
                context,
                tree_index,
                info_journal,
            )?;
        }
        let root = self.bind_default_operands(shared, call, position);
        if application_kind == ApplyKind::Regular && (named.is_some() || !defaulted.is_empty()) {
            let mut formals: Vec<_> = (0..argument_trees.len()).collect();
            if let Some(slots) = named {
                for (formal, argument) in slots.iter().enumerate() {
                    if let Some(argument) = argument {
                        formals[argument.written] = formal;
                    }
                }
            }
            self.typed_index.record_call_binding(
                root,
                dotty_core::NamedCallBinding {
                    function: original_function,
                    written_to_formal: formals.into(),
                    defaulted: defaulted.into(),
                },
            );
        }
        if let Some(instantiation) = instantiation {
            self.typed_index
                .record_method_instantiation(original_function, instantiation);
        }
        Ok(root)
    }

    pub(in crate::typer) fn type_type_application(
        &mut self,
        tree: TreeId<Untyped>,
        application: dotty_core::ast::TypeApply<Untyped>,
        position: Option<SourceSpan>,
        context: ExpressionContext,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
        new_mappings: &mut Vec<(SourceId, TreeId<Untyped>)>,
    ) -> Result<TreeId<Typed>, TyperError> {
        // Type application still needs the callable method reference; Java
        // nullary value adaptation happens only after explicit type arguments
        // have been applied.
        let function = match self.type_expression_inner(
            application.function,
            context,
            info_journal,
            new_mappings,
        ) {
            Ok(function) => function,
            Err(TyperError::OverloadedReferenceDeferred { .. })
            | Err(TyperError::OverloadedSelectionDeferred { .. }) => {
                return Err(TyperError::OverloadedTypeApplicationDeferred {
                    source: self.source,
                    tree_index: tree.index(),
                });
            }
            Err(error) => return Err(error),
        };
        let function_type = self.typed_arena.get(function).ty;
        let callable = self.widen_expression_type_journaled(function_type, info_journal, 0)?;
        let poly = match self.store.types.try_get(callable) {
            Some(Type::Poly(poly)) => poly.clone(),
            _ => {
                return Err(TyperError::ExplicitTypeApplicationCalleeNotPoly {
                    source: self.source,
                    tree_index: tree.index(),
                    ty: callable,
                });
            }
        };

        let mut type_arguments = Vec::with_capacity(application.args.len());
        for argument in &application.args {
            type_arguments.push(self.type_of_tpt_inner_journaled(
                *argument,
                context.lexical,
                info_journal,
            )?);
        }
        if type_arguments.len() != poly.params.len() {
            return Err(TyperError::ExplicitTypeApplicationArityMismatch {
                source: self.source,
                tree_index: tree.index(),
                expected: poly.params.len(),
                actual: type_arguments.len(),
            });
        }

        let instantiated =
            dotty_core::types::instantiate_poly(self.store, callable, &type_arguments)
                .map_err(TyperError::PolyInstantiation)?;
        for (parameter_index, (argument, bounds)) in type_arguments
            .iter()
            .copied()
            .zip(instantiated.bounds.iter().copied())
            .enumerate()
        {
            self.check_explicit_type_argument_bounds(
                argument,
                bounds,
                parameter_index,
                tree.index(),
                info_journal,
            )?;
        }

        let mut typed_type_arguments = Vec::with_capacity(application.args.len());
        for (source_argument, type_argument) in application
            .args
            .iter()
            .copied()
            .zip(type_arguments.iter().copied())
        {
            typed_type_arguments.push(self.reify_type_argument(
                source_argument,
                type_argument,
                new_mappings,
            )?);
        }
        let callee = TypedAstBuilder::new(&mut self.typed_arena, &self.store.types).type_apply(
            function,
            typed_type_arguments,
            instantiated.result,
            position,
        );
        self.typed_index.record_method_instantiation(
            callee,
            dotty_core::MethodInstantiation {
                function,
                binder: callable,
                arguments: type_arguments.into_boxed_slice(),
                callable: instantiated.result,
                origin: dotty_core::TypeArgumentOrigin::Explicit,
            },
        );
        Ok(callee)
    }
}
