//! Candidate discovery, filtering, and selection for callable overloads.

use super::super::*;
use super::InferredMethodInstantiation;
use crate::typer::contextual::{ExtensionCall, ExtensionLookup};
use crate::typer::expression::SelectedMemberRequest;
use dotty_core::types::MethodParam;
use dotty_core::{Namespace, Symbol, SymbolLinks, TermName};

#[derive(Clone, Copy)]
enum ApplicationFunctionShape {
    Ident(Ident),
    Select {
        selection: dotty_core::ast::Select<Untyped>,
        qualifier: TreeId<Typed>,
        receiver_type: TypeId,
        allow_mutable_local_receiver: bool,
    },
}

// Defer descriptions and owned type evidence until the overload set fails. These IDs
// are consumed inside the same typing transaction, before the caller can roll it back.
enum CandidateFailure {
    Known(OverloadRejection),
    Mismatch {
        written: usize,
        formal: usize,
        expected: TypeId,
        actual: TypeId,
    },
}

impl CandidateFailure {
    fn retain(self, store: &SemanticStore) -> OverloadRejection {
        match self {
            Self::Known(reason) => reason,
            Self::Mismatch {
                written,
                formal,
                actual,
                expected,
            } => OverloadRejection::ArgumentNonConformance {
                argument_index: written,
                parameter_index: formal,
                actual,
                expected,
                actual_description: diagnostic_types::type_description(store, actual),
                expected_description: diagnostic_types::type_description(store, expected),
                types: Box::new(TypeMismatchTypes::capture(store, actual, expected)),
            },
        }
    }
}

fn supported_override_signature(method: &MethodType, store: &SemanticStore) -> bool {
    method.kind == MethodKind::Plain
        && method.params.iter().all(|parameter| {
            !parameter.erased
                && !parameter.varargs
                && !matches!(store.types.try_get(parameter.ty), Some(Type::ByName { .. }))
        })
}

