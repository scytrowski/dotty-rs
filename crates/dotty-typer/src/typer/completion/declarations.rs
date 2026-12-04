//! Completion of fields, type parameters, aliases, and class metadata.

use super::*;

impl SourceTyper<'_> {
    pub(super) fn generated_case_class_for_companion_module_class(
        &self,
        module_class: SymbolId,
        source: SourceId,
        tree: TreeId<Untyped>,
    ) -> Option<SymbolId> {
        let module_symbol = self.store.symbols.get(module_class);
        let owner = module_symbol.owner?;
        if module_symbol.kind != SymbolKind::ModuleClass
            || module_symbol.origin != SymbolOrigin::Synthetic
            || module_symbol.owner != Some(owner)
            || self.index.definition_of(module_class)
                != Some(SourceDefinition::Derived { source, tree })
            || source != self.source
            || self.index.derived_symbol_at(owner, source, tree) != Some(module_class)
        {
            return None;
        }
        let class = self.index.symbol_at(source, tree)?;
        if self.index.definition_of(class) != Some(SourceDefinition::Canonical { source, tree }) {
            return None;
        }
        let class_symbol = self.store.symbols.get(class);
        if class_symbol.kind != SymbolKind::Class
            || !class_symbol.flags.contains(SymbolFlags::CASE)
            || class_symbol.origin != SymbolOrigin::Source(source)
            || class_symbol.owner != Some(owner)
        {
            return None;
        }
        let object = class_symbol.links.companion?;
        if !self.store.symbols.contains(object) {
            return None;
        }
        let object_symbol = self.store.symbols.get(object);
        if object_symbol.kind != SymbolKind::Object
            || object_symbol.origin != SymbolOrigin::Synthetic
            || object_symbol.owner != Some(owner)
            || object_symbol.links.companion != Some(class)
            || !matches!(
                self.arena.try_get(tree).map(|node| &node.kind),
                Some(TreeKind::TypeDef(definition))
                    if definition.metadata.modifiers.contains(&dotty_core::ast::Modifier::Case)
                        && !definition
                            .metadata
                            .modifiers
                            .contains(&dotty_core::ast::Modifier::Abstract)
            )
        {
            return None;
        }
        self.index.scope_of(module_class)?;
        Some(class)
    }

    pub(in crate::typer) fn validate_existing_class_info(
        &self,
        symbol: SymbolId,
        ty: TypeId,
    ) -> Result<(), TyperError> {
        let expected_scope = if self.index.definition_of(symbol).is_some()
            || self.is_source_package_wrapper(symbol)
        {
            Some(
                self.index
                    .scope_of(symbol)
                    .ok_or(TyperError::MissingClassScope { symbol })?,
            )
        } else {
            None
        };
        match self.store.types.try_get(ty) {
            Some(Type::ClassInfo(info))
                if info.class == symbol
                    && info.prefix == self.definitions.no_prefix
                    && expected_scope.is_none_or(|scope| info.declarations == scope)
                    && self.store.scopes.contains(info.declarations)
                    && self.store.scopes.get(info.declarations).owner == Some(symbol) =>
            {
                Ok(())
            }
            _ => Err(TyperError::MalformedClassInfo { symbol, info: ty }),
        }
    }

    pub(in crate::typer) fn synthetic_module_scope(
        &self,
        symbol: SymbolId,
    ) -> Result<ScopeId, TyperError> {
        self.index
            .scope_of(symbol)
            .filter(|scope| {
                self.store.scopes.contains(*scope)
                    && self.store.scopes.get(*scope).owner == Some(symbol)
            })
            .ok_or(TyperError::MissingClassScope { symbol })
    }

    pub(super) fn complete_synthetic_module_class(
        &mut self,
        symbol: SymbolId,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
    ) -> Result<TypeId, TyperError> {
        let declarations = self.synthetic_module_scope(symbol)?;
        let info = self.store.types.alloc(Type::ClassInfo(ClassInfo {
            prefix: self.definitions.no_prefix,
            class: symbol,
            parents: vec![self.definitions.object_type],
            declarations,
            self_type: None,
        }));
        info_journal.push((symbol, *self.store.symbols.info(symbol)));
        self.store
            .symbols
            .set_info(symbol, SymbolInfo::Complete(info));
        Ok(info)
    }

    pub(super) fn complete_class_info(
        &mut self,
        symbol: SymbolId,
        kind: SymbolKind,
        source_tree: TreeId<Untyped>,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
    ) -> Result<TypeId, TyperError> {
        let source_node = self
            .arena
            .try_get(source_tree)
            .ok_or(TyperError::TreeOutsideArena {
                source: self.source,
                tree_index: source_tree.index(),
            })?;
        if kind == SymbolKind::ModuleClass
            && self
                .generated_case_class_for_companion_module_class(symbol, self.source, source_tree)
                .is_some()
        {
            return self.complete_synthetic_module_class(symbol, info_journal);
        }
        let template = match (kind, &source_node.kind) {
            (SymbolKind::Class | SymbolKind::Trait, TreeKind::TypeDef(definition)) => {
                let Some(node) = self.arena.try_get(definition.rhs) else {
                    return Err(TyperError::TreeOutsideArena {
                        source: self.source,
                        tree_index: definition.rhs.index(),
                    });
                };
                let TreeKind::Template(template) = &node.kind else {
                    return Err(TyperError::MalformedSourceAst {
                        source: self.source,
                        tree_index: definition.rhs.index(),
                        symbol,
                        kind,
                    });
                };
                template.clone()
            }
            (SymbolKind::ModuleClass, TreeKind::PhaseSpecific(UntypedNode::ModuleDef(module))) => {
                let Some(node) = self.arena.try_get(module.template) else {
                    return Err(TyperError::TreeOutsideArena {
                        source: self.source,
                        tree_index: module.template.index(),
                    });
                };
                let TreeKind::Template(template) = &node.kind else {
                    return Err(TyperError::MalformedSourceAst {
                        source: self.source,
                        tree_index: module.template.index(),
                        symbol,
                        kind,
                    });
                };
                template.clone()
            }
            _ => {
                return Err(TyperError::SymbolSourceKindMismatch {
                    source: self.source,
                    tree_index: source_tree.index(),
                    symbol,
                    kind,
                });
            }
        };

        let class_context = self
            .index
            .declaration_context_of(symbol)
            .ok_or(TyperError::DeclarationContextMissing { symbol })?;
        let constructor_node =
            self.arena
                .try_get(template.constructor)
                .ok_or(TyperError::TreeOutsideArena {
                    source: self.source,
                    tree_index: template.constructor.index(),
                })?;
        let TreeKind::DefDef(constructor) = &constructor_node.kind else {
            return Err(TyperError::MalformedSourceAst {
                source: self.source,
                tree_index: template.constructor.index(),
                symbol,
                kind,
            });
        };

        let mut type_context = class_context;
        for parameter_tree in &constructor.type_params {
            let Some(parameter_node) = self.arena.try_get(*parameter_tree) else {
                return Err(TyperError::TreeOutsideArena {
                    source: self.source,
                    tree_index: parameter_tree.index(),
                });
            };
            if !matches!(parameter_node.kind, TreeKind::TypeDef(_)) {
                return Err(TyperError::MalformedSourceAst {
                    source: self.source,
                    tree_index: parameter_tree.index(),
                    symbol,
                    kind,
                });
            }
            let parameter = self.index.symbol_at(self.source, *parameter_tree).ok_or(
                TyperError::MethodParameterSymbolMissing {
                    method: symbol,
                    parameter_tree_index: parameter_tree.index(),
                },
            )?;
            if self.store.symbols.get(parameter).kind != SymbolKind::TypeParameter {
                return Err(TyperError::MalformedSourceAst {
                    source: self.source,
                    tree_index: parameter_tree.index(),
                    symbol,
                    kind,
                });
            }
            if self.store.symbols.get(parameter).owner != Some(symbol) {
                return Err(TyperError::MalformedSourceAst {
                    source: self.source,
                    tree_index: parameter_tree.index(),
                    symbol,
                    kind,
                });
            }
            if let Some(context) = self.index.declaration_context_of(parameter) {
                type_context = context;
            }
            self.complete_signature_parameter(parameter, info_journal)?;
        }

        let mut parents = Vec::with_capacity(template.parents.len().max(2));
        for parent in &template.parents {
            parents.push(self.project_parent_type(*parent, type_context, 0, info_journal)?);
        }
        let product_selector =
            self.source_case_class_product_selector(symbol, kind, &template, constructor);
        let source_case_class_trait_parent =
            match (product_selector.as_ref(), template.parents.len()) {
                (Some(selectors), 1) if selectors.len() == 2 => self
                    .try_validate_source_case_class_trait_parent(
                        symbol,
                        parents[0],
                        info_journal,
                    )?,
                (Some(selectors), 1)
                    if selectors.len() == 1
                        && self
                            .source_class_type_parameters(symbol)
                            .is_ok_and(|parameters| parameters.len() == 2) =>
                {
                    None
                }
                (Some(_), 1) => Some(self.validate_source_case_class_trait_parent(
                    symbol,
                    template.parents[0],
                    parents[0],
                    info_journal,
                )?),
                _ => None,
            };
        let mut product_type_to_add = None;
        if let Some(selectors) = product_selector {
            let mut selector_results = Vec::with_capacity(selectors.len());
            for (parameter_tree, selector) in selectors {
                let Some(TreeKind::ValDef(parameter)) =
                    self.arena.try_get(parameter_tree).map(|node| &node.kind)
                else {
                    return Err(TyperError::MalformedSourceAst {
                        source: self.source,
                        tree_index: parameter_tree.index(),
                        symbol,
                        kind,
                    });
                };
                let result =
                    self.type_of_tpt_inner_journaled(parameter.tpt, type_context, info_journal)?;
                selector_results.push((selector, result));
            }
            // Validate both projected source types before publishing either
            // selector, so class-first and selector-first completion agree.
            // Preserve the parentless Int/Boolean pair and admit the bounded
            // recursive pair only when both fields name its direct trait.
            let supported_product2 = selector_results.len() == 2
                && ((template.parents.is_empty()
                    && selector_results[0].1 == self.definitions.int
                    && selector_results[1].1 == self.definitions.boolean)
                    || (template.parents.len() == 1
                        && source_case_class_trait_parent.is_some_and(|parent| {
                            self.is_canonical_source_trait_ref(selector_results[0].1, parent)
                                && self.is_canonical_source_trait_ref(selector_results[1].1, parent)
                        })));
            if selector_results.len() == 2 && !supported_product2 && template.parents.is_empty() {
                return Err(TyperError::UnsupportedProduct2FieldTypes {
                    class: symbol,
                    tree_index: template.constructor.index(),
                });
            }
            if !template.parents.is_empty() && selector_results.len() == 1 {
                let field_type = selector_results[0].1;
                let supported_reference = source_case_class_trait_parent
                    .is_some_and(|parent| self.is_canonical_source_trait_ref(field_type, parent));
                let supported_generic = self
                    .source_case_class_either_parent(symbol, parents[0], info_journal)?
                    .is_some()
                    && matches!(
                        self.store.types.try_get(field_type),
                        Some(Type::TypeRef {
                            target: TypeRefTarget::Symbol(parameter),
                            ..
                        }) if self.source_class_type_parameters(symbol)
                            .is_ok_and(|parameters| parameters.contains(parameter))
                                && self.store.symbols.get(*parameter).owner == Some(symbol)
                    );
                let generic_class = self
                    .source_class_type_parameters(symbol)
                    .is_ok_and(|parameters| parameters.len() == 2);
                if (generic_class && !supported_generic)
                    || (!generic_class
                        && field_type != self.definitions.int
                        && !supported_reference)
                {
                    return Err(TyperError::UnsupportedProduct1FieldType {
                        class: symbol,
                        tree_index: template.constructor.index(),
                    });
                }
            }
            // An unsupported parented Product2 shape remains an ordinary
            // source class. Do not publish either selector or Product
            // ancestry unless both fields independently prove the same
            // canonical parent.
            if selector_results.len() != 2 || supported_product2 {
                for (selector, result) in selector_results {
                    let method_info = self.store.types.alloc(Type::Method(MethodType {
                        params: Vec::new(),
                        result,
                        kind: MethodKind::Plain,
                    }));
                    let previous = *self.store.symbols.info(selector);
                    info_journal.push((selector, previous));
                    self.store
                        .symbols
                        .set_info(selector, SymbolInfo::Complete(method_info));
                }
                product_type_to_add = self.canonical_scala_product_type(source_tree.index())?;
            }
        }
        let first_parent_is_trait = match (parents.first(), template.parents.first()) {
            (Some(parent_type), Some(parent_tree)) => {
                self.parent_is_trait(*parent_type, parent_tree.index(), info_journal)?
            }
            _ => false,
        };
        if parents.is_empty() || first_parent_is_trait {
            parents.insert(0, self.definitions.object_type);
        }
        if let Some(product) = product_type_to_add
            && !parents
                .iter()
                .any(|parent| self.same_class_type(*parent, product))
        {
            parents.push(product);
        }

        let self_type = match template.self_val {
            Some(self_tree) => {
                let Some(node) = self.arena.try_get(self_tree) else {
                    return Err(TyperError::TreeOutsideArena {
                        source: self.source,
                        tree_index: self_tree.index(),
                    });
                };
                let TreeKind::ValDef(self_definition) = &node.kind else {
                    return Err(TyperError::MalformedSourceAst {
                        source: self.source,
                        tree_index: self_tree.index(),
                        symbol,
                        kind,
                    });
                };
                let Some(type_tree) = self.arena.try_get(self_definition.tpt) else {
                    return Err(TyperError::TreeOutsideArena {
                        source: self.source,
                        tree_index: self_definition.tpt.index(),
                    });
                };
                if matches!(type_tree.kind, TreeKind::TypeTree(_)) {
                    // `self =>` has a source binder but imposes no additional
                    // self-type constraint. The parser represents its absent
                    // type with a synthetic TypeTree; ClassInfo encodes this
                    // default as `None`.
                    None
                } else {
                    Some(self.type_of_tpt_inner_journaled(
                        self_definition.tpt,
                        type_context,
                        info_journal,
                    )?)
                }
            }
            None => None,
        };

        let declarations = self
            .index
            .scope_of(symbol)
            .ok_or(TyperError::MissingClassScope { symbol })?;
        let parent_types = parents.clone();
        let info = self.store.types.alloc(Type::ClassInfo(ClassInfo {
            prefix: self.definitions.no_prefix,
            class: symbol,
            parents,
            declarations,
            self_type,
        }));
        let previous = *self.store.symbols.info(symbol);
        info_journal.push((symbol, previous));
        self.store
            .symbols
            .set_info(symbol, SymbolInfo::Complete(info));

        for (parent_tree, parent_type) in template.parents.iter().zip(&parent_types) {
            if matches!(
                self.arena.try_get(*parent_tree).map(|node| &node.kind),
                Some(TreeKind::Apply(_))
            ) {
                self.type_parent_constructor_application(
                    symbol,
                    template.constructor,
                    *parent_tree,
                    *parent_type,
                    info_journal,
                )?;
            }
        }
        if kind == SymbolKind::ModuleClass {
            self.enter_contextual_exports(symbol, declarations, info_journal)?;
        }
        Ok(info)
    }

    pub(in crate::typer) fn source_case_class_product_selector(
        &mut self,
        class: SymbolId,
        kind: SymbolKind,
        template: &dotty_core::ast::Template<Untyped>,
        constructor: &dotty_core::ast::DefDef<Untyped>,
    ) -> Option<Vec<(TreeId<Untyped>, SymbolId)>> {
        let class_symbol = self.store.symbols.get(class);
        let class_type_parameters = self.source_class_type_parameters(class).ok()?;
        let constructor_field_count = constructor.value_param_clauses.first()?.len();
        let generic_product1_shape = class_type_parameters.len() == 2
            && template.parents.len() == 1
            && constructor.value_param_clauses.len() == 1
            && constructor_field_count == 1;
        if kind != SymbolKind::Class
            || class_symbol.kind != SymbolKind::Class
            || class_symbol.origin != SymbolOrigin::Source(self.source)
            || !matches!(
                self.index.definition_of(class),
                Some(SourceDefinition::Canonical { source, tree })
                    if source == self.source && self.index.symbol_at(source, tree) == Some(class)
            )
            || !class_symbol.flags.contains(SymbolFlags::CASE)
            || !(class_type_parameters.is_empty() || generic_product1_shape)
            || template.parents.len() > 1
            || constructor.value_param_clauses.len() != 1
            || !matches!(constructor.value_param_clauses[0].len(), 1 | 2)
        {
            return None;
        }
        let scope = self.index.scope_of(class)?;
        let mut projection = Vec::with_capacity(2);
        for (index, parameter_tree) in constructor.value_param_clauses[0].iter().enumerate() {
            let TreeKind::ValDef(parameter) = &self.arena.try_get(*parameter_tree)?.kind else {
                return None;
            };
            let source_field = self.index.symbol_at(self.source, *parameter_tree)?;
            if !self.store.symbols.contains(source_field)
                || self.store.symbols.get(source_field).kind != SymbolKind::Field
                || self.store.symbols.get(source_field).owner != Some(class)
                || self.store.symbols.get(source_field).origin != SymbolOrigin::Source(self.source)
                || self.index.definition_of(source_field)
                    != Some(SourceDefinition::Canonical {
                        source: self.source,
                        tree: *parameter_tree,
                    })
            {
                return None;
            }
            let repeated_parameter = self.arena.try_get(parameter.tpt).is_some_and(|node| {
                matches!(
                    &node.kind,
                    TreeKind::PhaseSpecific(UntypedNode::PostfixOp(operator))
                        if self.store.names.resolve(operator.op.text()) == "*"
                )
            });
            if repeated_parameter
                || parameter.metadata.modifiers.iter().any(|modifier| {
                    matches!(
                        modifier,
                        dotty_core::ast::Modifier::Implicit
                            | dotty_core::ast::Modifier::Given
                            | dotty_core::ast::Modifier::Erased
                            | dotty_core::ast::Modifier::Inline
                            | dotty_core::ast::Modifier::Override
                    )
                })
            {
                return None;
            }
            let selector_name = Name::new(
                self.store.names.intern(&format!("_{}", index + 1)),
                dotty_core::Namespace::Term,
            );
            let [selector] = self.store.scopes.get(scope).lookup_all(&selector_name) else {
                return None;
            };
            let selector = *selector;
            let selector_symbol = self.store.symbols.get(selector);
            if selector_symbol.kind != SymbolKind::Method
                || selector_symbol.owner != Some(class)
                || selector_symbol.origin != SymbolOrigin::Source(self.source)
                || !selector_symbol.flags.contains(SymbolFlags::SYNTHETIC)
                || self
                    .index
                    .derived_symbol_at(class, self.source, *parameter_tree)
                    != Some(selector)
            {
                return None;
            }
            projection.push((*parameter_tree, selector));
        }
        Some(projection)
    }

    /// Authenticates the bounded generic parent shape used by Scala's
    /// `scala.util.Left` and `Right`: a canonical source `Either[A, B]` class
    /// whose arguments are the class's own parameters in declaration order.
    pub(in crate::typer) fn source_case_class_either_parent(
        &mut self,
        class: SymbolId,
        parent_type: TypeId,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
    ) -> Result<Option<SymbolId>, TyperError> {
        let Ok(class_parameters) = self.source_class_type_parameters(class) else {
            return Ok(None);
        };
        if class_parameters.len() != 2 {
            return Ok(None);
        }
        let Some(Type::Applied { tycon, args }) = self.store.types.try_get(parent_type) else {
            return Ok(None);
        };
        let Some(Type::TypeRef {
            target: TypeRefTarget::Symbol(parent),
            ..
        }) = self.store.types.try_get(*tycon)
        else {
            return Ok(None);
        };
        let parent = *parent;
        if !self.store.symbols.contains(parent) {
            return Ok(None);
        }
        let parent_symbol = self.store.symbols.get(parent);
        if args.len() != 2
            || parent_symbol.kind != SymbolKind::Class
            || !parent_symbol.flags.contains(SymbolFlags::ABSTRACT)
            || parent_symbol.origin != SymbolOrigin::Source(self.source)
            || parent_symbol.name.namespace() != dotty_core::Namespace::Type
            || self.store.names.resolve(parent_symbol.name.text()) != "Either"
            || !self
                .store
                .symbols
                .get(parent)
                .owner
                .is_some_and(|owner| self.package_path(owner) == ["scala", "util"])
            || !matches!(
                self.index.definition_of(parent),
                Some(SourceDefinition::Canonical { source, tree })
                    if source == self.source && self.index.symbol_at(source, tree) == Some(parent)
            )
        {
            return Ok(None);
        }
        let Ok(parent_parameters) = self.source_class_type_parameters(parent) else {
            return Ok(None);
        };
        if parent_parameters.len() != 2
            || args
                .iter()
                .zip(class_parameters)
                .any(|(argument, parameter)| {
                    !matches!(
                        self.store.types.try_get(*argument),
                        Some(Type::TypeRef {
                            target: TypeRefTarget::Symbol(actual),
                            ..
                        }) if *actual == parameter
                    )
                })
        {
            return Ok(None);
        }
        let parent_info = match *self.store.symbols.info(parent) {
            SymbolInfo::Complete(info) => info,
            SymbolInfo::Missing => self.complete_symbol_inner(parent, info_journal)?,
            SymbolInfo::Deferred(_) => {
                return Err(TyperError::DeferredSymbolCompletion { symbol: parent });
            }
            SymbolInfo::Error => return Err(TyperError::SymbolAlreadyErrored { symbol: parent }),
        };
        self.validate_existing_class_info(parent, parent_info)?;
        self.validate_source_parent_graph(parent, parent_info, info_journal)?;
        Ok(Some(parent))
    }

    pub(super) fn validate_source_case_class_trait_parent(
        &mut self,
        class: SymbolId,
        parent_tree: TreeId<Untyped>,
        parent_type: TypeId,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
    ) -> Result<SymbolId, TyperError> {
        self.try_validate_source_case_class_trait_parent(class, parent_type, info_journal)?
            .ok_or(TyperError::MalformedClassParent {
                source: self.source,
                tree_index: parent_tree.index(),
            })
    }

    pub(super) fn try_validate_source_case_class_trait_parent(
        &mut self,
        class: SymbolId,
        parent_type: TypeId,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
    ) -> Result<Option<SymbolId>, TyperError> {
        let Some(Type::TypeRef {
            target: dotty_core::TypeRefTarget::Symbol(parent),
            ..
        }) = self.store.types.try_get(parent_type)
        else {
            return Ok(None);
        };
        let parent = *parent;
        if !self.store.symbols.contains(parent)
            || self.store.symbols.get(parent).kind != SymbolKind::Trait
            || self.store.symbols.get(parent).origin != SymbolOrigin::Source(self.source)
            || !matches!(
                self.index.definition_of(parent),
                Some(SourceDefinition::Canonical { source, tree })
                    if source == self.source && self.index.symbol_at(source, tree) == Some(parent)
            )
            || !self
                .source_class_type_parameters(parent)
                .is_ok_and(|parameters| parameters.is_empty())
        {
            return Ok(None);
        }

        let parent_info = match *self.store.symbols.info(parent) {
            SymbolInfo::Complete(info) => info,
            SymbolInfo::Missing => self.complete_symbol_inner(parent, info_journal)?,
            SymbolInfo::Deferred(_) => {
                return Err(TyperError::DeferredSymbolCompletion { symbol: parent });
            }
            SymbolInfo::Error => return Err(TyperError::SymbolAlreadyErrored { symbol: parent }),
        };
        self.validate_existing_class_info(parent, parent_info)?;
        self.validate_source_parent_graph(parent, parent_info, info_journal)?;
        if self.store.symbols.get(class).kind != SymbolKind::Class {
            return Ok(None);
        }
        Ok(Some(parent))
    }

    pub(super) fn validate_completed_source_case_class_product1(
        &mut self,
        class: SymbolId,
        class_info_type: TypeId,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
    ) -> Result<(), TyperError> {
        if self.store.symbols.get(class).origin != SymbolOrigin::Source(self.source) {
            return Ok(());
        }
        let Some(SourceDefinition::Canonical { source, tree }) = self.index.definition_of(class)
        else {
            return Ok(());
        };
        if source != self.source || self.index.symbol_at(source, tree) != Some(class) {
            return Ok(());
        }
        let Some(TreeKind::TypeDef(definition)) = self.arena.try_get(tree).map(|node| &node.kind)
        else {
            return Ok(());
        };
        let Some(TreeKind::Template(template)) =
            self.arena.try_get(definition.rhs).map(|node| &node.kind)
        else {
            return Ok(());
        };
        let Some(TreeKind::DefDef(constructor)) = self
            .arena
            .try_get(template.constructor)
            .map(|node| &node.kind)
        else {
            return Ok(());
        };
        if template.parents.len() != 1
            || !self
                .store
                .symbols
                .get(class)
                .flags
                .contains(SymbolFlags::CASE)
            || !self
                .source_class_type_parameters(class)
                .is_ok_and(|parameters| parameters.is_empty() || parameters.len() == 2)
            || constructor.value_param_clauses.len() != 1
            || !matches!(constructor.value_param_clauses[0].len(), 1 | 2)
        {
            return Ok(());
        }
        let malformed = || TyperError::MalformedClassInfo {
            symbol: class,
            info: class_info_type,
        };
        let Some(Type::ClassInfo(class_info)) = self.store.types.try_get(class_info_type).cloned()
        else {
            return Err(malformed());
        };
        let product_type = class_info.parents.iter().copied().find(|parent| {
            matches!(
                self.store.types.try_get(*parent),
                Some(Type::TypeRef {
                    target: TypeRefTarget::Symbol(product),
                    ..
                }) if self.is_canonical_scala_product_symbol(*product)
            )
        });
        let has_product_projection = product_type.is_some();
        let Some(projection) = self.source_case_class_product_selector(
            class,
            SymbolKind::Class,
            template,
            constructor,
        ) else {
            return if has_product_projection {
                Err(malformed())
            } else {
                Ok(())
            };
        };
        if projection.len() != constructor.value_param_clauses[0].len() {
            return if has_product_projection {
                Err(malformed())
            } else {
                Ok(())
            };
        }
        let context = self
            .index
            .declaration_context_of(class)
            .ok_or_else(malformed)?;
        let (source_parent_type, authenticated_parent) = if template.parents.len() == 1 {
            let parent_type =
                self.project_parent_type(template.parents[0], context, 0, info_journal)?;
            (
                Some(parent_type),
                self.try_validate_source_case_class_trait_parent(class, parent_type, info_journal)?
                    .map(|parent| (parent, parent_type)),
            )
        } else {
            (None, None)
        };
        let authenticated_generic_parent = match source_parent_type {
            Some(parent) => self.source_case_class_either_parent(class, parent, info_journal)?,
            None => None,
        };
        let mut field_types = Vec::with_capacity(projection.len());
        for (field_tree, _) in &projection {
            let Some(TreeKind::ValDef(field)) =
                self.arena.try_get(*field_tree).map(|node| &node.kind)
            else {
                return Err(malformed());
            };
            field_types.push(self.type_of_tpt_inner_journaled(field.tpt, context, info_journal)?);
        }
        let supported_projection = match (projection.len(), authenticated_parent) {
            (1, Some((parent, _))) => {
                field_types[0] == self.definitions.int
                    || self.is_canonical_source_trait_ref(field_types[0], parent)
            }
            (1, None) => {
                self.source_class_type_parameters(class)
                    .is_ok_and(|parameters| parameters.is_empty())
                    && field_types[0] == self.definitions.int
            }
            (2, Some((parent, _))) => field_types
                .iter()
                .all(|field_type| self.is_canonical_source_trait_ref(*field_type, parent)),
            (2, None) => false,
            _ => false,
        };
        let supported_generic_projection = projection.len() == 1
            && authenticated_generic_parent.is_some()
            && matches!(
                self.store.types.try_get(field_types[0]),
                Some(Type::TypeRef {
                    target: TypeRefTarget::Symbol(parameter),
                    ..
                }) if self.source_class_type_parameters(class)
                    .is_ok_and(|parameters| parameters.contains(parameter))
                        && self.store.symbols.get(*parameter).owner == Some(class)
            );
        if !supported_projection && !supported_generic_projection {
            if product_type.is_none()
                && projection.len() == 2
                && template.parents.len() == 1
                && projection
                    .iter()
                    .all(|(_, selector)| *self.store.symbols.info(*selector) == SymbolInfo::Missing)
            {
                let parent_type = source_parent_type.ok_or_else(malformed)?;
                let mut expected_parents = vec![parent_type];
                if self.parent_is_trait(parent_type, template.parents[0].index(), info_journal)? {
                    expected_parents.insert(0, self.definitions.object_type);
                }
                if class_info.parents.len() == expected_parents.len()
                    && class_info
                        .parents
                        .iter()
                        .zip(expected_parents)
                        .all(|(actual, expected)| self.same_parent_type(*actual, expected, 0))
                {
                    return Ok(());
                }
            }
            return Err(malformed());
        }
        let Some(product_type) = product_type else {
            return Err(malformed());
        };
        let parent_type = source_parent_type.ok_or_else(malformed)?;
        let mut expected_parents = vec![parent_type];
        if self.parent_is_trait(parent_type, template.parents[0].index(), info_journal)? {
            expected_parents.insert(0, self.definitions.object_type);
        }
        expected_parents.push(product_type);
        if class_info.parents.len() != expected_parents.len()
            || !class_info
                .parents
                .iter()
                .zip(expected_parents)
                .all(|(actual, expected)| self.same_parent_type(*actual, expected, 0))
        {
            return Err(malformed());
        }
        for ((_, selector), field_type) in projection.iter().zip(field_types) {
            let SymbolInfo::Complete(selector_info) = *self.store.symbols.info(*selector) else {
                return Err(malformed());
            };
            let Some(Type::Method(method)) = self.store.types.try_get(selector_info) else {
                return Err(malformed());
            };
            if !method.params.is_empty() || !self.same_parent_type(method.result, field_type, 0) {
                return Err(malformed());
            }
        }
        Ok(())
    }

    fn is_canonical_scala_product_symbol(&self, product: SymbolId) -> bool {
        if !self.store.symbols.contains(product) {
            return false;
        }
        let symbol = self.store.symbols.get(product);
        symbol.kind == SymbolKind::Trait
            && symbol
                .owner
                .is_some_and(|owner| self.package_path(owner) == ["scala"])
            && symbol.name.namespace() == dotty_core::Namespace::Type
            && self.store.names.resolve(symbol.name.text()) == "Product"
    }

    pub(super) fn is_canonical_source_trait_ref(&self, ty: TypeId, expected: SymbolId) -> bool {
        let Some(Type::TypeRef {
            target: TypeRefTarget::Symbol(actual),
            ..
        }) = self.store.types.try_get(ty)
        else {
            return false;
        };
        *actual == expected
            && self.store.symbols.contains(*actual)
            && self.store.symbols.get(*actual).kind == SymbolKind::Trait
            && self.store.symbols.get(*actual).origin == SymbolOrigin::Source(self.source)
            && matches!(
                self.index.definition_of(*actual),
                Some(SourceDefinition::Canonical { source, tree })
                    if source == self.source && self.index.symbol_at(source, tree) == Some(*actual)
            )
            && self
                .source_class_type_parameters(*actual)
                .is_ok_and(|parameters| parameters.is_empty())
    }

    fn validate_source_parent_graph(
        &mut self,
        parent: SymbolId,
        parent_info: TypeId,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
    ) -> Result<(), TyperError> {
        let malformed = || TyperError::MalformedClassInfo {
            symbol: parent,
            info: parent_info,
        };
        let Some(SourceDefinition::Canonical { source, tree }) = self.index.definition_of(parent)
        else {
            return Err(malformed());
        };
        if source != self.source || self.index.symbol_at(source, tree) != Some(parent) {
            return Err(malformed());
        }
        let Some(TreeKind::TypeDef(definition)) = self.arena.try_get(tree).map(|node| &node.kind)
        else {
            return Err(malformed());
        };
        let Some(TreeKind::Template(template)) =
            self.arena.try_get(definition.rhs).map(|node| &node.kind)
        else {
            return Err(malformed());
        };
        let Some(Type::ClassInfo(info)) = self.store.types.try_get(parent_info).cloned() else {
            return Err(malformed());
        };
        let context = self
            .index
            .declaration_context_of(parent)
            .ok_or_else(malformed)?;

        let mut expected = Vec::with_capacity(template.parents.len().max(1));
        for parent_tree in &template.parents {
            expected.push(self.project_parent_type(*parent_tree, context, 0, info_journal)?);
        }
        if expected.is_empty() {
            expected.push(self.definitions.object_type);
        } else if self.parent_is_trait(expected[0], tree.index(), info_journal)? {
            expected.insert(0, self.definitions.object_type);
        }
        if expected.len() != info.parents.len() {
            return Err(malformed());
        }
        let mut edge_symbols = Vec::with_capacity(info.parents.len());
        for (actual, canonical) in info.parents.iter().zip(expected) {
            let Some(edge) = self.authenticated_parent_edge(*actual, 0) else {
                return Err(malformed());
            };
            if edge_symbols.contains(&edge) || !self.same_parent_type(*actual, canonical, 0) {
                return Err(malformed());
            }
            edge_symbols.push(edge);
        }
        Ok(())
    }

    fn authenticated_parent_edge(&self, ty: TypeId, depth: usize) -> Option<SymbolId> {
        if depth > 64 {
            return None;
        }
        match self.store.types.try_get(ty)? {
            Type::TypeRef {
                target: TypeRefTarget::Symbol(symbol),
                ..
            } if self.store.symbols.contains(*symbol) => Some(*symbol),
            Type::Applied { tycon, .. } => self.authenticated_parent_edge(*tycon, depth + 1),
            _ => None,
        }
    }

    fn same_parent_type(&self, actual: TypeId, expected: TypeId, depth: usize) -> bool {
        if depth > 64 {
            return false;
        }
        match (
            self.store.types.try_get(actual),
            self.store.types.try_get(expected),
        ) {
            (
                Some(Type::TypeRef {
                    prefix: actual_prefix,
                    target: actual_target,
                }),
                Some(Type::TypeRef {
                    prefix: expected_prefix,
                    target: expected_target,
                }),
            ) => {
                actual_target == expected_target
                    && self.same_parent_type(*actual_prefix, *expected_prefix, depth + 1)
            }
            (
                Some(Type::Applied {
                    tycon: actual_tycon,
                    args: actual_args,
                }),
                Some(Type::Applied {
                    tycon: expected_tycon,
                    args: expected_args,
                }),
            ) => {
                actual_args.len() == expected_args.len()
                    && self.same_parent_type(*actual_tycon, *expected_tycon, depth + 1)
                    && actual_args
                        .iter()
                        .zip(expected_args)
                        .all(|(actual, expected)| {
                            self.same_parent_type(*actual, *expected, depth + 1)
                        })
            }
            (Some(Type::NoPrefix), Some(Type::NoPrefix)) => true,
            (Some(Type::ThisType { class: actual }), Some(Type::ThisType { class: expected })) => {
                actual == expected
            }
            _ => false,
        }
    }

    pub(in crate::typer) fn source_case_class_product_selector_owner(
        &mut self,
        selector: SymbolId,
    ) -> Option<SymbolId> {
        if !self.store.symbols.contains(selector) {
            return None;
        }
        let selector_symbol = self.store.symbols.get(selector);
        let owner = selector_symbol.owner?;
        if !self.store.symbols.contains(owner) {
            return None;
        }
        let (source, parameter_tree) = match self.index.definition_of(selector)? {
            SourceDefinition::Derived { source, tree }
                if source == self.source
                    && self.index.derived_symbol_at(owner, source, tree) == Some(selector) =>
            {
                (source, tree)
            }
            _ => return None,
        };
        if selector_symbol.kind != SymbolKind::Method
            || selector_symbol.origin != SymbolOrigin::Source(source)
            || !matches!(
                self.store.names.resolve(selector_symbol.name.text()),
                "_1" | "_2"
            )
            || self.store.symbols.get(owner).kind != SymbolKind::Class
        {
            return None;
        }
        let (class_source, class_tree) = match self.index.definition_of(owner)? {
            SourceDefinition::Canonical { source, tree }
                if source == self.source && self.index.symbol_at(source, tree) == Some(owner) =>
            {
                (source, tree)
            }
            _ => return None,
        };
        let TreeKind::TypeDef(class_definition) = &self.arena.try_get(class_tree)?.kind else {
            return None;
        };
        let TreeKind::Template(template) = &self.arena.try_get(class_definition.rhs)?.kind else {
            return None;
        };
        let TreeKind::DefDef(constructor) = &self.arena.try_get(template.constructor)?.kind else {
            return None;
        };
        if class_source != source {
            return None;
        }
        self.source_case_class_product_selector(owner, SymbolKind::Class, template, constructor)
            .filter(|projection| projection.contains(&(parameter_tree, selector)))
            .map(|_| owner)
    }

    pub(in crate::typer) fn canonical_scala_product_type(
        &mut self,
        tree_index: u32,
    ) -> Result<Option<TypeId>, TyperError> {
        let name = Name::new(
            self.store.names.intern("Product"),
            dotty_core::Namespace::Type,
        );
        let scala = match self.packages.symbol(&["scala"]) {
            Some(scala) => Some(scala),
            None => self.resolve_external_package(&["scala".to_owned()], tree_index)?,
        };
        let Some(scala) = scala else {
            return Err(TyperError::TypeNameNotFound {
                source: self.source,
                tree_index,
                name,
                position: None,
            });
        };
        if self.package_path(scala) != ["scala"] {
            return Err(TyperError::SymbolResolution {
                source: self.source,
                tree_index,
                error: dotty_core::ResolutionError::Malformed {
                    reason: "scala package resolution returned a non-canonical package".to_owned(),
                },
            });
        }
        let scoped = match self.packages.scope_of(scala) {
            Some(scope) => match self.store.scopes.get(scope).lookup_all(&name) {
                [product] => Some(*product),
                [] => None,
                _ => {
                    return Err(TyperError::SymbolResolution {
                        source: self.source,
                        tree_index,
                        error: dotty_core::ResolutionError::Ambiguous {
                            candidates: self.store.scopes.get(scope).lookup_all(&name).len(),
                        },
                    });
                }
            },
            None => None,
        };
        let product = match scoped {
            Some(product) => Some(product),
            None => {
                let prefix = self.package_type_prefix(scala);
                let request = dotty_core::MemberRequest {
                    prefix,
                    name,
                    selector: dotty_core::MemberSelector::Unique,
                    space: dotty_core::MemberSpace::Prefix,
                };
                self.resolver
                    .resolve_member(self.store, &request)
                    .map_err(|error| TyperError::SymbolResolution {
                        source: self.source,
                        tree_index,
                        error,
                    })?
            }
        };
        let Some(product) = product else {
            return Err(TyperError::TypeNameNotFound {
                source: self.source,
                tree_index,
                name,
                position: None,
            });
        };
        if !self.store.symbols.contains(product)
            || self.store.symbols.get(product).kind != SymbolKind::Trait
            || self.store.symbols.get(product).owner != Some(scala)
            || self.store.symbols.get(product).name != name
        {
            return Err(TyperError::SymbolResolution {
                source: self.source,
                tree_index,
                error: dotty_core::ResolutionError::Malformed {
                    reason: "scala.Product resolution returned a non-canonical trait".to_owned(),
                },
            });
        }
        let prefix = self.type_symbol_prefix(product);
        Ok(Some(
            self.store.types.alloc(Type::type_ref(prefix, product)),
        ))
    }

    fn same_class_type(&self, left: TypeId, right: TypeId) -> bool {
        let class_symbol = |ty| match self.store.types.try_get(ty) {
            Some(Type::Applied { tycon, .. }) => *tycon,
            _ => ty,
        };
        matches!(
            (self.store.types.try_get(class_symbol(left)), self.store.types.try_get(class_symbol(right))),
            (Some(Type::TypeRef { target: TypeRefTarget::Symbol(left), .. }), Some(Type::TypeRef { target: TypeRefTarget::Symbol(right), .. })) if left == right
        )
    }

    /// Inspects the sole parent application of a source class in its primary
    /// constructor context, without completing the class header. Supply the class
    /// symbol and exact parent tree from this driver's naming revision. An
    /// unrelated tree or class yields `Ok(None)`. The primary signature must be
    /// available or completable. Access to the uninitialized child receiver is
    /// rejected while typing operands, just as during normal header completion.
    ///
    /// The callback's contexts and typed trees belong to a temporary driver.
    /// Successful semantic allocations remain in the shared store. Use a
    /// disposable revision for speculative source inspection.
    pub fn inspect_parent_arguments<T>(
        &mut self,
        class: SymbolId,
        parent: TreeId<Untyped>,
        inspect: impl FnOnce(&mut SourceTyper<'_>, ExpressionContext) -> T,
    ) -> Result<Option<T>, TyperError> {
        let Some(SourceDefinition::Canonical { source, tree }) = self.index.definition_of(class)
        else {
            return Ok(None);
        };
        if source != self.source
            || self.index.symbol_at(source, tree) != Some(class)
            || !self.store.symbols.contains(class)
            || self.store.symbols.get(class).kind != SymbolKind::Class
        {
            return Ok(None);
        }
        let Some(TreeKind::TypeDef(def)) = self.arena.try_get(tree).map(|n| &n.kind) else {
            return Ok(None);
        };
        let Some(TreeKind::Template(template)) = self.arena.try_get(def.rhs).map(|n| &n.kind)
        else {
            return Ok(None);
        };
        if template.parents.as_slice() != [parent]
            || !matches!(
                self.arena.try_get(parent).map(|n| &n.kind),
                Some(TreeKind::Apply(_))
            )
        {
            return Ok(None);
        }
        let Some(ctor) = self.index.symbol_at(source, template.constructor) else {
            return Ok(None);
        };
        if !self.store.symbols.contains(ctor)
            || self.store.symbols.get(ctor).kind != SymbolKind::Constructor
            || self.store.symbols.owner(ctor) != Some(class)
        {
            return Ok(None);
        }
        let mut probe = SourceTyper::new(
            self.arena,
            source,
            self.index,
            self.store,
            self.definitions,
            self.packages,
        )
        .with_resolver(Box::new(&mut *self.resolver));
        probe.analysis_control = self.analysis_control.clone();
        let result = (|| {
            probe.complete_symbol(ctor)?;
            let context = probe.expression_context_for(ctor)?;
            probe.uninitialized_parent_receiver = Some(class);
            Ok(Some(inspect(&mut probe, context)))
        })();
        let result = probe.poll_cancellation().and(result);
        if probe.cancellation_observed.get() {
            self.cancellation_observed.set(true);
        }
        result
    }

    fn type_parent_constructor_application(
        &mut self,
        class: SymbolId,
        constructor_tree: TreeId<Untyped>,
        parent_tree: TreeId<Untyped>,
        parent_type: TypeId,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
    ) -> Result<(), TyperError> {
        let Some(TreeKind::Apply(application)) =
            self.arena.try_get(parent_tree).map(|node| &node.kind)
        else {
            return Ok(());
        };
        let valid_constructor_selection = application.kind == ApplyKind::Regular
            && self
                .arena
                .try_get(application.function)
                .is_some_and(|node| {
                    matches!(&node.kind, TreeKind::Select(selection)
                    if !selection.backquoted
                        && self.store.names.resolve(selection.name.text()) == "<init>"
                        && self.arena.try_get(selection.qualifier)
                            .is_some_and(|qualifier| matches!(qualifier.kind, TreeKind::New(_))))
                });
        if !valid_constructor_selection {
            return Err(TyperError::MalformedClassParent {
                source: self.source,
                tree_index: parent_tree.index(),
            });
        }

        let child_constructor = self.index.symbol_at(self.source, constructor_tree).ok_or(
            TyperError::MalformedClassParent {
                source: self.source,
                tree_index: parent_tree.index(),
            },
        )?;
        if self.store.symbols.get(child_constructor).kind != SymbolKind::Constructor
            || self.store.symbols.get(child_constructor).owner != Some(class)
        {
            return Err(TyperError::MalformedClassParent {
                source: self.source,
                tree_index: parent_tree.index(),
            });
        }
        self.complete_symbol_inner(child_constructor, info_journal)?;
        let context = self.expression_context_for(child_constructor)?;
        let mut new_mappings = Vec::new();
        let previous_uninitialized_receiver = self.uninitialized_parent_receiver.replace(class);
        let typed_parent_result =
            self.type_value_expression_inner(parent_tree, context, info_journal, &mut new_mappings);
        self.uninitialized_parent_receiver = previous_uninitialized_receiver;
        let typed_parent = typed_parent_result?;

        let parent_class = self.instantiable_class_of_type(parent_type, info_journal)?;
        if matches!(self.typed_arena.get(typed_parent).kind, TreeKind::Block(_)) {
            return Err(TyperError::UnsupportedExpression {
                source: self.source,
                tree_index: parent_tree.index(),
                expression_kind: "parent constructor argument evaluation requiring temporaries",
            });
        }
        let Some(TreeKind::Apply(typed_application)) = self
            .typed_arena
            .try_get(typed_parent)
            .map(|node| &node.kind)
        else {
            return Err(TyperError::MalformedClassParent {
                source: self.source,
                tree_index: parent_tree.index(),
            });
        };
        let selected_constructor = match self
            .store
            .types
            .try_get(self.typed_arena.get(typed_application.function).ty)
        {
            Some(Type::TermRef {
                target: TermRefTarget::Symbol(constructor),
                ..
            }) => *constructor,
            _ => {
                return Err(TyperError::MalformedClassParent {
                    source: self.source,
                    tree_index: parent_tree.index(),
                });
            }
        };
        if !self.store.symbols.contains(selected_constructor)
            || self.store.symbols.get(selected_constructor).kind != SymbolKind::Constructor
            || self.store.symbols.get(selected_constructor).owner != Some(parent_class)
        {
            return Err(TyperError::MalformedClassParent {
                source: self.source,
                tree_index: parent_tree.index(),
            });
        }
        if matches!(
            self.store.symbols.get(selected_constructor).visibility,
            Visibility::Private | Visibility::PrivateWithin(_)
        ) {
            return Err(TyperError::ParentConstructorInaccessible {
                source: self.source,
                tree_index: parent_tree.index(),
                constructor: selected_constructor,
            });
        }
        self.validate_parent_constructor_signature(selected_constructor, parent_tree.index())?;
        self.validate_primary_parent_constructor(parent_class, selected_constructor, parent_tree)?;
        Ok(())
    }

    fn validate_parent_constructor_signature(
        &self,
        constructor: SymbolId,
        tree_index: u32,
    ) -> Result<(), TyperError> {
        let SymbolInfo::Complete(info) = *self.store.symbols.info(constructor) else {
            return Err(TyperError::MalformedClassParent {
                source: self.source,
                tree_index,
            });
        };
        let Some(Type::Method(method)) = self.store.types.try_get(info) else {
            return Err(TyperError::MalformedClassParent {
                source: self.source,
                tree_index,
            });
        };
        if method.kind != MethodKind::Plain
            || matches!(
                self.store.types.try_get(method.result),
                Some(Type::Method(_) | Type::Poly(_))
            )
            || method.params.iter().any(|parameter| {
                parameter.erased
                    || parameter.varargs
                    || matches!(
                        self.store.types.try_get(parameter.ty),
                        Some(Type::ByName { .. } | Type::Repeated { .. })
                    )
            })
        {
            return Err(TyperError::MalformedClassParent {
                source: self.source,
                tree_index,
            });
        }
        Ok(())
    }

    fn validate_primary_parent_constructor(
        &self,
        parent_class: SymbolId,
        selected_constructor: SymbolId,
        parent_tree: TreeId<Untyped>,
    ) -> Result<(), TyperError> {
        let Some(SourceDefinition::Canonical { source, tree }) =
            self.index.definition_of(parent_class)
        else {
            return Ok(());
        };
        if source != self.source {
            return Ok(());
        }
        let Some(class_node) = self.arena.try_get(tree) else {
            return Err(TyperError::TreeOutsideArena {
                source,
                tree_index: tree.index(),
            });
        };
        let template_tree = match &class_node.kind {
            TreeKind::TypeDef(definition) => definition.rhs,
            _ => {
                return Err(TyperError::MalformedClassParent {
                    source: self.source,
                    tree_index: parent_tree.index(),
                });
            }
        };
        let Some(TreeKind::Template(template)) =
            self.arena.try_get(template_tree).map(|node| &node.kind)
        else {
            return Err(TyperError::MalformedClassParent {
                source: self.source,
                tree_index: parent_tree.index(),
            });
        };
        let primary = self.index.symbol_at(source, template.constructor).ok_or(
            TyperError::MalformedClassParent {
                source: self.source,
                tree_index: parent_tree.index(),
            },
        )?;
        if primary != selected_constructor {
            return Err(TyperError::MalformedClassParent {
                source: self.source,
                tree_index: parent_tree.index(),
            });
        }
        let Some(TreeKind::DefDef(constructor)) = self
            .arena
            .try_get(template.constructor)
            .map(|node| &node.kind)
        else {
            return Err(TyperError::MalformedClassParent {
                source: self.source,
                tree_index: parent_tree.index(),
            });
        };
        if constructor
            .value_param_clauses
            .iter()
            .flatten()
            .any(|parameter| {
                self.arena.try_get(*parameter).is_some_and(|node| {
                matches!(&node.kind, TreeKind::ValDef(definition) if definition.rhs.is_some())
            })
            })
        {
            return Err(TyperError::MalformedClassParent {
                source: self.source,
                tree_index: parent_tree.index(),
            });
        }
        Ok(())
    }

    pub(in crate::typer) fn project_parent_type(
        &mut self,
        tree: TreeId<Untyped>,
        context: SourceContextId,
        depth: usize,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
    ) -> Result<TypeId, TyperError> {
        if depth > 256 {
            return Err(TyperError::MalformedClassParent {
                source: self.source,
                tree_index: tree.index(),
            });
        }
        let Some(node) = self.arena.try_get(tree) else {
            return Err(TyperError::TreeOutsideArena {
                source: self.source,
                tree_index: tree.index(),
            });
        };
        match &node.kind {
            TreeKind::Apply(application) => {
                self.project_parent_type(application.function, context, depth + 1, info_journal)
            }
            TreeKind::Block(block) => {
                self.project_parent_type(block.expr, context, depth + 1, info_journal)
            }
            TreeKind::PhaseSpecific(UntypedNode::Parens(parens)) => {
                self.project_parent_type(parens.inner, context, depth + 1, info_journal)
            }
            TreeKind::New(new) => self.type_of_tpt_inner_journaled(new.tpt, context, info_journal),
            TreeKind::TypeApply(application) => {
                let repeated_arguments =
                    self.parent_constructor_has_applied_tpt(application.function, depth + 1);
                let tycon = self.project_parent_type(
                    application.function,
                    context,
                    depth + 1,
                    info_journal,
                )?;
                if repeated_arguments {
                    return Ok(tycon);
                }
                let mut args = Vec::with_capacity(application.args.len());
                for argument in &application.args {
                    args.push(self.type_of_tpt_inner_journaled(
                        *argument,
                        context,
                        info_journal,
                    )?);
                }
                Ok(self.store.types.alloc(Type::Applied { tycon, args }))
            }
            TreeKind::Select(selection)
                if self.store.names.resolve(selection.name.text()) == "<init>" =>
            {
                let Some(qualifier) = self.arena.try_get(selection.qualifier) else {
                    return Err(TyperError::TreeOutsideArena {
                        source: self.source,
                        tree_index: selection.qualifier.index(),
                    });
                };
                let TreeKind::New(new) = &qualifier.kind else {
                    return Err(TyperError::MalformedClassParent {
                        source: self.source,
                        tree_index: tree.index(),
                    });
                };
                self.type_of_tpt_inner_journaled(new.tpt, context, info_journal)
            }
            _ => self.type_of_tpt_inner_journaled(tree, context, info_journal),
        }
    }

    fn parent_constructor_has_applied_tpt(&self, tree: TreeId<Untyped>, depth: usize) -> bool {
        if depth > 256 {
            return false;
        }
        let Some(node) = self.arena.try_get(tree) else {
            return false;
        };
        match &node.kind {
            TreeKind::Apply(application) => {
                self.parent_constructor_has_applied_tpt(application.function, depth + 1)
            }
            TreeKind::Block(block) => {
                self.parent_constructor_has_applied_tpt(block.expr, depth + 1)
            }
            TreeKind::TypeApply(application) => {
                self.parent_constructor_has_applied_tpt(application.function, depth + 1)
            }
            TreeKind::Select(selection)
                if self.store.names.resolve(selection.name.text()) == "<init>" =>
            {
                let Some(qualifier) = self.arena.try_get(selection.qualifier) else {
                    return false;
                };
                let TreeKind::New(new) = &qualifier.kind else {
                    return false;
                };
                self.is_applied_type_tree(new.tpt, depth + 1)
            }
            TreeKind::New(new) => self.is_applied_type_tree(new.tpt, depth + 1),
            TreeKind::PhaseSpecific(UntypedNode::Parens(parens)) => {
                self.parent_constructor_has_applied_tpt(parens.inner, depth + 1)
            }
            _ => false,
        }
    }

    fn is_applied_type_tree(&self, tree: TreeId<Untyped>, depth: usize) -> bool {
        if depth > 256 {
            return false;
        }
        let Some(node) = self.arena.try_get(tree) else {
            return false;
        };
        match &node.kind {
            TreeKind::AppliedTypeTree(_) => true,
            TreeKind::PhaseSpecific(UntypedNode::Parens(parens)) => {
                self.is_applied_type_tree(parens.inner, depth + 1)
            }
            _ => false,
        }
    }

    fn parent_type_symbol(&self, ty: TypeId) -> Option<SymbolId> {
        match self.store.types.get(ty) {
            Type::TypeRef { target, .. } => target.symbol(),
            Type::Applied { tycon, .. } => self.parent_type_symbol(*tycon),
            _ => None,
        }
    }

    fn parent_is_trait(
        &mut self,
        ty: TypeId,
        tree_index: u32,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
    ) -> Result<bool, TyperError> {
        let mut current_type = ty;
        let mut visited = Vec::new();
        for _ in 0..256 {
            let symbol = self.parent_type_symbol(current_type);
            let Some(symbol) = symbol else {
                return Err(TyperError::UnresolvedParentClassKind {
                    source: self.source,
                    tree_index,
                    symbol: None,
                });
            };
            if !self.store.symbols.contains(symbol) {
                return Err(TyperError::UnknownSymbol { symbol });
            }
            if visited.contains(&symbol) {
                return Err(TyperError::UnresolvedParentClassKind {
                    source: self.source,
                    tree_index,
                    symbol: Some(symbol),
                });
            }
            visited.push(symbol);
            match self.store.symbols.get(symbol).kind {
                SymbolKind::Trait => return Ok(true),
                SymbolKind::Class | SymbolKind::ModuleClass => return Ok(false),
                SymbolKind::TypeAlias => {
                    let alias_info = match *self.store.symbols.info(symbol) {
                        SymbolInfo::Complete(info) => info,
                        SymbolInfo::Missing
                            if self.index.definition_of(symbol).is_some_and(|definition| {
                                matches!(
                                    definition,
                                    SourceDefinition::Canonical { source, .. }
                                        | SourceDefinition::Derived { source, .. }
                                        if source == self.source
                                )
                            }) =>
                        {
                            self.complete_symbol_inner(symbol, info_journal)?
                        }
                        SymbolInfo::Missing => {
                            return Err(TyperError::UnresolvedParentClassKind {
                                source: self.source,
                                tree_index,
                                symbol: Some(symbol),
                            });
                        }
                        SymbolInfo::Deferred(_) => {
                            return Err(TyperError::DeferredSymbolCompletion { symbol });
                        }
                        SymbolInfo::Error => {
                            return Err(TyperError::SymbolAlreadyErrored { symbol });
                        }
                    };
                    let Type::AliasingBounds { alias } = self.store.types.get(alias_info) else {
                        return Err(TyperError::UnresolvedParentClassKind {
                            source: self.source,
                            tree_index,
                            symbol: Some(symbol),
                        });
                    };
                    current_type = *alias;
                }
                _ => {
                    return Err(TyperError::UnresolvedParentClassKind {
                        source: self.source,
                        tree_index,
                        symbol: Some(symbol),
                    });
                }
            }
        }
        Err(TyperError::UnresolvedParentClassKind {
            source: self.source,
            tree_index,
            symbol: self.parent_type_symbol(current_type),
        })
    }

    pub(super) fn complete_type_alias(
        &mut self,
        symbol: SymbolId,
        rhs: TreeId<Untyped>,
        declaration_tree_index: u32,
        context: SourceContextId,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
    ) -> Result<TypeId, TyperError> {
        if self
            .store
            .symbols
            .get(symbol)
            .flags
            .contains(SymbolFlags::OPAQUE)
        {
            return Err(TyperError::OpaqueAliasDeferred {
                symbol,
                tree_index: declaration_tree_index,
            });
        }
        let Some(rhs_node) = self.arena.try_get(rhs) else {
            return Err(TyperError::TreeOutsideArena {
                source: self.source,
                tree_index: rhs.index(),
            });
        };
        let info = match &rhs_node.kind {
            TreeKind::LambdaTypeTree(_) => {
                return Err(TyperError::HigherKindedTypeAliasDeferred {
                    symbol,
                    tree_index: rhs.index(),
                });
            }
            TreeKind::TypeBoundsTree(bounds) => {
                let bounds = *bounds;
                if let Some(alias) = bounds.alias {
                    let projected =
                        self.type_of_tpt_inner_journaled(alias, context, info_journal)?;
                    self.alias_bounds_for_type(projected, alias.index())?
                } else {
                    self.project_type_bounds(&bounds, context, info_journal)?
                }
            }
            _ => {
                let projected = self.type_of_tpt_inner_journaled(rhs, context, info_journal)?;
                self.alias_bounds_for_type(projected, rhs.index())?
            }
        };
        let previous = *self.store.symbols.info(symbol);
        info_journal.push((symbol, previous));
        self.store
            .symbols
            .set_info(symbol, SymbolInfo::Complete(info));
        Ok(info)
    }

    /// Source-side equivalent of Dotty's `toBounds`: genuine bounds and
    /// aliases keep their distinction, ordinary types become aliases, and
    /// methodic/by-name types are rejected.
    pub(in crate::typer) fn alias_bounds_for_type(
        &mut self,
        ty: TypeId,
        tree_index: u32,
    ) -> Result<TypeId, TyperError> {
        dotty_core::types::to_bounds(&mut self.store.types, ty).map_err(|_| {
            TyperError::InvalidCompletedBounds {
                source: self.source,
                tree_index,
                ty,
            }
        })
    }

    pub(super) fn complete_type_parameter(
        &mut self,
        symbol: SymbolId,
        rhs: TreeId<Untyped>,
        context: SourceContextId,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
    ) -> Result<TypeId, TyperError> {
        let Some(rhs_node) = self.arena.try_get(rhs) else {
            return Err(TyperError::TreeOutsideArena {
                source: self.source,
                tree_index: rhs.index(),
            });
        };
        let bounds_tree = match &rhs_node.kind {
            TreeKind::TypeBoundsTree(_) => rhs,
            TreeKind::PhaseSpecific(UntypedNode::ContextBounds(context_bounds)) => {
                // Context-bound evidence remains represented in the source AST
                // for later lowering; this stage completes only the ordinary
                // bounds carried by the wrapper.
                context_bounds.bounds
            }
            TreeKind::LambdaTypeTree(_) => {
                return Err(TyperError::HigherKindedTypeParameterDeferred {
                    symbol,
                    tree_index: rhs.index(),
                });
            }
            _ => {
                return Err(TyperError::UnsupportedTypeTree {
                    source: self.source,
                    tree_index: rhs.index(),
                    tree_kind: tree_kind_name(&rhs_node.kind),
                });
            }
        };
        let Some(bounds_node) = self.arena.try_get(bounds_tree) else {
            return Err(TyperError::TreeOutsideArena {
                source: self.source,
                tree_index: bounds_tree.index(),
            });
        };
        let TreeKind::TypeBoundsTree(bounds) = &bounds_node.kind else {
            return Err(TyperError::UnsupportedTypeTree {
                source: self.source,
                tree_index: bounds_tree.index(),
                tree_kind: tree_kind_name(&bounds_node.kind),
            });
        };
        let bounds = *bounds;
        if bounds.alias.is_some() {
            return Err(TyperError::UnsupportedTypeTree {
                source: self.source,
                tree_index: bounds_tree.index(),
                tree_kind: "aliased type parameter bounds",
            });
        }
        let info = self.project_type_bounds(&bounds, context, info_journal)?;
        let previous = *self.store.symbols.info(symbol);
        info_journal.push((symbol, previous));
        self.store
            .symbols
            .set_info(symbol, SymbolInfo::Complete(info));
        Ok(info)
    }

    pub(in crate::typer) fn project_type_bounds(
        &mut self,
        bounds: &TypeBoundsTree<Untyped>,
        context: SourceContextId,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
    ) -> Result<TypeId, TyperError> {
        let low = if let Some(low) = bounds.low {
            self.type_of_tpt_inner_journaled(low, context, info_journal)?
        } else {
            self.definitions.nothing_type
        };
        let high = if let Some(high) = bounds.high {
            self.type_of_tpt_inner_journaled(high, context, info_journal)?
        } else {
            self.definitions.any_type
        };
        Ok(self.store.types.alloc(Type::Bounds { low, high }))
    }
}
