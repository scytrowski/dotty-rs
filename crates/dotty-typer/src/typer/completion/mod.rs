//! Declaration completion orchestration and shared completion helpers.

use super::*;

mod case_class_apply;
mod case_class_copy;
mod constructors;
mod declarations;
mod default_getters;
mod given_factory;
mod local_methods;
mod methods;

pub(super) const MAX_INFERRED_FIELD_TYPE_COMPLETION_DEPTH: usize = 64;

/// Outcome of an atomic attempt to complete a source signature.
#[must_use = "a blocked signature needs its dependency completed before retrying"]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignatureCompletion {
    /// The declaration's complete semantic type in this session.
    Complete(TypeId),
    /// Complete this declaration in its owning source, then retry the original request.
    BlockedOn(SymbolId),
}

impl SourceTyper<'_> {
    /// Attempts the same declaration completion as [`Self::complete_symbol`].
    ///
    /// After rollback, a missing method or public field signature or, during class header
    /// completion, a missing class header from another source can be returned
    /// as [`SignatureCompletion::BlockedOn`]. `in_batch` identifies declarations
    /// the caller can schedule in this session. Dependencies outside that set
    /// and other typing failures retain their original errors. The caller
    /// chooses retry order and detects cycles between sources. A canonical method
    /// whose inferred result is withheld by `SourceSemanticIndex::body_is_unavailable`
    /// may also block within this source; the caller must classify that terminal
    /// availability cause rather than retrying it as a recursive cycle.
    pub fn try_complete_signature(
        &mut self,
        symbol: SymbolId,
        in_batch: impl FnOnce(SymbolId) -> bool,
    ) -> Result<SignatureCompletion, TyperError> {
        self.try_complete_signature_with(symbol, in_batch, |_| Ok(()))
    }

    /// Finishes this driver by atomically merging its source-to-typed mappings
    /// into a same-session index on completion. A conflicting mapping rolls
    /// back the completion. The arena is returned for every outcome.
    pub fn try_complete_signature_into(
        mut self,
        symbol: SymbolId,
        in_batch: impl FnOnce(SymbolId) -> bool,
        bindings: &mut SourceTypedIndex,
    ) -> (AstArena<Typed>, Result<SignatureCompletion, TyperError>) {
        let result = self.try_complete_signature_with(symbol, in_batch, |index| {
            bindings.merge(std::mem::take(index)).map_err(|e| {
                TyperError::ConflictingTypedExpression {
                    source: e.source,
                    tree_index: e.untyped.index(),
                    existing: e.existing.index(),
                    attempted: e.attempted.index(),
                }
            })
        });
        (self.into_typed_ast(), result)
    }

    pub(super) fn try_complete_signature_with(
        &mut self,
        symbol: SymbolId,
        in_batch: impl FnOnce(SymbolId) -> bool,
        publish: impl FnOnce(&mut SourceTypedIndex) -> Result<(), TyperError>,
    ) -> Result<SignatureCompletion, TyperError> {
        let error = match self.complete_symbol_with(symbol, publish) {
            Ok(ty) => return Ok(SignatureCompletion::Complete(ty)),
            Err(error) => error,
        };
        let dependency = match error {
            TyperError::MemberTypeUnavailable { symbol }
            | TyperError::NewClassInfoUnavailable { symbol } => symbol,
            _ => return Err(error),
        };
        if !self.store.symbols.contains(dependency) {
            return Err(error);
        }
        let declaration = self.store.symbols.get(dependency);
        let schedulable = match error {
            TyperError::MemberTypeUnavailable { .. } => {
                declaration.kind == SymbolKind::Method
                    || (declaration.kind == SymbolKind::Field
                        && declaration.visibility == Visibility::Public)
            }
            TyperError::NewClassInfoUnavailable { .. } => {
                self.store.symbols.get(symbol).kind == SymbolKind::Class
                    && declaration.kind == SymbolKind::Class
            }
            _ => false,
        };
        if schedulable
            && matches!(declaration.origin, SymbolOrigin::Source(source) if source != self.source || self.index.body_is_unavailable(dependency))
            && matches!(declaration.info, SymbolInfo::Missing)
            && in_batch(dependency)
        {
            return Ok(SignatureCompletion::BlockedOn(dependency));
        }
        Err(error)
    }

    /// Completes a source declaration, rolling back this call's mutations on failure.
    ///
    /// Source classes, traits, and module classes publish [`Type::ClassInfo`]
    /// using the declaration scope recorded in the source semantic index.
    /// Class-like symbols receive the canonical `java.lang.Object` parent when
    /// no real class parent is present. Scala 3.9 TASTy also records `Object`
    /// as the parent of a trait with no explicit parent.
    pub fn complete_symbol(&mut self, symbol: SymbolId) -> Result<TypeId, TyperError> {
        self.complete_symbol_with(symbol, |_| Ok(()))
    }

    fn complete_symbol_with(
        &mut self,
        symbol: SymbolId,
        publish: impl FnOnce(&mut SourceTypedIndex) -> Result<(), TyperError>,
    ) -> Result<TypeId, TyperError> {
        self.run_atomic(|typer, info_journal| {
            if !typer.store.symbols.contains(symbol) {
                return Err(TyperError::UnknownSymbol { symbol });
            }
            let ty = match *typer.store.symbols.info(symbol) {
                SymbolInfo::Complete(ty) => {
                    if matches!(
                        typer.store.symbols.get(symbol).kind,
                        SymbolKind::Class | SymbolKind::Trait | SymbolKind::ModuleClass
                    ) {
                        typer.validate_existing_class_info(symbol, ty)?;
                    }
                    if typer.store.symbols.get(symbol).kind == SymbolKind::Class {
                        typer.validate_completed_source_case_class_product1(
                            symbol,
                            ty,
                            info_journal,
                        )?;
                    }
                    ty
                }
                SymbolInfo::Missing => typer.complete_symbol_inner(symbol, info_journal)?,
                SymbolInfo::Deferred(_) => {
                    return Err(TyperError::DeferredSymbolCompletion { symbol });
                }
                SymbolInfo::Error => return Err(TyperError::SymbolAlreadyErrored { symbol }),
            };
            publish(&mut typer.typed_index)?;
            Ok(ty)
        })
    }

    pub(super) fn complete_symbol_inner(
        &mut self,
        symbol: SymbolId,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
    ) -> Result<TypeId, TyperError> {
        self.poll_cancellation()?;
        if self.index.body_is_unavailable(symbol)
            && let Some(SourceDefinition::Canonical { source, tree }) =
                self.index.definition_of(symbol)
            && source == self.source
            && matches!(self.arena.try_get(tree).map(|n| &n.kind), Some(TreeKind::DefDef(def))
                if matches!(self.arena.try_get(def.tpt).map(|n| &n.kind), Some(TreeKind::TypeTree(_))))
        {
            return Err(TyperError::MemberTypeUnavailable { symbol });
        }
        // File owners have a declaration scope but no source template.
        if self.is_source_package_wrapper(symbol) {
            return self.complete_synthetic_module_class(symbol, info_journal);
        }
        let getter_projection = self.contextual_getter_source(symbol).is_some()
            || self
                .store
                .symbols
                .owner(symbol)
                .is_some_and(|owner| self.contextual_getter_source(owner).is_some());
        if self.is_context_bound_or_given_parameter_copy(symbol) || getter_projection {
            // Constructor and factory binders share syntax with the canonical
            // class declaration. Project each copy in its own lexical scope
            // without publishing those types under the shared source tree.
            let canonical = std::mem::take(&mut self.type_index);
            let result = self.complete_symbol_inner_body(symbol, info_journal);
            self.type_index = canonical;
            return result;
        }
        if let Some(method) = self.generated_case_class_apply_owner_for_parameter(symbol) {
            self.complete_symbol_inner(method, info_journal)?;
            if let SymbolInfo::Complete(info) = *self.store.symbols.info(symbol) {
                return Ok(info);
            }
            return Err(TyperError::DeclarationContextMissing { symbol });
        }
        if let Some(owner) = self.source_case_class_product_selector_owner(symbol) {
            self.complete_symbol_inner(owner, info_journal)?;
            if let SymbolInfo::Complete(info) = *self.store.symbols.info(symbol) {
                return Ok(info);
            }
            return Err(TyperError::DeclarationContextMissing { symbol });
        }
        let inferred_field = if self.store.symbols.contains(symbol) {
            let field = self.store.symbols.get(symbol);
            let eligible_owner = field.owner.is_some_and(|owner| {
                self.store.symbols.contains(owner)
                    && self.store.symbols.get(owner).kind == SymbolKind::Class
            });
            let eligible_flags = !field.flags.contains(SymbolFlags::INLINE)
                && !field.flags.contains(SymbolFlags::GIVEN)
                && !field.flags.contains(SymbolFlags::IMPLICIT)
                && !(field.flags.contains(SymbolFlags::LAZY)
                    && field.flags.contains(SymbolFlags::MUTABLE));
            if field.kind == SymbolKind::Field && eligible_owner {
                match self.index.definition_of(symbol) {
                    Some(SourceDefinition::Canonical { source, tree })
                        if source == self.source
                            && self.index.symbol_at(source, tree) == Some(symbol) =>
                    {
                        let inferred_shape =
                            self.arena.try_get(tree).and_then(|node| match &node.kind {
                                TreeKind::ValDef(definition) if definition.rhs.is_some() => self
                                    .arena
                                    .try_get(definition.tpt)
                                    .filter(|node| matches!(node.kind, TreeKind::TypeTree(_)))
                                    .map(|_| {
                                        definition
                                            .metadata
                                            .modifiers
                                            .contains(&dotty_core::ast::Modifier::Var)
                                    }),
                                _ => None,
                            });
                        if let Some(source_mutable) = inferred_shape {
                            let semantic_mutable = field.flags.contains(SymbolFlags::MUTABLE);
                            if source_mutable != semantic_mutable {
                                return Err(TyperError::FieldMutabilityMismatch {
                                    symbol,
                                    source,
                                    tree_index: tree.index(),
                                    source_mutable,
                                    semantic_mutable,
                                });
                            }
                            eligible_flags.then_some((source, tree))
                        } else {
                            None
                        }
                    }
                    _ => None,
                }
            } else {
                None
            }
        } else {
            None
        };
        if let Some((source, tree)) = inferred_field {
            return self.with_inferred_field_type(symbol, source, tree.index(), |typer| {
                typer.complete_inferred_field_type(symbol, source, tree, info_journal)
            });
        }
        self.complete_symbol_inner_body(symbol, info_journal)
    }

    fn generated_case_class_apply_owner_for_parameter(&self, symbol: SymbolId) -> Option<SymbolId> {
        let parameter = self.store.symbols.get(symbol);
        if parameter.kind != SymbolKind::Parameter {
            return None;
        }
        let method = parameter.owner?;
        let (source, parameter_tree) = self.source_tree_for_symbol(symbol)?;
        let (method_source, class_tree) = self.source_tree_for_symbol(method)?;
        if source != self.source
            || method_source != source
            || self
                .generated_case_class_for_factory(method, source, class_tree)
                .is_none()
            || self.index.derived_symbol_at(method, source, parameter_tree) != Some(symbol)
        {
            return None;
        }
        let TreeKind::TypeDef(class_definition) = &self.arena.try_get(class_tree)?.kind else {
            return None;
        };
        let TreeKind::Template(template) = &self.arena.try_get(class_definition.rhs)?.kind else {
            return None;
        };
        let TreeKind::DefDef(constructor) = &self.arena.try_get(template.constructor)?.kind else {
            return None;
        };
        constructor
            .value_param_clauses
            .iter()
            .flatten()
            .copied()
            .chain(constructor.context_bound_trees(self.arena))
            .any(|tree| tree == parameter_tree)
            .then_some(method)
    }

    fn complete_inferred_field_type(
        &mut self,
        field: SymbolId,
        source: SourceId,
        field_tree: TreeId<Untyped>,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
    ) -> Result<TypeId, TyperError> {
        let Some(node) = self.arena.try_get(field_tree) else {
            return Err(TyperError::TreeOutsideArena {
                source,
                tree_index: field_tree.index(),
            });
        };
        let TreeKind::ValDef(definition) = &node.kind else {
            return Err(TyperError::SymbolSourceKindMismatch {
                source,
                tree_index: field_tree.index(),
                symbol: field,
                kind: SymbolKind::Field,
            });
        };
        let rhs = definition.rhs.ok_or(TyperError::MalformedSourceAst {
            source,
            tree_index: field_tree.index(),
            symbol: field,
            kind: SymbolKind::Field,
        })?;
        let inferred_tpt = definition.tpt;
        let context = self.field_initializer_context_for(field)?;
        let mut new_mappings = Vec::new();
        let typed_rhs =
            self.type_value_expression_inner(rhs, context, info_journal, &mut new_mappings)?;
        let rhs_type = self.typed_arena.get(typed_rhs).ty;
        let inferred = self.widen_expression_type_journaled(rhs_type, info_journal, 0)?;
        // Keep executable formals in the RHS, but class-owned parameters in
        // the field signature so receiver substitution can specialize it.
        let inferred = self.inferred_field_type_in_class(field, inferred, field_tree)?;
        if !self.is_valid_inferred_value_type(inferred) {
            return Err(TyperError::InvalidInferredFieldType {
                field,
                source,
                tree_index: field_tree.index(),
                inferred,
            });
        }
        match self.type_index.type_at(source, inferred_tpt) {
            Some(existing) if existing == inferred => {}
            Some(existing) => {
                return Err(TyperError::DuplicateSourceTypeCacheEntry {
                    source,
                    tree_index: inferred_tpt.index(),
                    existing,
                    attempted: inferred,
                });
            }
            None => {
                self.type_index
                    .insert(source, inferred_tpt, inferred)
                    .map_err(|existing| TyperError::DuplicateSourceTypeCacheEntry {
                        source,
                        tree_index: inferred_tpt.index(),
                        existing,
                        attempted: inferred,
                    })?;
            }
        }

        let previous = *self.store.symbols.info(field);
        info_journal.push((field, previous));
        self.store
            .symbols
            .set_info(field, SymbolInfo::Complete(inferred));
        Ok(inferred)
    }

    fn inferred_field_type_in_class(
        &mut self,
        field: SymbolId,
        inferred: TypeId,
        tree: TreeId<Untyped>,
    ) -> Result<TypeId, TyperError> {
        let Some(class) = self.store.symbols.owner(field) else {
            return Ok(inferred);
        };
        let Some(primary) = self.store.source_primary_constructor(class) else {
            return Ok(inferred);
        };
        let Some(parameters) = self.store.source_class_type_parameters(class) else {
            return Ok(inferred);
        };
        let pairs = primary
            .type_parameters
            .iter()
            .copied()
            .zip(parameters.iter().map(|parameter| parameter.symbol))
            .collect::<Vec<_>>();
        if pairs.is_empty() {
            return Ok(inferred);
        }
        let substitutions = pairs
            .into_iter()
            .map(|(constructor, class)| {
                let replacement = self.store.types.alloc(Type::TypeRef {
                    prefix: self.definitions.no_prefix,
                    target: TypeRefTarget::Symbol(class),
                });
                (constructor, replacement)
            })
            .collect::<Vec<_>>();
        dotty_core::types::substitute_type_symbols(self.store, inferred, &substitutions).map_err(
            |error| TyperError::TypeRebinding {
                source: self.source,
                tree_index: tree.index(),
                error,
            },
        )
    }

    pub(super) fn with_inferred_field_type<T>(
        &mut self,
        symbol: SymbolId,
        source: SourceId,
        tree_index: u32,
        operation: impl FnOnce(&mut Self) -> Result<T, TyperError>,
    ) -> Result<T, TyperError> {
        if self.inferred_field_types_in_progress.contains(&symbol) {
            return Err(TyperError::RecursiveInferredFieldType {
                symbol,
                source,
                tree_index,
            });
        }
        if self.inferred_field_types_in_progress.len() >= MAX_INFERRED_FIELD_TYPE_COMPLETION_DEPTH {
            return Err(TyperError::InferredFieldTypeDepthExceeded {
                symbol,
                source,
                tree_index,
                max_depth: MAX_INFERRED_FIELD_TYPE_COMPLETION_DEPTH,
            });
        }
        self.inferred_field_types_in_progress.insert(symbol);
        let result = operation(self);
        self.inferred_field_types_in_progress.remove(&symbol);
        result
    }

    fn complete_symbol_inner_body(
        &mut self,
        symbol: SymbolId,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
    ) -> Result<TypeId, TyperError> {
        let kind = self.store.symbols.get(symbol).kind;
        let (source, tree) = self
            .source_tree_for_symbol(symbol)
            .ok_or(TyperError::SourceProvenanceMissing { symbol })?;
        if source != self.source {
            return Err(TyperError::SourceProvenanceMissing { symbol });
        }
        if self.index.declaration_context_of(symbol).is_none()
            && self.method_declaration_context(symbol).is_none()
            && self.parameter_source_context(symbol).is_none()
        {
            return Err(TyperError::DeclarationContextMissing { symbol });
        }

        let Some(source_tree) = self.arena.try_get(tree) else {
            return Err(TyperError::TreeOutsideArena {
                source,
                tree_index: tree.index(),
            });
        };
        let type_tree = match (kind, &source_tree.kind) {
            (
                SymbolKind::Field
                | SymbolKind::Value
                | SymbolKind::Variable
                | SymbolKind::Parameter,
                TreeKind::ValDef(definition),
            ) => Some(definition.tpt),
            (
                SymbolKind::Parameter | SymbolKind::Field,
                TreeKind::PhaseSpecific(UntypedNode::ContextBoundTypeTree(_)),
            ) => Some(tree),
            (SymbolKind::Method, TreeKind::ValDef(_))
                if self.contextual_getter_source(symbol).is_some() =>
            {
                None
            }
            (SymbolKind::Method | SymbolKind::Constructor, TreeKind::DefDef(_)) => None,
            (
                SymbolKind::TypeParameter
                | SymbolKind::TypeAlias
                | SymbolKind::Class
                | SymbolKind::Trait,
                TreeKind::TypeDef(_),
            ) => None,
            (SymbolKind::ModuleClass, TreeKind::TypeDef(_))
                if self
                    .generated_case_class_for_companion_module_class(symbol, source, tree)
                    .is_some() =>
            {
                None
            }
            (SymbolKind::Method, TreeKind::TypeDef(_))
                if self.structural_given_class(symbol, tree).is_some()
                    || self.copy_default_field(symbol).is_some() =>
            {
                None
            }
            (SymbolKind::Method, TreeKind::TypeDef(_))
                if self
                    .generated_case_class_for_factory(symbol, source, tree)
                    .is_some() =>
            {
                None
            }
            (SymbolKind::Method, TreeKind::TypeDef(_))
                if self
                    .generated_case_class_for_unapply(symbol, source, tree)
                    .is_some() =>
            {
                None
            }
            // Namer records both object term and derived module class against
            // the original parser-only `ModuleDef`; keep their semantic
            // dispatch distinct even though their source tree is shared.
            (
                SymbolKind::Object | SymbolKind::ModuleClass,
                TreeKind::PhaseSpecific(dotty_core::ast::UntypedNode::ModuleDef(_)),
            ) => None,
            _ => {
                return Err(TyperError::SymbolSourceKindMismatch {
                    source,
                    tree_index: tree.index(),
                    symbol,
                    kind,
                });
            }
        };
        let type_definition_rhs = match &source_tree.kind {
            TreeKind::TypeDef(definition) => Some(definition.rhs),
            _ => None,
        };
        let method_definition = match &source_tree.kind {
            TreeKind::DefDef(definition) => Some(definition.clone()),
            _ => None,
        };

        match kind {
            SymbolKind::Field
            | SymbolKind::Value
            | SymbolKind::Variable
            | SymbolKind::Parameter => {
                let Some(tpt) = type_tree else {
                    return Err(TyperError::MalformedSourceAst {
                        source,
                        tree_index: tree.index(),
                        symbol,
                        kind,
                    });
                };
                if kind == SymbolKind::Parameter
                    && matches!(
                        self.arena.try_get(tpt).map(|node| &node.kind),
                        Some(TreeKind::PhaseSpecific(UntypedNode::PostfixOp(postfix)))
                            if self.store.names.resolve(postfix.op.text()) == "*"
                    )
                    && self.signature_parameter_in_progress != Some(symbol)
                {
                    return Err(TyperError::RepeatedParameterSignatureContextMissing {
                        parameter: symbol,
                        parameter_tree_index: tree.index(),
                    });
                }
                let context = self
                    .parameter_source_context(symbol)
                    .ok_or(TyperError::DeclarationContextMissing { symbol })?;
                let ty = if kind == SymbolKind::Parameter {
                    self.type_of_parameter_tpt_inner_journaled(tpt, context, info_journal)?
                } else {
                    self.type_of_tpt_inner_journaled(tpt, context, info_journal)?
                };
                let previous = *self.store.symbols.info(symbol);
                info_journal.push((symbol, previous));
                self.store
                    .symbols
                    .set_info(symbol, SymbolInfo::Complete(ty));
                Ok(ty)
            }
            SymbolKind::TypeParameter => {
                let rhs = type_definition_rhs.ok_or(TyperError::SymbolSourceKindMismatch {
                    source,
                    tree_index: tree.index(),
                    symbol,
                    kind,
                })?;
                let context = self
                    .index
                    .declaration_context_of(symbol)
                    .or_else(|| self.local_methods.type_parameter_context(symbol))
                    .ok_or(TyperError::DeclarationContextMissing { symbol })?;
                self.complete_type_parameter(symbol, rhs, context, info_journal)
            }
            SymbolKind::TypeAlias => {
                let rhs = type_definition_rhs.ok_or(TyperError::SymbolSourceKindMismatch {
                    source,
                    tree_index: tree.index(),
                    symbol,
                    kind,
                })?;
                let context = self
                    .index
                    .declaration_context_of(symbol)
                    .ok_or(TyperError::DeclarationContextMissing { symbol })?;
                self.complete_type_alias(symbol, rhs, tree.index(), context, info_journal)
            }
            SymbolKind::Method => {
                let info = if let Some((method, param, preceding)) =
                    self.contextual_getter_source(symbol)
                {
                    self.complete_contextual_getter(symbol, method, param, preceding, info_journal)?
                } else if let Some((field, ctor)) = self.copy_default_field(symbol) {
                    let parameters = self.type_parameter_specs(
                        symbol,
                        &ctor.type_params,
                        true,
                        info_journal,
                        tree.index(),
                        0,
                    )?;
                    let ty = self.complete_signature_parameter(field, info_journal)?;
                    self.bind_method_clauses(
                        vec![MethodClauseSpec::Types(parameters)],
                        ty,
                        tree.index(),
                    )?
                } else if let Some(class) = self.structural_given_class(symbol, tree) {
                    self.complete_structural_given_factory(symbol, class, tree, info_journal)?
                } else if let Some(class) =
                    self.generated_case_class_for_factory(symbol, source, tree)
                {
                    self.complete_generated_case_class_factory_signature(
                        symbol,
                        class,
                        source,
                        tree,
                        info_journal,
                    )?
                } else if let Some(class) =
                    self.generated_case_class_for_unapply(symbol, source, tree)
                {
                    self.complete_generated_case_class_unapply_signature(
                        symbol,
                        class,
                        source,
                        tree,
                        info_journal,
                    )?
                } else {
                    let definition =
                        method_definition.ok_or(TyperError::SymbolSourceKindMismatch {
                            source,
                            tree_index: tree.index(),
                            symbol,
                            kind,
                        })?;
                    if self.local_methods.contains_symbol(symbol) {
                        self.complete_local_method_signature(
                            symbol,
                            tree.index(),
                            &definition,
                            info_journal,
                        )?
                    } else {
                        self.complete_method_signature(
                            symbol,
                            tree.index(),
                            &definition,
                            info_journal,
                        )?
                    }
                };
                let previous = *self.store.symbols.info(symbol);
                info_journal.push((symbol, previous));
                self.store
                    .symbols
                    .set_info(symbol, SymbolInfo::Complete(info));
                Ok(info)
            }
            SymbolKind::Constructor => {
                let definition = method_definition.ok_or(TyperError::SymbolSourceKindMismatch {
                    source,
                    tree_index: tree.index(),
                    symbol,
                    kind,
                })?;
                let info =
                    self.complete_constructor_signature(symbol, tree, &definition, info_journal)?;
                let previous = *self.store.symbols.info(symbol);
                info_journal.push((symbol, previous));
                self.store
                    .symbols
                    .set_info(symbol, SymbolInfo::Complete(info));
                Ok(info)
            }
            SymbolKind::Class | SymbolKind::Trait | SymbolKind::ModuleClass => {
                self.complete_class_info(symbol, kind, tree, info_journal)
            }
            SymbolKind::Object => Err(TyperError::UnsupportedSymbolCompletion { symbol, kind }),
            SymbolKind::Package | SymbolKind::Local => {
                Err(TyperError::UnsupportedSymbolCompletion { symbol, kind })
            }
        }
    }

    pub(super) fn complete_signature_parameter(
        &mut self,
        symbol: SymbolId,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
    ) -> Result<TypeId, TyperError> {
        if !self.store.symbols.contains(symbol) {
            return Err(TyperError::UnknownSymbol { symbol });
        }
        match *self.store.symbols.info(symbol) {
            SymbolInfo::Complete(ty) => Ok(ty),
            SymbolInfo::Missing => self.complete_symbol_inner(symbol, info_journal),
            SymbolInfo::Deferred(_) => Err(TyperError::DeferredSymbolCompletion { symbol }),
            SymbolInfo::Error => Err(TyperError::SymbolAlreadyErrored { symbol }),
        }
    }

    pub(super) fn complete_method_parameter_for_signature(
        &mut self,
        symbol: SymbolId,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
    ) -> Result<TypeId, TyperError> {
        let previous = self.signature_parameter_in_progress.replace(symbol);
        let result = self.complete_signature_parameter(symbol, info_journal);
        self.signature_parameter_in_progress = previous;
        result
    }

    fn is_context_bound_or_given_parameter_copy(&self, symbol: SymbolId) -> bool {
        let entry = self.store.symbols.get(symbol);
        if !matches!(
            entry.kind,
            SymbolKind::TypeParameter | SymbolKind::Parameter
        ) {
            return false;
        }
        let Some(method) = entry.owner else {
            return false;
        };
        let Some(SourceDefinition::Derived { source, .. }) = self.index.definition_of(symbol)
        else {
            return false;
        };
        if source != self.source {
            return false;
        }
        if self.store.symbols.get(method).kind == SymbolKind::Constructor {
            if self.store.symbols.owner(method).is_some_and(|class| {
                self.store
                    .symbols
                    .get(class)
                    .flags
                    .contains(SymbolFlags::GIVEN)
            }) {
                return true;
            }
            let Some(SourceDefinition::Canonical { tree, .. }) = self.index.definition_of(method)
            else {
                return false;
            };
            let Some(TreeKind::DefDef(ctor)) = self.arena.try_get(tree).map(|n| &n.kind) else {
                return false;
            };
            return ctor
                .context_bound_trees(self.arena)
                .next()
                .is_some_and(|bound| {
                    self.index
                        .derived_symbol_at(method, self.source, bound)
                        .is_some()
                });
        }
        let Some(SourceDefinition::Derived { source, tree }) = self.index.definition_of(method)
        else {
            return false;
        };
        source == self.source && self.structural_given_class(method, tree).is_some()
    }

    pub(super) fn source_tree_for_symbol(
        &self,
        symbol: SymbolId,
    ) -> Option<(SourceId, TreeId<Untyped>)> {
        self.local_methods
            .definition(symbol)
            .or_else(|| self.local_methods.parameter_definition(symbol))
            .or_else(|| self.local_methods.type_parameter_definition(symbol))
            .or_else(|| {
                self.index
                    .definition_of(symbol)
                    .map(|definition| match definition {
                        SourceDefinition::Canonical { source, tree }
                        | SourceDefinition::Derived { source, tree } => (source, tree),
                    })
            })
    }
}