impl SourceTyper<'_> {
    pub(in crate::typer) fn resolve_infix_application_function(
        &mut self,
        request: InfixApplicationRequest,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
        new_mappings: &mut Vec<(SourceId, TreeId<Untyped>)>,
    ) -> Result<ResolvedApplicationFunction, TyperError> {
        let InfixApplicationRequest {
            operator,
            qualifier,
            receiver_type,
            argument_tree,
            context,
            tree_index,
            position,
        } = request;
        if !operator.is_term() {
            return Err(TyperError::InfixOperatorMustBeTerm {
                source: self.source,
                tree_index,
                operator,
            });
        }
        let receiver = self.widen_expression_type_journaled(receiver_type, info_journal, 0)?;
        let receiver = if self.any_equality_operator_name(operator) {
            self.dealias_source_aliases(receiver, info_journal)?
        } else {
            receiver
        };
        if let Err(error) = self.require_stable_selection_prefix(receiver_type, tree_index) {
            // A left-associated infix chain selects on the result of the
            // preceding application. Its widened nominal type is enough to
            // resolve a member without retaining a dependent term prefix.
            if !matches!(
                self.store.types.try_get(receiver),
                Some(Type::TypeRef { .. } | Type::Applied { .. })
            ) {
                return Err(error);
            }
        }
        let receiver = self.this_type_receiver_view(receiver)?;
        let identity_symbol = if self.any_ref_identity_operator_name(operator) {
            self.any_ref_identity_symbol_for_receiver(receiver, operator)?
        } else {
            None
        };
        let mut candidates = if let Some(symbol) = identity_symbol {
            let source_shadows =
                self.source_declares_member_in_source_hierarchy(receiver, operator, info_journal)?;
            // A same-spelled source or trait declaration cannot stand in for
            // the compiler's final AnyRef identity symbol.
            if source_shadows {
                return Err(TyperError::MemberNotFound {
                    source: self.source,
                    tree_index,
                    receiver,
                    name: operator,
                });
            }
            let SymbolInfo::Complete(callable) = self.store.symbols.get(symbol).info else {
                return Err(TyperError::MemberNotFound {
                    source: self.source,
                    tree_index,
                    receiver,
                    name: operator,
                });
            };
            self.validate_overload_callable(symbol, callable)?;
            vec![ApplicationCandidate {
                symbol,
                callable,
                member: None,
                rejection: None,
                instantiation: None,
            }]
        } else if self.any_ref_identity_operator_name(operator)
            && !self.is_external_class_identity_receiver(receiver)
        {
            return Err(TyperError::MemberNotFound {
                source: self.source,
                tree_index,
                receiver,
                name: operator,
            });
        } else if self.any_equality_operator_name(operator)
            && self.is_canonical_any_receiver(receiver)
        {
            let Some(symbol) = self.any_equality_operator_symbol(operator) else {
                return Err(TyperError::MemberNotFound {
                    source: self.source,
                    tree_index,
                    receiver,
                    name: operator,
                });
            };
            let SymbolInfo::Complete(callable) = self.store.symbols.get(symbol).info else {
                return Err(TyperError::MemberNotFound {
                    source: self.source,
                    tree_index,
                    receiver,
                    name: operator,
                });
            };
            self.validate_overload_callable(symbol, callable)?;
            vec![ApplicationCandidate {
                symbol,
                callable,
                member: None,
                rejection: None,
                instantiation: None,
            }]
        } else {
            let mut members = self
                .lookup_overload_members_journaled(receiver, operator, info_journal)
                .map_err(|error| TyperError::MemberLookup(Box::new(error)))?;
            if members.is_empty()
                && self.store.names.resolve(operator.text()) == "+"
                && let Some(string_class) = self.canonical_java_lang_string_class(receiver)
                && self.ensure_java_lang_string_plus(string_class, receiver)?
            {
                members = self
                    .lookup_overload_members_journaled(receiver, operator, info_journal)
                    .map_err(|error| TyperError::MemberLookup(Box::new(error)))?;
            }
            let mut accessible_members = Vec::with_capacity(members.len());
            for member in members {
                if self.is_selected_member_accessible(
                    member.symbol,
                    member.declaring_class,
                    context,
                    tree_index,
                )? {
                    accessible_members.push(member);
                }
            }
            let members = accessible_members;
            if members.is_empty() && !self.any_equality_operator_name(operator) {
                return Err(TyperError::MemberNotFound {
                    source: self.source,
                    tree_index,
                    receiver,
                    name: operator,
                });
            }
            if members
                .iter()
                .any(|member| self.store.symbols.get(member.symbol).kind != SymbolKind::Method)
            {
                return Err(TyperError::MixedApplicationCandidateKinds {
                    source: self.source,
                    tree_index,
                    candidates: members.iter().map(|member| member.symbol).collect(),
                });
            }
            let mut candidates = members
                .into_iter()
                .map(|member| {
                    let callable = self.member_type_on_journaled(&member, info_journal)?;
                    self.validate_overload_callable(member.symbol, callable)?;
                    Ok(ApplicationCandidate {
                        symbol: member.symbol,
                        callable,
                        member: Some(member),
                        rejection: None,
                        instantiation: None,
                    })
                })
                .collect::<Result<Vec<_>, TyperError>>()?;
            if self.any_equality_operator_name(operator) {
                let Some(symbol) = self.any_equality_operator_symbol(operator) else {
                    return Err(TyperError::MemberNotFound {
                        source: self.source,
                        tree_index,
                        receiver,
                        name: operator,
                    });
                };
                let SymbolInfo::Complete(callable) = self.store.symbols.get(symbol).info else {
                    return Err(TyperError::MemberNotFound {
                        source: self.source,
                        tree_index,
                        receiver,
                        name: operator,
                    });
                };
                self.validate_overload_callable(symbol, callable)?;
                candidates.push(ApplicationCandidate {
                    symbol,
                    callable,
                    member: None,
                    rejection: None,
                    instantiation: None,
                });
            }
            candidates
        };

        let typed =
            self.type_value_expression_inner(argument_tree, context, info_journal, new_mappings)?;
        let own_type = self.typed_arena.get(typed).ty;
        let canonical_identity =
            candidates.len() == 1 && self.is_any_ref_identity_symbol(candidates[0].symbol);
        let widened_type = if canonical_identity {
            if let Some(view) = self.any_ref_identity_argument_view(own_type)? {
                view
            } else {
                let widened = self.widen_expression_type_journaled(own_type, info_journal, 0)?;
                self.any_ref_identity_argument_view(widened)?
                    .unwrap_or(widened)
            }
        } else {
            self.widen_expression_type_journaled(own_type, info_journal, 0)?
        };
        let widened_type = if self.any_equality_operator_name(operator) {
            self.dealias_source_aliases(widened_type, info_journal)?
        } else {
            widened_type
        };
        let arguments = [TypedArgument {
            typed,
            own_type,
            widened_type,
        }];

        let mut completed_relation_types = std::collections::HashSet::new();
        self.complete_relation_type(widened_type, info_journal, &mut completed_relation_types, 0)?;
        for candidate in &candidates {
            if let Some(Type::Method(method)) = self.store.types.try_get(candidate.callable) {
                let parameter_types: Vec<_> = method.params.iter().map(|param| param.ty).collect();
                for parameter_type in parameter_types {
                    self.complete_relation_type(
                        parameter_type,
                        info_journal,
                        &mut completed_relation_types,
                        0,
                    )?;
                    if self.any_equality_operator_name(operator) {
                        self.dealias_source_aliases(parameter_type, info_journal)?;
                    }
                }
            }
        }

        let universal_candidate = if self.any_equality_operator_name(operator) {
            candidates
                .iter()
                .position(|candidate| self.is_any_equality_symbol(candidate.symbol))
                .map(|index| candidates.remove(index))
        } else {
            None
        };
        self.remove_overridden_overload_candidates(&mut candidates, tree_index)?;
        if let Some(universal_candidate) = universal_candidate {
            candidates.push(universal_candidate);
        }
        let winner = if self.any_equality_operator_name(operator) {
            let universal_candidate = candidates
                .iter()
                .position(|candidate| self.is_any_equality_symbol(candidate.symbol))
                .map(|index| candidates.remove(index));
            if let Some(universal_candidate) = universal_candidate {
                if candidates.is_empty() {
                    self.require_compatible_universal_equality(
                        receiver,
                        widened_type,
                        tree_index,
                        info_journal,
                    )?;
                    universal_candidate
                } else {
                    match self.choose_method_overload_candidate(
                        &mut candidates,
                        &arguments,
                        tree_index,
                        ApplyKind::Regular,
                        info_journal,
                    ) {
                        Ok(winner) => winner,
                        Err(TyperError::OverloadApplicationNoApplicable { .. }) => {
                            self.require_compatible_universal_equality(
                                receiver,
                                widened_type,
                                tree_index,
                                info_journal,
                            )?;
                            universal_candidate
                        }
                        Err(error) => return Err(error),
                    }
                }
            } else {
                self.choose_method_overload_candidate(
                    &mut candidates,
                    &arguments,
                    tree_index,
                    ApplyKind::Regular,
                    info_journal,
                )?
            }
        } else {
            self.choose_method_overload_candidate(
                &mut candidates,
                &arguments,
                tree_index,
                ApplyKind::Regular,
                info_journal,
            )?
        };
        if winner
            .member
            .is_some_and(|member| member.symbol != winner.symbol)
        {
            return Err(TyperError::MalformedOverloadCandidate {
                symbol: winner.symbol,
                callable: winner.callable,
            });
        }
        let function_type = self.store.types.alloc(Type::TermRef {
            prefix: receiver_type,
            target: TermRefTarget::Symbol(winner.symbol),
        });
        let function = TypedAstBuilder::new(&mut self.typed_arena, &self.store.types).select(
            qualifier,
            operator,
            false,
            function_type,
            position,
        );
        let member_type = winner
            .instantiation
            .as_ref()
            .map_or(winner.callable, |i| i.binder);
        self.retain_member_type(function_type, member_type);
        if let Some(instantiation) = winner.instantiation {
            self.typed_index
                .record_method_instantiation(function, instantiation.with_function(function));
        }
        Ok(ResolvedApplicationFunction {
            typed: function,
            callable: winner.callable,
            arguments: arguments.into(),
            argument_trees: None,
        })
    }

    /// Returns the class identity for the JDK's `java.lang.String`, without
    /// accepting a same-spelled source or TASTy class as the compiler intrinsic.
    pub(in crate::typer) fn canonical_java_lang_string_class(
        &self,
        receiver: TypeId,
    ) -> Option<SymbolId> {
        let Some(Type::TypeRef {
            target: TypeRefTarget::Symbol(class),
            ..
        }) = self.store.types.try_get(receiver)
        else {
            return None;
        };
        if !self.store.symbols.contains(*class) {
            return None;
        }
        if !self.is_canonical_java_lang_string_symbol(*class) {
            return None;
        }
        Some(*class)
    }

    pub(in crate::typer) fn is_canonical_java_lang_string_symbol(&self, class: SymbolId) -> bool {
        if !self.store.symbols.contains(class) {
            return false;
        }
        let string = self.store.symbols.get(class);
        if string.kind != SymbolKind::Class
            || !matches!(string.origin, SymbolOrigin::Classfile(_))
            || !string.name.is_type()
            || self.store.names.resolve(string.name.text()) != "String"
        {
            return false;
        }
        let Some(lang) = string.owner else {
            return false;
        };
        if !self.store.symbols.contains(lang) {
            return false;
        }
        let lang_symbol = self.store.symbols.get(lang);
        if lang_symbol.kind != SymbolKind::Package
            || !lang_symbol.name.is_term()
            || self.store.names.resolve(lang_symbol.name.text()) != "lang"
        {
            return false;
        }
        let Some(java) = lang_symbol.owner else {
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

    /// Installs Scala 3.9's compiler-synthesized `String.+(Any): String` on
    /// the already-validated JDK class when the classfile member index omits it.
    fn ensure_java_lang_string_plus(
        &mut self,
        string_class: SymbolId,
        string_type: TypeId,
    ) -> Result<bool, TyperError> {
        let name = Name::new(self.store.names.intern("+"), Namespace::Term);
        let SymbolInfo::Complete(class_info_id) = self.store.symbols.get(string_class).info else {
            return Ok(false);
        };
        let Some(Type::ClassInfo(class_info)) = self.store.types.try_get(class_info_id) else {
            return Ok(false);
        };
        if class_info.class != string_class || !self.store.scopes.contains(class_info.declarations)
        {
            return Ok(false);
        }
        let declarations = class_info.declarations;
        let declaration_scope = self.store.scopes.get(declarations);
        if declaration_scope.owner != Some(string_class) {
            return Ok(false);
        }
        if declaration_scope.lookup_all(&name).iter().any(|symbol| {
            self.store.symbols.contains(*symbol)
                && self.store.symbols.get(*symbol).kind == SymbolKind::Method
        }) {
            return Ok(false);
        }
        if !declaration_scope.lookup_all(&name).is_empty() {
            return Ok(false);
        }

        let method_info = self.store.types.alloc(Type::Method(MethodType {
            params: vec![MethodParam {
                name: TermName::new(self.store.names.intern("other")),
                ty: self.definitions.any_type,
                erased: false,
                varargs: false,
            }],
            result: string_type,
            kind: MethodKind::Plain,
        }));
        let symbol = self.store.symbols.alloc(Symbol {
            name,
            owner: Some(string_class),
            kind: SymbolKind::Method,
            flags: SymbolFlags::FINAL,
            visibility: Visibility::Public,
            info: SymbolInfo::Complete(method_info),
            origin: SymbolOrigin::Builtin,
            annotations: Vec::new(),
            position: None,
            links: SymbolLinks::default(),
        });
        self.store.scopes.get_mut(declarations).enter(name, symbol);
        self.synthetic_class_member_entries
            .push((declarations, symbol));
        Ok(true)
    }

    fn require_compatible_universal_equality(
        &mut self,
        left: TypeId,
        right: TypeId,
        tree_index: u32,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
    ) -> Result<(), TyperError> {
        if self.universal_equality_operands_compatible(left, right, info_journal)? {
            Ok(())
        } else {
            Err(TyperError::IncompatibleEqualityOperands {
                source: self.source,
                tree_index,
                left,
                right,
            })
        }
    }

    pub(in crate::typer) fn resolve_overloaded_application_function(
        &mut self,
        request: ApplicationRequest<'_>,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
        new_mappings: &mut Vec<(SourceId, TreeId<Untyped>)>,
    ) -> Result<Option<ResolvedApplicationFunction>, TyperError> {
        let ApplicationRequest {
            function_tree,
            argument_trees,
            application_kind,
            context,
            tree_index: application_tree_index,
            ..
        } = request;
        let Some(function_node) = self.arena.try_get(function_tree).cloned() else {
            return Err(TyperError::TreeOutsideArena {
                source: self.source,
                tree_index: function_tree.index(),
            });
        };
        let (mut candidates, function_shape) = match function_node.kind {
            TreeKind::Ident(ident) => {
                let candidates = self.expression_term_candidates_with_inherited(
                    ident.name,
                    context,
                    function_tree.index(),
                    function_node.position,
                    info_journal,
                )?;
                if candidates
                    .iter()
                    .any(|symbol| self.is_deferred_case_class_companion_apply(ident.name, *symbol))
                {
                    return Err(TyperError::OverloadedSelectionDeferred {
                        source: self.source,
                        tree_index: application_tree_index,
                        name: ident.name,
                    });
                }
                if candidates.len() <= 1 {
                    return Ok(None);
                }
                if candidates
                    .iter()
                    .any(|symbol| self.store.symbols.get(*symbol).kind != SymbolKind::Method)
                {
                    return Err(TyperError::MixedApplicationCandidateKinds {
                        source: self.source,
                        tree_index: application_tree_index,
                        candidates,
                    });
                }
                (
                    candidates
                        .into_iter()
                        .map(|symbol| {
                            let callable =
                                self.completed_expression_symbol_info(symbol, info_journal)?;
                            self.validate_overload_callable(symbol, callable)?;
                            Ok(ApplicationCandidate {
                                symbol,
                                callable,
                                member: None,
                                rejection: None,
                                instantiation: None,
                            })
                        })
                        .collect::<Result<Vec<_>, TyperError>>()?,
                    ApplicationFunctionShape::Ident(ident),
                )
            }
            TreeKind::Select(selection) if selection.name.is_term() => {
                let qualifier = self.type_selection_qualifier(
                    selection.qualifier,
                    context,
                    function_tree.index(),
                    function_node.position,
                    info_journal,
                    new_mappings,
                )?;
                let receiver_type = self.typed_arena.get(qualifier).ty;
                let receiver =
                    self.widen_expression_type_journaled(receiver_type, info_journal, 0)?;
                let receiver_view = self.this_type_receiver_view(receiver)?;
                if self.store.names.resolve(selection.name.text()) == "apply"
                    && let Some(Type::TypeRef {
                        target: TypeRefTarget::Symbol(module_class),
                        ..
                    }) = self.store.types.try_get(receiver_view)
                    && self
                        .deferred_case_class_for_module_class(*module_class)
                        .is_some()
                {
                    return Err(TyperError::OverloadedSelectionDeferred {
                        source: self.source,
                        tree_index: application_tree_index,
                        name: selection.name,
                    });
                }
                let java_class_qualifier = self.is_java_class_qualifier(qualifier);
                let identity_symbol = if !java_class_qualifier
                    && self.any_ref_identity_operator_name(selection.name)
                {
                    self.any_ref_identity_symbol_for_receiver(receiver_view, selection.name)?
                } else {
                    None
                };
                if let Some(symbol) = identity_symbol {
                    let source_shadows = self.source_declares_member_in_source_hierarchy(
                        receiver_view,
                        selection.name,
                        info_journal,
                    )?;
                    // Do not let an overload set hide a source declaration
                    // that shadows the compiler-owned AnyRef identity member.
                    if source_shadows {
                        return Err(TyperError::MemberNotFound {
                            source: self.source,
                            tree_index: function_tree.index(),
                            receiver: receiver_view,
                            name: selection.name,
                        });
                    }
                    let SymbolInfo::Complete(callable) = self.store.symbols.get(symbol).info else {
                        return Err(TyperError::MemberNotFound {
                            source: self.source,
                            tree_index: function_tree.index(),
                            receiver: receiver_view,
                            name: selection.name,
                        });
                    };
                    self.validate_overload_callable(symbol, callable)?;
                    let allow_mutable_local_receiver =
                        self.is_mutable_local_selection_receiver(qualifier, receiver_type);
                    if !allow_mutable_local_receiver {
                        self.require_stable_application_selection_prefix(
                            qualifier,
                            receiver_type,
                            function_tree.index(),
                        )?;
                    }
                    (
                        vec![ApplicationCandidate {
                            symbol,
                            callable,
                            member: None,
                            rejection: None,
                            instantiation: None,
                        }],
                        ApplicationFunctionShape::Select {
                            selection,
                            qualifier,
                            receiver_type,
                            allow_mutable_local_receiver,
                        },
                    )
                } else if !java_class_qualifier
                    && self.any_ref_identity_operator_name(selection.name)
                    && !self.is_external_class_identity_receiver(receiver_view)
                {
                    return Err(TyperError::MemberNotFound {
                        source: self.source,
                        tree_index: function_tree.index(),
                        receiver: receiver_view,
                        name: selection.name,
                    });
                } else {
                    let mut members = match self.lookup_overload_members_journaled(
                        receiver_view,
                        selection.name,
                        info_journal,
                    ) {
                        Ok(members) => members,
                        Err(error) => {
                            return Err(TyperError::MemberLookup(Box::new(error)));
                        }
                    };
                    if members.is_empty()
                        && !java_class_qualifier
                        && self.store.names.resolve(selection.name.text()) == "+"
                        && let Some(string_class) =
                            self.canonical_java_lang_string_class(receiver_view)
                        && self.ensure_java_lang_string_plus(string_class, receiver_view)?
                    {
                        members = match self.lookup_overload_members_journaled(
                            receiver_view,
                            selection.name,
                            info_journal,
                        ) {
                            Ok(members) => members,
                            Err(error) => {
                                return Err(TyperError::MemberLookup(Box::new(error)));
                            }
                        };
                    }
                    let had_inaccessible_member = if !java_class_qualifier {
                        let original_len = members.len();
                        let mut accessible_members = Vec::with_capacity(members.len());
                        for member in members {
                            if self.is_selected_member_accessible(
                                member.symbol,
                                member.declaring_class,
                                context,
                                function_tree.index(),
                            )? {
                                accessible_members.push(member);
                            }
                        }
                        members = accessible_members;
                        members.len() < original_len
                    } else {
                        false
                    };
                    if java_class_qualifier {
                        members.retain(|member| {
                            self.store.symbols.contains(member.symbol)
                                && self
                                    .store
                                    .symbols
                                    .get(member.symbol)
                                    .flags
                                    .contains(SymbolFlags::STATIC)
                        });
                    }
                    if members.is_empty() {
                        if java_class_qualifier || had_inaccessible_member {
                            return Err(TyperError::MemberNotFound {
                                source: self.source,
                                tree_index: function_tree.index(),
                                receiver: receiver_view,
                                name: selection.name,
                            });
                        }
                        if let Some(resolved) = self.resolve_local_extension_application(
                            selection,
                            qualifier,
                            request,
                            info_journal,
                            new_mappings,
                        )? {
                            return Ok(Some(resolved));
                        }
                        self.require_stable_application_selection_prefix(
                            qualifier,
                            receiver_type,
                            function_tree.index(),
                        )?;
                        return Ok(None);
                    }
                    if members.len() == 1 && !had_inaccessible_member {
                        // Default replay binds a non-stable receiver before selecting
                        // the copy getter(s). Keep the original polymorphic signature
                        // until their result types participate in inference.
                        if argument_trees.is_empty()
                            && application_kind == ApplyKind::Regular
                            && self
                                .generated_case_class_for_copy(members[0].symbol)
                                .is_some()
                        {
                            let callable =
                                self.member_type_on_journaled(&members[0], info_journal)?;
                            let reference = self
                                .store
                                .types
                                .alloc(Type::term_ref(receiver_type, members[0].symbol));
                            let typed =
                                TypedAstBuilder::new(&mut self.typed_arena, &self.store.types)
                                    .select(
                                        qualifier,
                                        selection.name,
                                        selection.backquoted,
                                        reference,
                                        function_node.position,
                                    );
                            self.record_typed_child(function_tree, typed, new_mappings)?;
                            return Ok(Some(ResolvedApplicationFunction {
                                typed,
                                callable,
                                arguments: vec![],
                                argument_trees: None,
                            }));
                        }
                        // Only a call to one already-applicable method may read
                        // a mutable local receiver; selecting a member as a value
                        // still requires the ordinary stable-prefix check.
                        let mutable_local_method_call =
                            if self.store.symbols.get(members[0].symbol).kind == SymbolKind::Method
                            {
                                let applicability = self.single_member_application_applicability(
                                    &members[0],
                                    argument_trees,
                                    context,
                                    application_kind,
                                    info_journal,
                                    new_mappings,
                                )?;
                                if applicability == Some(false)
                                    && let Some(resolved) = self
                                        .resolve_local_extension_application(
                                            selection,
                                            qualifier,
                                            request,
                                            info_journal,
                                            new_mappings,
                                        )?
                                {
                                    return Ok(Some(resolved));
                                }
                                applicability == Some(true)
                                    && self.is_mutable_local_selection_receiver(
                                        qualifier,
                                        receiver_type,
                                    )
                            } else {
                                false
                            };
                        if !mutable_local_method_call && !java_class_qualifier {
                            self.require_stable_application_selection_prefix(
                                qualifier,
                                receiver_type,
                                function_tree.index(),
                            )?;
                            return Ok(None);
                        }
                    }
                    if members.iter().any(|member| {
                        self.store.symbols.get(member.symbol).kind != SymbolKind::Method
                    }) {
                        self.require_stable_application_selection_prefix(
                            qualifier,
                            receiver_type,
                            function_tree.index(),
                        )?;
                        return Err(TyperError::MixedApplicationCandidateKinds {
                            source: self.source,
                            tree_index: application_tree_index,
                            candidates: members.iter().map(|member| member.symbol).collect(),
                        });
                    }
                    let allow_mutable_local_receiver = members.len() == 1
                        && self.is_mutable_local_selection_receiver(qualifier, receiver_type);
                    let candidates = members
                        .into_iter()
                        .map(|member| {
                            let callable = self.member_type_on_journaled(&member, info_journal)?;
                            self.validate_overload_callable(member.symbol, callable)?;
                            Ok(ApplicationCandidate {
                                symbol: member.symbol,
                                callable,
                                member: Some(member),
                                rejection: None,
                                instantiation: None,
                            })
                        })
                        .collect::<Result<Vec<_>, TyperError>>()?;
                    (
                        candidates,
                        ApplicationFunctionShape::Select {
                            selection,
                            qualifier,
                            receiver_type,
                            allow_mutable_local_receiver,
                        },
                    )
                }
            }
            _ => return Ok(None),
        };

        let canonical_identity_application =
            candidates.len() == 1 && self.is_any_ref_identity_symbol(candidates[0].symbol);
        let named =
            application_kind == ApplyKind::Regular && self.has_named_arguments(argument_trees);
        let mut arguments = Vec::with_capacity(argument_trees.len());
        for (argument_index, source_argument) in argument_trees.iter().enumerate() {
            let label = match &self.arena.get(*source_argument).kind {
                TreeKind::NamedArg(arg) if named => Some(arg),
                _ => None,
            };
            let argument_tree = label.map_or(source_argument, |a| &a.arg);
            let poly_binder = if candidates.len() == 1
                && matches!(
                    self.store.types.try_get(candidates[0].callable),
                    Some(Type::Poly(_))
                ) {
                Some(candidates[0].callable)
            } else {
                None
            };
            let expected = if candidates.len() == 1 {
                let callable = candidates[0].callable;
                let callable = match self.store.types.try_get(callable) {
                    Some(Type::Poly(poly)) => poly.result,
                    _ => callable,
                };
                match self.store.types.try_get(callable) {
                    Some(Type::Method(method)) => label
                        .map_or_else(
                            || method.params.get(argument_index),
                            |arg| method.params.iter().find(|p| *p.name.as_name() == arg.name),
                        )
                        .map(|parameter| match self.store.types.try_get(parameter.ty) {
                            Some(Type::ByName { result }) => *result,
                            _ => parameter.ty,
                        }),
                    _ => None,
                }
            } else {
                None
            };
            let untyped_lambda = self.is_function_literal_value(*argument_tree);
            let typed = if untyped_lambda {
                if let Some(expected) = expected {
                    self.type_value_expression_expected_with_poly_binder(
                        *argument_tree,
                        context,
                        expected,
                        poly_binder,
                        info_journal,
                        new_mappings,
                    )?
                } else {
                    self.type_value_expression_inner(
                        *argument_tree,
                        context,
                        info_journal,
                        new_mappings,
                    )?
                }
            } else {
                self.type_value_expression_inner(
                    *argument_tree,
                    context,
                    info_journal,
                    new_mappings,
                )?
            };
            let own_type = self.typed_arena.get(typed).ty;
            // String constants have exact singleton relations but no modeled
            // underlying String type to widen to. Keep the raw type until a
            // candidate's parameter type determines whether the constant is
            // needed.
            let widened_type = if canonical_identity_application {
                let widened = self.widen_expression_type_journaled(own_type, info_journal, 0)?;
                self.any_ref_identity_argument_view(widened)?
                    .unwrap_or(widened)
            } else if matches!(
                self.store.types.try_get(own_type),
                Some(Type::Constant(dotty_core::Constant::String(_)))
            ) {
                own_type
            } else {
                self.widen_expression_type_journaled(own_type, info_journal, 0)?
            };
            arguments.push(TypedArgument {
                typed,
                own_type,
                widened_type,
            });
        }

        let mut completed_relation_types = std::collections::HashSet::new();
        for argument in &arguments {
            self.complete_relation_type(
                argument.widened_type,
                info_journal,
                &mut completed_relation_types,
                0,
            )?;
        }
        for candidate in &candidates {
            if let Some(Type::Method(method)) = self.store.types.try_get(candidate.callable) {
                let parameter_types: Vec<_> = method.params.iter().map(|param| param.ty).collect();
                for parameter_type in parameter_types {
                    self.complete_relation_type(
                        parameter_type,
                        info_journal,
                        &mut completed_relation_types,
                        0,
                    )?;
                }
            }
        }

        self.remove_overridden_overload_candidates(&mut candidates, application_tree_index)?;

        let overload_store_checkpoint = self.store.checkpoint();
        let overload_resolver_checkpoint = self.resolver.checkpoint();
        let overload_type_index_checkpoint = self.type_index.checkpoint();
        let overload_journal_checkpoint = info_journal.len();
        let choice = if named {
            self.instantiate_generic_overload_candidates_with_names(
                &mut candidates,
                &arguments,
                application_tree_index,
                application_kind,
                false,
                Some(argument_trees),
                info_journal,
            )?;
            self.rank_overload_candidates(
                &candidates,
                &arguments,
                application_tree_index,
                application_kind,
                false,
                Some(argument_trees),
            )
        } else {
            self.choose_method_overload_candidate(
                &mut candidates,
                &arguments,
                application_tree_index,
                application_kind,
                info_journal,
            )
        };
        let winner = match choice {
            Ok(winner) => winner,
            Err(error @ TyperError::OverloadApplicationNoApplicable { .. }) => {
                for (symbol, previous) in info_journal[overload_journal_checkpoint..]
                    .iter()
                    .rev()
                    .copied()
                {
                    if self.store.symbols.contains(symbol) {
                        self.store.symbols.set_info(symbol, previous);
                    }
                }
                info_journal.truncate(overload_journal_checkpoint);
                self.resolver
                    .rollback_to(self.store, overload_resolver_checkpoint);
                self.store.rollback_to(overload_store_checkpoint);
                self.type_index.restore(overload_type_index_checkpoint);
                if let ApplicationFunctionShape::Select {
                    selection,
                    qualifier,
                    ..
                } = &function_shape
                    && let Some(resolved) = self.resolve_local_extension_application(
                        *selection,
                        *qualifier,
                        request,
                        info_journal,
                        new_mappings,
                    )?
                {
                    return Ok(Some(resolved));
                }
                if let ApplicationFunctionShape::Select {
                    qualifier,
                    receiver_type,
                    ..
                } = &function_shape
                    && !self.is_java_class_qualifier(*qualifier)
                {
                    self.require_stable_application_selection_prefix(
                        *qualifier,
                        *receiver_type,
                        function_tree.index(),
                    )?;
                }
                return Err(error);
            }
            Err(error) => {
                if let ApplicationFunctionShape::Select {
                    qualifier,
                    receiver_type,
                    ..
                } = &function_shape
                    && !self.is_java_class_qualifier(*qualifier)
                {
                    self.require_stable_application_selection_prefix(
                        *qualifier,
                        *receiver_type,
                        function_tree.index(),
                    )?;
                }
                return Err(error);
            }
        };
        let function_type = match function_shape {
            ApplicationFunctionShape::Ident(ident) => self.type_resolved_identifier_expression(
                winner.symbol,
                ident,
                function_node.position,
                context,
                function_tree.index(),
                info_journal,
            )?,
            ApplicationFunctionShape::Select {
                selection,
                qualifier,
                receiver_type,
                allow_mutable_local_receiver,
            } => {
                if !allow_mutable_local_receiver && !self.is_java_class_qualifier(qualifier) {
                    self.require_stable_application_selection_prefix(
                        qualifier,
                        receiver_type,
                        function_tree.index(),
                    )?;
                }
                if winner
                    .member
                    .is_some_and(|member| member.symbol != winner.symbol)
                {
                    return Err(TyperError::MalformedOverloadCandidate {
                        symbol: winner.symbol,
                        callable: winner.callable,
                    });
                }
                let ty = self.store.types.alloc(Type::TermRef {
                    prefix: receiver_type,
                    target: TermRefTarget::Symbol(winner.symbol),
                });
                TypedAstBuilder::new(&mut self.typed_arena, &self.store.types).select(
                    qualifier,
                    selection.name,
                    selection.backquoted,
                    ty,
                    function_node.position,
                )
            }
        };
        self.record_typed_child(function_tree, function_type, new_mappings)?;
        let member_type = winner
            .instantiation
            .as_ref()
            .map_or(winner.callable, |i| i.binder);
        self.retain_member_type(self.typed_arena.get(function_type).ty, member_type);
        if let Some(instantiation) = winner.instantiation {
            self.typed_index.record_method_instantiation(
                function_type,
                instantiation.with_function(function_type),
            );
        }
        Ok(Some(ResolvedApplicationFunction {
            typed: function_type,
            callable: winner.callable,
            arguments,
            argument_trees: None,
        }))
    }

    fn resolve_local_extension_application(
        &mut self,
        selection: dotty_core::ast::Select<Untyped>,
        qualifier: TreeId<Typed>,
        request: ApplicationRequest<'_>,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
        new_mappings: &mut Vec<(SourceId, TreeId<Untyped>)>,
    ) -> Result<Option<ResolvedApplicationFunction>, TyperError> {
        let ApplicationRequest {
            function_tree,
            argument_trees,
            application_kind,
            context,
            tree_index: application_tree_index,
            following_using,
        } = request;
        if application_kind != ApplyKind::Regular {
            return Ok(None);
        }
        let names = match self.expression_term_candidates(
            selection.name,
            context,
            function_tree.index(),
            self.arena.get(function_tree).position,
        ) {
            Ok(names) => names,
            Err(TyperError::TermNameNotFound { .. }) => Vec::new(),
            Err(error) => return Err(error),
        };
        let receiver_own_type = self.typed_arena.get(qualifier).ty;
        let receiver_widened_type =
            self.widen_expression_type_journaled(receiver_own_type, info_journal, 0)?;
        let mut extensions = names.into_iter().filter(|symbol| {
            self.local_methods.contains_symbol(*symbol)
                && self
                    .store
                    .symbols
                    .get(*symbol)
                    .flags
                    .contains(SymbolFlags::EXTENSION)
        });
        let mut typed_arguments = None;
        let local_extension = extensions.next();
        let (typed_function, signature) = if let Some(symbol) = local_extension {
            if extensions.next().is_some() {
                return Err(TyperError::OverloadedSelectionDeferred {
                    source: self.source,
                    tree_index: application_tree_index,
                    name: selection.name,
                });
            }
            let Some(clauses) = self.extension_prefix_clauses(symbol) else {
                return Ok(None);
            };
            if clauses.len() != 1 || clauses[0].len() != 1 {
                return Ok(None);
            }
            let signature = self.completed_expression_symbol_info(symbol, info_journal)?;
            let reference = self.type_resolved_identifier_expression(
                symbol,
                Ident {
                    name: selection.name,
                    backquoted: selection.backquoted,
                },
                self.arena.get(function_tree).position,
                context,
                function_tree.index(),
                info_journal,
            )?;
            (reference, signature)
        } else {
            match self.contextual_extension(
                selection.name,
                receiver_widened_type,
                context,
                function_tree.index(),
                Some(ExtensionCall {
                    expected_result: self.expected_value_at(application_tree_index),
                    following_using,
                    arguments: argument_trees,
                    typed_arguments: &mut typed_arguments,
                    mappings: new_mappings,
                }),
                info_journal,
            )? {
                ExtensionLookup::Selected(function, signature) => (function, signature),
                ExtensionLookup::Missing(Some(error)) if let Some(arguments) = typed_arguments => {
                    let request = SelectedMemberRequest {
                        source_qualifier: Some(selection.qualifier),
                        qualifier,
                        tree_index: function_tree.index(),
                        name: selection.name,
                        backquoted: selection.backquoted,
                        position: self.arena.get(function_tree).position,
                        context,
                    };
                    let Some(typed) = self.select_member_after_conversion(
                        request,
                        receiver_widened_type,
                        info_journal,
                    )?
                    else {
                        return Err(error);
                    };
                    let callable = self.widen_expression_type_journaled(
                        self.typed_arena.get(typed).ty,
                        info_journal,
                        0,
                    )?;
                    self.record_typed_child(function_tree, typed, new_mappings)?;
                    return Ok(Some(ResolvedApplicationFunction {
                        typed,
                        callable,
                        arguments,
                        argument_trees: None,
                    }));
                }
                ExtensionLookup::Missing(_) => return Ok(None),
            }
        };
        let Some(Type::Method(receiver_clause)) = self.store.types.try_get(signature).cloned()
        else {
            return Ok(None);
        };
        if receiver_clause.kind != MethodKind::Plain || receiver_clause.params.len() != 1 {
            return Ok(None);
        }
        let mut callable = receiver_clause.result;
        let mut type_arguments = Vec::new();
        if let Some(Type::Poly(poly)) = self.store.types.try_get(callable).cloned() {
            if local_extension.is_some() || self.generic_extension_formal(callable).is_none() {
                return Ok(None);
            }
            let arguments = match &mut typed_arguments {
                Some(arguments) => arguments,
                slot @ None => slot.insert(self.type_extension_arguments(
                    argument_trees,
                    context,
                    info_journal,
                    new_mappings,
                )?),
            };
            type_arguments = self.infer_poly_application_arguments(
                PolyApplicationInference {
                    binder: callable,
                    poly: &poly,
                    arguments,
                    application_kind,
                    tree_index: application_tree_index,
                    unused_covariant_parameter: None,
                },
                info_journal,
            )?;
            let instantiated =
                dotty_core::types::instantiate_poly(self.store, callable, &type_arguments)
                    .map_err(TyperError::PolyInstantiation)?;
            self.check_explicit_type_argument_bounds(
                type_arguments[0],
                instantiated.bounds[0],
                0,
                argument_trees[0].index(),
                info_journal,
            )?;
            callable = instantiated.result;
        }
        let Some(Type::Method(method)) = self.store.types.try_get(callable).cloned() else {
            return Ok(None);
        };
        if !supported_override_signature(&method, self.store)
            || self.type_contains_param_ref(method.result, callable)?
            || matches!(self.store.types.try_get(method.result), Some(Type::Poly(_)))
            || matches!(self.store.types.try_get(method.result), Some(Type::Method(next)) if next.kind==MethodKind::Plain)
            || argument_trees.len() != method.params.len()
        {
            return Ok(None);
        }
        let receiver_parameter = receiver_clause.params[0];
        match self.conforms(receiver_widened_type, receiver_parameter.ty) {
            Ok(true) => {}
            Ok(false) => return Ok(None),
            Err(error) => {
                return Err(TyperError::ApplicationArgumentConformanceUnsupported {
                    source: self.source,
                    tree_index: application_tree_index,
                    argument_index: 0,
                    argument_tree: None,
                    actual: receiver_widened_type,
                    expected: receiver_parameter.ty,
                    error: Box::new(error),
                    types: Box::new(crate::TypeComparisonTypes::capture(
                        self.store,
                        receiver_widened_type,
                        receiver_parameter.ty,
                    )),
                });
            }
        }
        let receiver = TypedArgument {
            typed: qualifier,
            own_type: receiver_own_type,
            widened_type: receiver_widened_type,
        };
        let arguments = match typed_arguments {
            Some(arguments) => arguments,
            None => {
                self.type_extension_arguments(argument_trees, context, info_journal, new_mappings)?
            }
        };
        for (index, argument) in arguments.iter().enumerate() {
            let expected = method.params[index].ty;
            let actual =
                self.adapt_expression_type_to_expected(argument.own_type, expected, info_journal)?;
            match self.conforms(actual, expected) {
                Ok(true) => {}
                Ok(false) => return Ok(None),
                Err(error) => {
                    let written = argument_trees[index];
                    let value = match &self.arena.get(written).kind {
                        TreeKind::NamedArg(named) => named.arg,
                        _ => written,
                    };
                    return Err(TyperError::ApplicationArgumentConformanceUnsupported {
                        source: self.source,
                        tree_index: application_tree_index,
                        argument_index: index,
                        argument_tree: Some(value),
                        actual,
                        expected,
                        error: Box::new(error),
                        types: Box::new(crate::TypeComparisonTypes::capture(
                            self.store, actual, expected,
                        )),
                    });
                }
            }
        }
        let typed = TypedAstBuilder::new(&mut self.typed_arena, &self.store.types).apply_with_kind(
            typed_function,
            vec![receiver.typed],
            ApplyKind::Regular,
            receiver_clause.result,
            self.arena.get(function_tree).position,
        );
        self.record_typed_child(function_tree, typed, new_mappings)?;
        let typed = if type_arguments.is_empty() {
            typed
        } else {
            let position = self.arena.get(function_tree).position;
            let mut builder = TypedAstBuilder::new(&mut self.typed_arena, &self.store.types);
            let args = type_arguments
                .into_iter()
                .map(|ty| builder.type_tree(ty, position))
                .collect();
            builder.type_apply(typed, args, callable, position)
        };
        Ok(Some(ResolvedApplicationFunction {
            typed,
            callable,
            arguments,
            argument_trees: None,
        }))
    }

    pub(in crate::typer) fn type_extension_arguments(
        &mut self,
        argument_trees: &[TreeId<Untyped>],
        context: ExpressionContext,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
        new_mappings: &mut Vec<(SourceId, TreeId<Untyped>)>,
    ) -> Result<Vec<TypedArgument>, TyperError> {
        let mut arguments = Vec::with_capacity(argument_trees.len());
        for argument_tree in argument_trees {
            let typed = self.type_value_expression_inner(
                *argument_tree,
                context,
                info_journal,
                new_mappings,
            )?;
            let own_type = self.typed_arena.get(typed).ty;
            let widened_type = self.widen_expression_type_journaled(own_type, info_journal, 0)?;
            arguments.push(TypedArgument {
                typed,
                own_type,
                widened_type,
            });
        }
        Ok(arguments)
    }

    fn single_member_application_applicability(
        &mut self,
        member: &MemberCandidate,
        argument_trees: &[TreeId<Untyped>],
        context: ExpressionContext,
        application_kind: ApplyKind,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
        new_mappings: &mut Vec<(SourceId, TreeId<Untyped>)>,
    ) -> Result<Option<bool>, TyperError> {
        let callable = self.member_type_on_journaled(member, info_journal)?;
        let Some(Type::Method(method)) = self.store.types.try_get(callable).cloned() else {
            return Ok(None);
        };
        if !application_kind_accepts(application_kind, method.kind) {
            return Ok(Some(false));
        }
        // The resolved call binds names before typing their right-hand sides.
        if self.has_named_arguments(argument_trees) {
            return Ok(None);
        }
        if argument_trees.len() != method.params.len() {
            return Ok(Some(false));
        }
        if method.params.iter().any(|parameter| {
            parameter.erased
                || parameter.varargs
                || matches!(
                    self.store.types.try_get(parameter.ty),
                    Some(Type::ByName { .. })
                )
        }) || self.type_contains_param_ref(method.result, callable)?
        {
            return Ok(None);
        }
        for (tree, parameter) in argument_trees.iter().zip(&method.params) {
            let typed =
                self.type_value_expression_inner(*tree, context, info_journal, new_mappings)?;
            let actual = self.adapt_expression_type_to_expected(
                self.typed_arena.get(typed).ty,
                parameter.ty,
                info_journal,
            )?;
            match self.conforms(actual, parameter.ty) {
                Ok(true) => {}
                Ok(false) => return Ok(Some(false)),
                Err(_) => return Ok(None),
            }
        }
        Ok(Some(true))
    }

    pub(in crate::typer) fn choose_method_overload_candidate(
        &mut self,
        candidates: &mut [ApplicationCandidate],
        arguments: &[TypedArgument],
        tree_index: u32,
        application_kind: ApplyKind,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
    ) -> Result<ApplicationCandidate, TyperError> {
        let store_checkpoint = self.store.checkpoint();
        let resolver_checkpoint = self.resolver.checkpoint();
        let type_index_checkpoint = self.type_index.checkpoint();
        let journal_checkpoint = info_journal.len();
        let original_candidates = candidates.to_vec();

        let resolution = (|| {
            self.instantiate_generic_overload_candidates(
                candidates,
                arguments,
                tree_index,
                application_kind,
                candidates.len() == 1,
                info_journal,
            )?;
            let resolution =
                self.choose_overload_candidate(candidates, arguments, tree_index, application_kind);
            if let Err(TyperError::AmbiguousOverloadApplication {
                candidates: tied, ..
            }) = &resolution
                && let Some(expected) = self.expected_value_at(tree_index)
            {
                let signatures: Vec<_> = candidates
                    .iter()
                    .filter(|c| tied.contains(&c.symbol))
                    .filter_map(|c| {
                        let Type::Method(m) = self.store.types.try_get(c.callable)? else {
                            return None;
                        };
                        Some((c.symbol, m.result))
                    })
                    .collect();
                if signatures.len() == tied.len()
                    && let Some(winner) = self.overload_with_contextual_result(
                        &signatures,
                        expected,
                        tree_index,
                        info_journal,
                    )?
                    && let Some(candidate) = candidates.iter().find(|c| c.symbol == winner)
                {
                    return Ok(candidate.clone());
                }
            }
            resolution
        })();
        let selected = resolution?;

        for (symbol, previous) in info_journal[journal_checkpoint..].iter().rev().copied() {
            if self.store.symbols.contains(symbol) {
                self.store.symbols.set_info(symbol, previous);
            }
        }
        info_journal.truncate(journal_checkpoint);
        self.resolver.rollback_to(self.store, resolver_checkpoint);
        self.store.rollback_to(store_checkpoint);
        self.type_index.restore(type_index_checkpoint);
        candidates.clone_from_slice(&original_candidates);

        let selected_index = candidates
            .iter()
            .position(|candidate| candidate.symbol == selected.symbol)
            .ok_or(TyperError::MalformedOverloadCandidate {
                symbol: selected.symbol,
                callable: selected.callable,
            })?;
        self.instantiate_generic_overload_candidates(
            &mut candidates[selected_index..=selected_index],
            arguments,
            tree_index,
            application_kind,
            original_candidates.len() == 1,
            info_journal,
        )?;
        Ok(candidates[selected_index].clone())
    }

    pub(in crate::typer) fn choose_constructor_overload_candidate(
        &mut self,
        candidates: &mut [ApplicationCandidate],
        arguments: &[TypedArgument],
        tree_index: u32,
        application_kind: ApplyKind,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
    ) -> Result<ApplicationCandidate, TyperError> {
        let store_checkpoint = self.store.checkpoint();
        let resolver_checkpoint = self.resolver.checkpoint();
        let type_index_checkpoint = self.type_index.checkpoint();
        let journal_checkpoint = info_journal.len();
        let original_candidates = candidates.to_vec();

        let resolution = (|| {
            self.instantiate_generic_overload_candidates(
                candidates,
                arguments,
                tree_index,
                application_kind,
                false,
                info_journal,
            )?;
            self.choose_overload_candidate_with_policy(
                candidates,
                arguments,
                tree_index,
                application_kind,
                true,
            )
        })();
        let selected = resolution?;

        for (symbol, previous) in info_journal[journal_checkpoint..].iter().rev().copied() {
            if self.store.symbols.contains(symbol) {
                self.store.symbols.set_info(symbol, previous);
            }
        }
        info_journal.truncate(journal_checkpoint);
        self.resolver.rollback_to(self.store, resolver_checkpoint);
        self.store.rollback_to(store_checkpoint);
        self.type_index.restore(type_index_checkpoint);
        candidates.clone_from_slice(&original_candidates);

        let selected_index = candidates
            .iter()
            .position(|candidate| candidate.symbol == selected.symbol)
            .ok_or(TyperError::MalformedOverloadCandidate {
                symbol: selected.symbol,
                callable: selected.callable,
            })?;
        self.instantiate_generic_overload_candidates(
            &mut candidates[selected_index..=selected_index],
            arguments,
            tree_index,
            application_kind,
            false,
            info_journal,
        )?;
        Ok(candidates[selected_index].clone())
    }

    pub(in crate::typer) fn instantiate_generic_overload_candidates(
        &mut self,
        candidates: &mut [ApplicationCandidate],
        arguments: &[TypedArgument],
        tree_index: u32,
        application_kind: ApplyKind,
        allow_unique_generated_apply: bool,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
    ) -> Result<(), TyperError> {
        self.instantiate_generic_overload_candidates_with_names(
            candidates,
            arguments,
            tree_index,
            application_kind,
            allow_unique_generated_apply,
            None,
            info_journal,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::typer) fn instantiate_generic_overload_candidates_with_names(
        &mut self,
        candidates: &mut [ApplicationCandidate],
        arguments: &[TypedArgument],
        tree_index: u32,
        application_kind: ApplyKind,
        allow_unique_generated_apply: bool,
        named: Option<&[TreeId<Untyped>]>,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
    ) -> Result<(), TyperError> {
        let allow_unique_generated_apply = allow_unique_generated_apply && candidates.len() == 1;
        for candidate in candidates.iter_mut() {
            if candidate.rejection.is_some() {
                continue;
            }
            let Some(Type::Poly(poly)) = self.store.types.try_get(candidate.callable).cloned()
            else {
                continue;
            };
            let Some(Type::Method(method)) = self.store.types.try_get(poly.result).cloned() else {
                continue;
            };
            if !application_kind_accepts(application_kind, method.kind) {
                candidate.rejection = Some(OverloadRejection::ApplicationKindMismatch {
                    application_kind,
                    method_kind: method.kind,
                });
                continue;
            }
            if overload_arity_rejection(&method, arguments.len()).is_some() {
                continue;
            }

            let unused_covariant_parameter = if allow_unique_generated_apply {
                self.unused_covariant_generated_apply_parameter(
                    candidate.symbol,
                    candidate.callable,
                    &poly,
                    arguments,
                )
            } else {
                None
            };
            let slots = if let Some(trees) = named {
                match self.bind_named_arguments(
                    application_kind,
                    candidate.callable,
                    trees,
                    tree_index,
                ) {
                    Ok(slots) => slots,
                    Err(error) => {
                        let (tree_index, reason) = match error {
                            TyperError::UnknownNamedArgument {
                                tree_index, name, ..
                            } => (tree_index, NamedArgumentRejection::Unknown(name)),
                            TyperError::DuplicateNamedArgument {
                                tree_index, name, ..
                            } => (tree_index, NamedArgumentRejection::Duplicate(name)),
                            TyperError::PositionalAfterNamedArgument { tree_index, .. } => {
                                (tree_index, NamedArgumentRejection::MisplacedPositional)
                            }
                            error => return Err(error),
                        };
                        candidate.rejection =
                            Some(OverloadRejection::NamedArgument { tree_index, reason });
                        continue;
                    }
                }
            } else {
                None
            };
            let request = PolyApplicationInference {
                binder: candidate.callable,
                poly: &poly,
                arguments,
                application_kind,
                tree_index,
                unused_covariant_parameter,
            };
            let inferred = self
                .collect_application_constraints(&request, slots.as_deref(), &[], info_journal)
                .and_then(|constraints| self.finish_application_inference(&request, constraints));
            let type_arguments = match inferred {
                Ok(type_arguments) => type_arguments,
                Err(TyperError::ApplicationArgumentTypeMismatch {
                    argument_index,
                    actual,
                    expected,
                    actual_description,
                    expected_description,
                    types,
                    ..
                }) => {
                    candidate.rejection = Some(OverloadRejection::ArgumentNonConformance {
                        argument_index,
                        parameter_index: slots
                            .as_ref()
                            .and_then(|slots| {
                                slots.iter().position(|slot| {
                                    slot.as_ref().is_some_and(|a| a.written == argument_index)
                                })
                            })
                            .unwrap_or(argument_index),
                        actual_description,
                        expected_description,
                        types,
                        actual,
                        expected,
                    });
                    continue;
                }
                Err(TyperError::ConflictingInferenceConstraints {
                    parameter_index, ..
                }) => {
                    candidate.rejection = Some(OverloadRejection::TypeArgumentInferenceFailure {
                        parameter_index: Some(parameter_index),
                    });
                    continue;
                }
                Err(TyperError::ApplicationArityMismatch { .. }) => continue,
                Err(
                    TyperError::UnconstrainedTypeParameter { .. }
                    | TyperError::UnsupportedInferenceShape { .. }
                    | TyperError::UnsupportedPolymorphicApplicationShape { .. },
                ) => continue,
                Err(error) => return Err(error),
            };
            let instantiated = dotty_core::types::instantiate_poly(
                self.store,
                candidate.callable,
                &type_arguments,
            )
            .map_err(TyperError::PolyInstantiation)?;

            let mut supported_bounds = true;
            for (parameter_index, (argument, bounds)) in type_arguments
                .iter()
                .copied()
                .zip(instantiated.bounds.iter().copied())
                .enumerate()
            {
                match self.check_explicit_type_argument_bounds(
                    argument,
                    bounds,
                    parameter_index,
                    tree_index,
                    info_journal,
                ) {
                    Ok(()) => {}
                    Err(TyperError::ExplicitTypeArgumentBoundViolation { side, .. }) => {
                        candidate.rejection = Some(OverloadRejection::TypeArgumentBoundViolation {
                            parameter_index,
                            side,
                        });
                        supported_bounds = false;
                        break;
                    }
                    Err(
                        TyperError::UnsupportedExplicitTypeArgumentBounds { .. }
                        | TyperError::ExplicitTypeArgumentBoundCheckUnsupported { .. },
                    ) => {
                        supported_bounds = false;
                        break;
                    }
                    Err(error) => return Err(error),
                }
            }
            if supported_bounds {
                candidate.instantiation = Some(InferredMethodInstantiation {
                    binder: candidate.callable,
                    arguments: type_arguments.into_boxed_slice(),
                    callable: instantiated.result,
                });
                candidate.callable = instantiated.result;
            }
        }
        Ok(())
    }

    pub(in crate::typer) fn validate_overload_callable(
        &self,
        symbol: SymbolId,
        callable: TypeId,
    ) -> Result<(), TyperError> {
        match self.store.types.try_get(callable) {
            Some(Type::Method(_) | Type::Poly(_)) => Ok(()),
            _ => Err(TyperError::MalformedOverloadCandidate { symbol, callable }),
        }
    }

    pub(in crate::typer) fn complete_relation_type(
        &mut self,
        ty: TypeId,
        info_journal: &mut Vec<(SymbolId, SymbolInfo)>,
        seen: &mut std::collections::HashSet<TypeId>,
        depth: usize,
    ) -> Result<(), TyperError> {
        if depth >= crate::types::MAX_TYPE_NORMALIZATION_DEPTH {
            return Err(TyperError::TypeNormalization(
                crate::types::TypeNormalizeError::TooDeep,
            ));
        }
        if !seen.insert(ty) {
            return Ok(());
        }
        let Some(node) = self.store.types.try_get(ty).cloned() else {
            return Err(TyperError::TypeNormalization(
                if self.store.types.contains(ty) {
                    crate::types::TypeNormalizeError::UnfilledType { ty }
                } else {
                    crate::types::TypeNormalizeError::InvalidType { ty }
                },
            ));
        };
        let mut children = Vec::new();
        match node {
            Type::TypeRef {
                target: TypeRefTarget::Symbol(symbol),
                prefix,
            } => {
                if !self.store.symbols.contains(symbol) {
                    return Err(TyperError::UnknownSymbol { symbol });
                }
                children.push(prefix);
                if self.store.symbols.get(symbol).kind == SymbolKind::TypeAlias
                    && !self
                        .store
                        .symbols
                        .get(symbol)
                        .flags
                        .contains(SymbolFlags::OPAQUE)
                {
                    if self.is_current_source_symbol(symbol)
                        && matches!(*self.store.symbols.info(symbol), SymbolInfo::Missing)
                    {
                        self.complete_symbol_inner(symbol, info_journal)?;
                    }
                    if let SymbolInfo::Complete(info) = *self.store.symbols.info(symbol) {
                        children.push(info);
                    }
                }
                if matches!(
                    self.store.symbols.get(symbol).kind,
                    SymbolKind::Class | SymbolKind::Trait | SymbolKind::ModuleClass
                ) && self.is_current_source_symbol(symbol)
                    && matches!(*self.store.symbols.info(symbol), SymbolInfo::Missing)
                {
                    self.complete_symbol_inner(symbol, info_journal)?;
                }
                if let SymbolInfo::Complete(info) = *self.store.symbols.info(symbol)
                    && let Some(Type::ClassInfo(class_info)) = self.store.types.try_get(info)
                {
                    children.extend(class_info.parents.iter().copied());
                }
            }
            Type::Applied { tycon, args } => {
                children.push(tycon);
                children.extend(args);
            }
            Type::TermRef { prefix, .. } => children.push(prefix),
            Type::SuperType {
                this_type,
                super_type,
            } => children.extend([this_type, super_type]),
            Type::Bounds { low, high } => children.extend([low, high]),
            Type::AliasingBounds { alias }
            | Type::ByName { result: alias }
            | Type::Flexible { underlying: alias }
            | Type::Recursive { parent: alias }
            | Type::Wildcard { bounds: alias }
            | Type::JavaArray { element: alias }
            | Type::Repeated { element: alias }
            | Type::Annotated {
                underlying: alias, ..
            } => children.push(alias),
            Type::And { left, right } | Type::Or { left, right } => {
                children.extend([left, right]);
            }
            _ => {}
        }
        for child in children {
            self.complete_relation_type(child, info_journal, seen, depth + 1)?;
        }
        Ok(())
    }

    pub(in crate::typer) fn remove_overridden_overload_candidates(
        &mut self,
        candidates: &mut Vec<ApplicationCandidate>,
        tree_index: u32,
    ) -> Result<(), TyperError> {
        let mut overridden = vec![false; candidates.len()];
        for derived_index in 0..candidates.len() {
            let Some(derived_member) = candidates[derived_index].member else {
                continue;
            };
            let Some(Type::Method(derived_method)) = self
                .store
                .types
                .try_get(candidates[derived_index].callable)
                .cloned()
            else {
                continue;
            };
            if !supported_override_signature(&derived_method, self.store)
                || self.type_contains_param_ref(
                    derived_method.result,
                    candidates[derived_index].callable,
                )?
            {
                continue;
            }

            for base_index in 0..candidates.len() {
                if base_index == derived_index || overridden[base_index] {
                    continue;
                }
                let Some(base_member) = candidates[base_index].member else {
                    continue;
                };
                if derived_member.declaring_class == base_member.declaring_class {
                    continue;
                }
                let Some(Type::Method(base_method)) = self
                    .store
                    .types
                    .try_get(candidates[base_index].callable)
                    .cloned()
                else {
                    continue;
                };
                if !supported_override_signature(&base_method, self.store)
                    || self.type_contains_param_ref(
                        base_method.result,
                        candidates[base_index].callable,
                    )?
                    || derived_method.params.len() != base_method.params.len()
                {
                    continue;
                }

                let mut same_parameters = true;
                for (derived, base) in derived_method.params.iter().zip(&base_method.params) {
                    let derived_subtype = self.is_subtype(derived.ty, base.ty).map_err(|_| {
                        TyperError::OverloadResolutionRequiresUnsupportedCandidate {
                            source: self.source,
                            tree_index,
                            candidate: candidates[derived_index].symbol,
                        }
                    })?;
                    if !derived_subtype {
                        same_parameters = false;
                        break;
                    }
                    let base_subtype = self.is_subtype(base.ty, derived.ty).map_err(|_| {
                        TyperError::OverloadResolutionRequiresUnsupportedCandidate {
                            source: self.source,
                            tree_index,
                            candidate: candidates[base_index].symbol,
                        }
                    })?;
                    if !base_subtype {
                        same_parameters = false;
                        break;
                    }
                }
                if !same_parameters {
                    continue;
                }

                let derived_view = derived_member.receiver_view;
                let base_view = base_member.receiver_view;
                let derived_is_subtype =
                    self.is_subtype(derived_view, base_view).map_err(|_| {
                        TyperError::OverloadResolutionRequiresUnsupportedCandidate {
                            source: self.source,
                            tree_index,
                            candidate: candidates[derived_index].symbol,
                        }
                    })?;
                if !derived_is_subtype {
                    continue;
                }
                let base_is_subtype = self.is_subtype(base_view, derived_view).map_err(|_| {
                    TyperError::OverloadResolutionRequiresUnsupportedCandidate {
                        source: self.source,
                        tree_index,
                        candidate: candidates[base_index].symbol,
                    }
                })?;
                if !base_is_subtype {
                    overridden[base_index] = true;
                }
            }
        }
        let mut index = 0;
        candidates.retain(|_| {
            let keep = !overridden[index];
            index += 1;
            keep
        });
        Ok(())
    }

    pub(in crate::typer) fn choose_overload_candidate(
        &mut self,
        candidates: &mut [ApplicationCandidate],
        arguments: &[TypedArgument],
        tree_index: u32,
        application_kind: ApplyKind,
    ) -> Result<ApplicationCandidate, TyperError> {
        self.choose_overload_candidate_with_policy(
            candidates,
            arguments,
            tree_index,
            application_kind,
            false,
        )
    }

    pub(in crate::typer) fn choose_overload_candidate_with_policy(
        &mut self,
        candidates: &mut [ApplicationCandidate],
        arguments: &[TypedArgument],
        tree_index: u32,
        application_kind: ApplyKind,
        retain_unsupported_rejections: bool,
    ) -> Result<ApplicationCandidate, TyperError> {
        self.rank_overload_candidates(
            candidates,
            arguments,
            tree_index,
            application_kind,
            retain_unsupported_rejections,
            None,
        )
    }

    pub(super) fn rank_overload_candidates(
        &mut self,
        candidates: &[ApplicationCandidate],
        arguments: &[TypedArgument],
        tree_index: u32,
        application_kind: ApplyKind,
        retain_unsupported_rejections: bool,
        named: Option<&[TreeId<Untyped>]>,
    ) -> Result<ApplicationCandidate, TyperError> {
        let mut applicable = Vec::new();
        let mut using_defaults = Vec::new();
        let mut rejected = Vec::new();
        let mut unsupported_candidates = Vec::new();
        for candidate in candidates {
            if let Some(rejection) = &candidate.rejection {
                rejected.push((candidate.symbol, CandidateFailure::Known(rejection.clone())));
                continue;
            }
            let method = match self.store.types.try_get(candidate.callable) {
                Some(Type::Method(method)) => method.clone(),
                Some(Type::Poly(poly)) => {
                    let rejection = match self.store.types.try_get(poly.result) {
                        Some(Type::Method(method))
                            if let Some(expected) =
                                overload_arity_rejection(method, arguments.len()) =>
                        {
                            OverloadRejection::WrongArity {
                                expected,
                                actual: arguments.len(),
                            }
                        }
                        _ => {
                            if retain_unsupported_rejections {
                                rejected.push((
                                    candidate.symbol,
                                    CandidateFailure::Known(
                                        OverloadRejection::UnsupportedSemantics,
                                    ),
                                ));
                                unsupported_candidates.push(candidate.symbol);
                                continue;
                            }
                            return Err(
                                TyperError::OverloadResolutionRequiresUnsupportedCandidate {
                                    source: self.source,
                                    tree_index,
                                    candidate: candidate.symbol,
                                },
                            );
                        }
                    };
                    rejected.push((candidate.symbol, CandidateFailure::Known(rejection)));
                    continue;
                }
                _ => {
                    return Err(TyperError::MalformedOverloadCandidate {
                        symbol: candidate.symbol,
                        callable: candidate.callable,
                    });
                }
            };
            if !application_kind_accepts(application_kind, method.kind) {
                rejected.push((
                    candidate.symbol,
                    CandidateFailure::Known(OverloadRejection::ApplicationKindMismatch {
                        application_kind,
                        method_kind: method.kind,
                    }),
                ));
                continue;
            }
            let partial = application_kind == ApplyKind::Regular
                && !retain_unsupported_rejections
                && arguments.len() < method.params.len()
                && self.ordinary_default_method(candidate.symbol)
                && (0..method.params.len())
                    .any(|i| self.store.default_getter(candidate.symbol, i).is_some());
            if !partial && let Some(expected) = overload_arity_rejection(&method, arguments.len()) {
                rejected.push((
                    candidate.symbol,
                    CandidateFailure::Known(OverloadRejection::WrongArity {
                        expected,
                        actual: arguments.len(),
                    }),
                ));
                continue;
            }
            let slots = if let Some(trees) = named {
                match self.bind_named_arguments(
                    application_kind,
                    candidate.callable,
                    trees,
                    tree_index,
                ) {
                    Ok(slots) => slots,
                    Err(err) => {
                        let (tree_index, reason) = match err {
                            TyperError::UnknownNamedArgument {
                                tree_index, name, ..
                            } => (tree_index, NamedArgumentRejection::Unknown(name)),
                            TyperError::DuplicateNamedArgument {
                                tree_index, name, ..
                            } => (tree_index, NamedArgumentRejection::Duplicate(name)),
                            TyperError::PositionalAfterNamedArgument { tree_index, .. } => {
                                (tree_index, NamedArgumentRejection::MisplacedPositional)
                            }
                            other => return Err(other),
                        };
                        rejected.push((
                            candidate.symbol,
                            CandidateFailure::Known(OverloadRejection::NamedArgument {
                                tree_index,
                                reason,
                            }),
                        ));
                        continue;
                    }
                }
            } else {
                None
            };
            let mut argument_rejection = None;
            let mut unsupported_relation = false;
            for (formal, parameter) in method.params.iter().enumerate() {
                let written = match &slots {
                    Some(slots) => slots[formal].as_ref().map(|argument| argument.written),
                    None => (formal < arguments.len()).then_some(formal),
                };
                let Some(argument_index) = written else {
                    if partial
                        && self
                            .store
                            .default_getter(candidate.symbol, formal)
                            .is_none()
                    {
                        argument_rejection = Some(CandidateFailure::Known(
                            OverloadRejection::MissingRequiredArgument {
                                parameter_index: formal,
                            },
                        ));
                        break;
                    }
                    continue;
                };
                let argument = &arguments[argument_index];
                let actual = self.adapt_pre_widened_expression_type_to_expected(
                    argument.own_type,
                    argument.widened_type,
                    parameter.ty,
                )?;
                match self.conforms(actual, parameter.ty) {
                    Ok(true) => {}
                    Ok(false) => {
                        argument_rejection = Some(CandidateFailure::Mismatch {
                            written: argument_index,
                            formal,
                            actual,
                            expected: parameter.ty,
                        });
                        break;
                    }
                    Err(_) => {
                        unsupported_relation = true;
                        break;
                    }
                }
            }
            if let Some(rejection) = argument_rejection {
                rejected.push((candidate.symbol, rejection));
                continue;
            }
            if unsupported_relation {
                if retain_unsupported_rejections {
                    rejected.push((
                        candidate.symbol,
                        CandidateFailure::Known(OverloadRejection::UnsupportedSemantics),
                    ));
                    unsupported_candidates.push(candidate.symbol);
                    continue;
                }
                return Err(TyperError::OverloadResolutionRequiresUnsupportedCandidate {
                    source: self.source,
                    tree_index,
                    candidate: candidate.symbol,
                });
            }
            let unsupported = method.params.iter().any(|param| {
                param.erased
                    || param.varargs
                    || matches!(
                        self.store.types.try_get(param.ty),
                        Some(Type::ByName { .. })
                    )
            }) || self
                .type_contains_param_ref(method.result, candidate.callable)?;
            if unsupported {
                if retain_unsupported_rejections {
                    rejected.push((
                        candidate.symbol,
                        CandidateFailure::Known(OverloadRejection::UnsupportedSemantics),
                    ));
                    unsupported_candidates.push(candidate.symbol);
                    continue;
                }
                return Err(TyperError::OverloadResolutionRequiresUnsupportedCandidate {
                    source: self.source,
                    tree_index,
                    candidate: candidate.symbol,
                });
            }
            if partial {
                using_defaults.push(candidate);
            } else {
                applicable.push(candidate);
            }
        }
        if applicable.is_empty() {
            applicable = using_defaults;
        }
        if !unsupported_candidates.is_empty()
            && (!applicable.is_empty() || !retain_unsupported_rejections)
        {
            return Err(TyperError::OverloadResolutionRequiresUnsupportedCandidate {
                source: self.source,
                tree_index,
                candidate: unsupported_candidates[0],
            });
        }
        match applicable.as_slice() {
            [candidate] => Ok((**candidate).clone()),
            [] => Err(TyperError::OverloadApplicationNoApplicable {
                source: self.source,
                tree_index,
                candidates: rejected
                    .into_iter()
                    .map(|(id, why)| (id, why.retain(self.store)))
                    .collect(),
            }),
            many => {
                let mut most_specific = Vec::new();
                for candidate in many {
                    let Some(Type::Method(method)) = self.store.types.try_get(candidate.callable)
                    else {
                        return Err(TyperError::MalformedOverloadCandidate {
                            symbol: candidate.symbol,
                            callable: candidate.callable,
                        });
                    };
                    let candidate_params: Vec<_> =
                        method.params.iter().map(|parameter| parameter.ty).collect();
                    let mut dominates_all = true;
                    for other in many {
                        if candidate.symbol == other.symbol {
                            continue;
                        }
                        let Some(Type::Method(other_method)) =
                            self.store.types.try_get(other.callable)
                        else {
                            return Err(TyperError::MalformedOverloadCandidate {
                                symbol: other.symbol,
                                callable: other.callable,
                            });
                        };
                        let other_params: Vec<_> = other_method
                            .params
                            .iter()
                            .map(|parameter| parameter.ty)
                            .collect();
                        let mut strictly_more_specific = false;
                        for (candidate_parameter, other_parameter) in
                            candidate_params.iter().zip(&other_params)
                        {
                            let candidate_is_subtype = self
                                .is_subtype(*candidate_parameter, *other_parameter)
                                .map_err(|_| {
                                    TyperError::OverloadResolutionRequiresUnsupportedCandidate {
                                        source: self.source,
                                        tree_index,
                                        candidate: candidate.symbol,
                                    }
                                })?;
                            if !candidate_is_subtype {
                                dominates_all = false;
                                break;
                            }
                            let other_is_subtype = self
                                .is_subtype(*other_parameter, *candidate_parameter)
                                .map_err(|_| {
                                    TyperError::OverloadResolutionRequiresUnsupportedCandidate {
                                        source: self.source,
                                        tree_index,
                                        candidate: other.symbol,
                                    }
                                })?;
                            strictly_more_specific |= !other_is_subtype;
                        }
                        if !dominates_all || !strictly_more_specific {
                            dominates_all = false;
                            break;
                        }
                    }
                    if dominates_all {
                        most_specific.push(*candidate);
                    }
                }
                match most_specific.as_slice() {
                    [candidate] => Ok((**candidate).clone()),
                    _ => Err(TyperError::AmbiguousOverloadApplication {
                        source: self.source,
                        tree_index,
                        candidates: many.iter().map(|candidate| candidate.symbol).collect(),
                    }),
                }
            }
        }
    }
}

fn overload_arity_rejection(method: &MethodType, actual: usize) -> Option<usize> {
    match method.params.iter().position(|parameter| parameter.varargs) {
        Some(varargs_index) if varargs_index + 1 == method.params.len() => {
            (actual < varargs_index).then_some(varargs_index)
        }
        Some(_) => None,
        None => (actual != method.params.len()).then_some(method.params.len()),
    }
}

#[cfg(test)]
mod retained_type_tests {
    use super::*;

    #[test]
    fn candidate_rejections_keep_literal_types_after_slot_reuse() {
        use dotty_core::{Constant, SourceLiteral, SourceTypeKind};
        let reason = {
            let mut store = SemanticStore::new();
            let _defs = Definitions::bootstrap(&mut store);
            let expected = store.types.alloc(Type::Constant(Constant::Int(1)));
            let checkpoint = store.checkpoint();
            let actual = store.types.alloc(Type::Constant(Constant::Int(3)));
            let reason = CandidateFailure::Mismatch {
                written: 2,
                formal: 1,
                actual,
                expected,
            }
            .retain(&store);
            store.rollback_to(checkpoint);
            assert_eq!(
                store.types.alloc(Type::Constant(Constant::Boolean(false))),
                actual
            );
            reason
        };
        let OverloadRejection::ArgumentNonConformance {
            argument_index: 2,
            parameter_index: 1,
            types,
            ..
        } = reason
        else {
            panic!()
        };
        assert_eq!(
            types.actual.unwrap().kind,
            SourceTypeKind::Literal(SourceLiteral::Int(3))
        );
        assert_eq!(
            types.expected.unwrap().kind,
            SourceTypeKind::Literal(SourceLiteral::Int(1))
        );
    }
}
