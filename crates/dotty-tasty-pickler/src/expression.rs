//! The frozen literal slice has no recursive expression edges.

use std::collections::HashSet;

use dotty_core::ast::{ApplyKind, TypedAst};
use dotty_core::{
    Constant, SemanticStore, SymbolId, SymbolInfo, TermRefTarget, TreeId, TreeKind, Type, Typed,
};
use dotty_tasty::tasty::{
    APPLY_TAG, ASSIGN_TAG, AstField, AstLabel, AstNode, FALSECONST_TAG, IF_TAG, INTCONST_TAG,
    LONGCONST_TAG, NEW_TAG, SimpleTerm, TRUECONST_TAG, TermValue, UNITCONST_TAG, WHILE_TAG,
};

use crate::{
    EncodingContext, LimitKind, PickleError, ProjectionLimits, UnsupportedFeature,
    bounded_expression_depth,
};

mod block;
mod match_expr;
pub(crate) use block::{
    MutableCounterAssignmentFragmentTrees, MutableCounterFragmentTrees,
    lower_mutable_counter_assignment_fragment, lower_mutable_counter_declaration_fragment,
};

struct ExpressionBudget {
    max_depth: usize,
    item_limit: usize,
    remaining: usize,
    visited: HashSet<TreeId<Typed>>,
}

struct ExpressionState<'a> {
    depth: usize,
    budget: &'a mut ExpressionBudget,
}

impl ExpressionBudget {
    fn check_depth(&self, depth: usize) -> Result<(), PickleError> {
        if depth > self.max_depth {
            return Err(PickleError::LimitExceeded {
                kind: LimitKind::ExpressionDepth,
                limit: self.max_depth,
            });
        }
        Ok(())
    }

    fn visit(&mut self, tree: TreeId<Typed>, depth: usize) -> Result<(), PickleError> {
        self.check_depth(depth)?;
        self.remaining = self
            .remaining
            .checked_sub(1)
            .ok_or(PickleError::LimitExceeded {
                kind: LimitKind::Items,
                limit: self.item_limit,
            })?;
        if !self.visited.insert(tree) {
            return Err(PickleError::RepeatedExpression { tree });
        }
        Ok(())
    }
}

fn child_expression_depth(ast: &TypedAst, tree: TreeId<Typed>, depth: usize) -> usize {
    if matches!(
        ast.try_get(tree).map(|tree| &tree.kind),
        Some(
            TreeKind::Apply(_)
                | TreeKind::Block(_)
                | TreeKind::If(_)
                | TreeKind::Select(_)
                | TreeKind::Match(_)
                | TreeKind::Typed(_)
        )
    ) {
        depth + 1
    } else {
        depth
    }
}

fn lower_selected_local_reference(
    store: &SemanticStore,
    ast: &TypedAst,
    tree: TreeId<Typed>,
    target: SymbolId,
    depth: usize,
    budget: &mut ExpressionBudget,
    context: &mut EncodingContext<'_>,
) -> Result<AstLabel, PickleError> {
    budget.visit(tree, depth)?;
    let node = ast
        .try_get(tree)
        .ok_or(PickleError::InvalidTypedTree { tree })?;
    if !matches!(node.kind, TreeKind::Ident(_))
        || !matches!(store.types.try_get(node.ty), Some(Type::TermRef { target: TermRefTarget::Symbol(symbol), .. }) if *symbol == target)
    {
        return Err(PickleError::BodyType { tree, ty: node.ty });
    }
    context.shared_selected_local_reference(target)
}

pub(crate) fn lower_expression(
    store: &SemanticStore,
    ast: &TypedAst,
    root: TreeId<Typed>,
    method: SymbolId,
    parameters: &[SymbolId],
    limits: ProjectionLimits,
    context: &mut EncodingContext<'_>,
) -> Result<AstLabel, PickleError> {
    let mut budget = ExpressionBudget {
        max_depth: bounded_expression_depth(limits.max_expression_depth),
        item_limit: limits.max_items,
        remaining: limits.max_items,
        visited: HashSet::new(),
    };
    lower_expression_inner(
        store,
        ast,
        root,
        method,
        parameters,
        ExpressionState {
            depth: 0,
            budget: &mut budget,
        },
        context,
    )
}

fn lower_expression_inner(
    store: &SemanticStore,
    ast: &TypedAst,
    root: TreeId<Typed>,
    method: SymbolId,
    parameters: &[SymbolId],
    state: ExpressionState<'_>,
    context: &mut EncodingContext<'_>,
) -> Result<AstLabel, PickleError> {
    let ExpressionState { depth, budget } = state;
    budget.visit(root, depth)?;
    let tree = ast
        .try_get(root)
        .ok_or(PickleError::InvalidTypedTree { tree: root })?;
    if let TreeKind::Return(returned) = tree.kind {
        if tree.ty != context.definitions().nothing_type || returned.from.is_some() {
            return Err(PickleError::BodyType {
                tree: root,
                ty: tree.ty,
            });
        }
        let target = context
            .declaration_label(method)
            .ok_or(PickleError::Reference {
                symbol: method,
                reason: crate::ReferenceError::NotRegistered,
            })?;
        let expr = returned.expr.ok_or(PickleError::BodyType {
            tree: root,
            ty: tree.ty,
        })?;
        let value = lower_expression_inner(
            store,
            ast,
            expr,
            method,
            parameters,
            ExpressionState {
                depth: depth + 1,
                budget,
            },
            context,
        )?;
        return context.wire_node(AstNode::Length {
            tag: dotty_tasty::tasty::RETURN_TAG,
            fields: vec![AstField::Reference(target), AstField::Tree(value)],
        });
    }
    if let TreeKind::Match(matched) = &tree.kind {
        return match_expr::lower_match(
            store,
            ast,
            matched,
            method,
            parameters,
            ExpressionState { depth, budget },
            context,
        );
    }
    if let TreeKind::Typed(ascription) = tree.kind {
        let tpt = ast
            .try_get(ascription.tpt)
            .ok_or(PickleError::InvalidTypedTree {
                tree: ascription.tpt,
            })?;
        budget.visit(ascription.tpt, depth + 1)?;
        if tpt.ty != tree.ty || !matches!(tpt.kind, TreeKind::TypeTree(_)) {
            return Err(PickleError::BodyType {
                tree: root,
                ty: tree.ty,
            });
        }
        let expression = lower_expression_inner(
            store,
            ast,
            ascription.expr,
            method,
            parameters,
            ExpressionState {
                depth: depth + 1,
                budget,
            },
            context,
        )?;
        let type_tree = context.primitive_type_syntax(tree.ty)?;
        return context.wire_node(AstNode::Length {
            tag: dotty_tasty::tasty::TYPED_TAG,
            fields: vec![AstField::Tree(expression), AstField::Tree(type_tree)],
        });
    }
    if let TreeKind::While(while_expr) = &tree.kind {
        if tree.ty != context.definitions().unit {
            return Err(PickleError::BodyType {
                tree: root,
                ty: tree.ty,
            });
        }
        let condition = ast
            .try_get(while_expr.cond)
            .ok_or(PickleError::InvalidTypedTree {
                tree: while_expr.cond,
            })?;
        let boolean_binding = matches!(
            store.types.try_get(condition.ty),
            Some(Type::TermRef {
                prefix,
                target: TermRefTarget::Symbol(symbol),
            }) if *prefix == context.definitions().no_prefix
                && (parameters.contains(symbol) || context.declaration_label(*symbol).is_some())
                && store.symbols.contains(*symbol)
                && {
                    let binding = store.symbols.get(*symbol);
                    matches!(binding.kind, dotty_core::SymbolKind::Parameter | dotty_core::SymbolKind::Local)
                        && binding.owner == Some(method)
                        && matches!(binding.info, SymbolInfo::Complete(ty)
                            if ty == context.definitions().boolean
                                || (binding.kind == dotty_core::SymbolKind::Local
                                    && matches!(store.types.try_get(ty), Some(Type::Constant(Constant::Boolean(_))))))
                }
        );
        if condition.ty != context.definitions().boolean
            && !matches!(
                store.types.try_get(condition.ty),
                Some(Type::Constant(Constant::Boolean(_)))
            )
            && !boolean_binding
        {
            return Err(PickleError::BodyType {
                tree: while_expr.cond,
                ty: condition.ty,
            });
        }
        // Statement validation has authenticated the primitive/Unit/returning
        // body. Keep its canonical tree: Scala's While emitter loads it in a
        // Unit context, discarding a normal primitive result without boxing.
        let condition = lower_expression_inner(
            store,
            ast,
            while_expr.cond,
            method,
            parameters,
            ExpressionState {
                depth: depth + 1,
                budget,
            },
            context,
        )?;
        let body = lower_expression_inner(
            store,
            ast,
            while_expr.body,
            method,
            parameters,
            ExpressionState {
                depth: depth + 1,
                budget,
            },
            context,
        )?;
        return context.wire_node(AstNode::Length {
            tag: WHILE_TAG,
            fields: vec![AstField::Tree(condition), AstField::Tree(body)],
        });
    }
    if let TreeKind::Assign(assignment) = &tree.kind {
        if tree.ty != context.definitions().unit {
            return Err(PickleError::BodyType {
                tree: root,
                ty: tree.ty,
            });
        }
        budget.visit(assignment.lhs, depth)?;
        let lhs = ast
            .try_get(assignment.lhs)
            .ok_or(PickleError::InvalidTypedTree {
                tree: assignment.lhs,
            })?;
        let (name, receiver_type) = match &lhs.kind {
            TreeKind::Ident(ident) => (ident.name, None),
            TreeKind::Select(select) => {
                budget.visit(select.qualifier, depth)?;
                let receiver =
                    ast.try_get(select.qualifier)
                        .ok_or(PickleError::InvalidTypedTree {
                            tree: select.qualifier,
                        })?;
                if !matches!(receiver.kind, TreeKind::This(this) if this.qual.is_none()) {
                    return Err(PickleError::Unsupported {
                        feature: UnsupportedFeature::BodyExpression,
                        symbol: Some(method),
                    });
                }
                (select.name, Some(receiver.ty))
            }
            _ => {
                return Err(PickleError::Unsupported {
                    feature: UnsupportedFeature::BodyExpression,
                    symbol: Some(method),
                });
            }
        };
        let Some(Type::TermRef {
            prefix,
            target: TermRefTarget::Symbol(target),
        }) = store.types.try_get(lhs.ty)
        else {
            return Err(PickleError::BodyType {
                tree: assignment.lhs,
                ty: lhs.ty,
            });
        };
        let target = *target;
        if !store.symbols.contains(target) {
            return Err(PickleError::InvalidSymbol { symbol: target });
        }
        let symbol = store.symbols.get(target);
        let mutable_counter_assignment =
            context
                .mutable_counter_assignment(method, root)
                .filter(|binding| {
                    binding.typed_lhs == assignment.lhs
                        && binding.local == target
                        && binding.typed_rhs == assignment.rhs
                        && ast.try_get(assignment.rhs).is_some_and(|rhs| {
                            matches!(
                                store.types.try_get(rhs.ty),
                                Some(Type::TermRef {
                                    target: TermRefTarget::Symbol(rhs_local),
                                    ..
                                }) if *rhs_local == binding.rhs_local
                            )
                        })
                });
        let conditional_mutable_assignment = context
            .conditional_mutable_assignment(method, root)
            .filter(|(binding, index)| {
                binding.typed_lhss[*index] == assignment.lhs
                    && binding.local == target
                    && binding.typed_rhss[*index] == assignment.rhs
                    && ast.try_get(assignment.rhs).is_some_and(|rhs| {
                        matches!(
                            store.types.try_get(rhs.ty),
                            Some(Type::TermRef {
                                target: TermRefTarget::Symbol(rhs_local),
                                ..
                            }) if *rhs_local == binding.rhs_locals[*index]
                        )
                    })
            });
        let authenticated_mutable_reference_assignment =
            mutable_counter_assignment.is_some() || conditional_mutable_assignment.is_some();
        let lhs = match symbol.kind {
            dotty_core::SymbolKind::Local
                if authenticated_mutable_reference_assignment && receiver_type.is_none() =>
            {
                context.local_reference(target, None)?
            }
            dotty_core::SymbolKind::Local
                if receiver_type.is_none()
                    && symbol.owner == Some(method)
                    && symbol.flags == dotty_core::SymbolFlags::MUTABLE
                    && symbol.name == name
                    && *prefix == context.definitions().no_prefix
                    && matches!(symbol.info, SymbolInfo::Complete(ty) if ty == context.definitions().boolean || ty == context.definitions().int || ty == context.definitions().long || ty == context.definitions().float || ty == context.definitions().double) =>
            {
                context.local_reference(target, None)?
            }
            dotty_core::SymbolKind::Field => {
                let class = store
                    .symbols
                    .contains(method)
                    .then(|| store.symbols.get(method).owner)
                    .flatten()
                    .ok_or(PickleError::InvalidSymbol { symbol: method })?;
                let SymbolInfo::Complete(field_type) = symbol.info else {
                    return Err(PickleError::IncompleteSymbol {
                        symbol: target,
                        info: symbol.info,
                    });
                };
                if symbol.owner != Some(class)
                    || symbol.flags != dotty_core::SymbolFlags::MUTABLE
                    || symbol.name != name
                    || !matches!(
                        store.types.try_get(*prefix),
                        Some(Type::ThisType { class: prefix_class }) if *prefix_class == class
                    )
                    || receiver_type.is_some_and(|ty| !matches!(store.types.try_get(ty), Some(Type::ThisType {class: receiver_class}) if *receiver_class == class))
                    || ![context.definitions().int, context.definitions().boolean, context.definitions().long, context.definitions().float, context.definitions().double].contains(&field_type)
                {
                    return Err(PickleError::Reference {
                        symbol: target,
                        reason: crate::ReferenceError::Metadata,
                    });
                }
                context.same_class_field_select(class, target, receiver_type.is_some())?
            }
            _ => {
                return Err(PickleError::Reference {
                    symbol: target,
                    reason: crate::ReferenceError::NotRegistered,
                });
            }
        };
        let rhs_depth = child_expression_depth(ast, assignment.rhs, depth);
        let rhs = lower_expression_inner(
            store,
            ast,
            assignment.rhs,
            method,
            parameters,
            ExpressionState {
                depth: rhs_depth,
                budget,
            },
            context,
        )?;
        return context.wire_node(AstNode::Length {
            tag: ASSIGN_TAG,
            fields: vec![AstField::Tree(lhs), AstField::Tree(rhs)],
        });
    }
    if let TreeKind::If(if_expr) = tree.kind {
        let selected_targets = context.conditional_selection_targets(method, root);
        let condition = lower_expression_inner(
            store,
            ast,
            if_expr.cond,
            method,
            parameters,
            ExpressionState { depth, budget },
            context,
        )?;
        let then_depth = if matches!(
            ast.try_get(if_expr.then_branch).map(|tree| &tree.kind),
            Some(TreeKind::If(_) | TreeKind::Block(_))
        ) {
            depth + 1
        } else {
            depth
        };
        let then_branch = if let Some([target, _]) = selected_targets {
            lower_selected_local_reference(
                store,
                ast,
                if_expr.then_branch,
                target,
                then_depth,
                budget,
                context,
            )?
        } else {
            lower_expression_inner(
                store,
                ast,
                if_expr.then_branch,
                method,
                parameters,
                ExpressionState {
                    depth: then_depth,
                    budget,
                },
                context,
            )?
        };
        let else_depth = if matches!(
            ast.try_get(if_expr.else_branch).map(|tree| &tree.kind),
            Some(TreeKind::If(_) | TreeKind::Block(_))
        ) {
            depth + 1
        } else {
            depth
        };
        let else_branch = if let Some([_, target]) = selected_targets {
            lower_selected_local_reference(
                store,
                ast,
                if_expr.else_branch,
                target,
                else_depth,
                budget,
                context,
            )?
        } else {
            lower_expression_inner(
                store,
                ast,
                if_expr.else_branch,
                method,
                parameters,
                ExpressionState {
                    depth: else_depth,
                    budget,
                },
                context,
            )?
        };
        return context.wire_node(AstNode::Length {
            tag: IF_TAG,
            fields: vec![
                AstField::Tree(condition),
                AstField::Tree(then_branch),
                AstField::Tree(else_branch),
            ],
        });
    }
    if let TreeKind::Block(block) = &tree.kind {
        return block::lower_block_inner(
            store,
            ast,
            block,
            method,
            parameters,
            ExpressionState { depth, budget },
            context,
        );
    }
    if let TreeKind::Apply(application) = &tree.kind {
        let function = ast
            .try_get(application.function)
            .ok_or(PickleError::InvalidTypedTree {
                tree: application.function,
            })?;
        if application.kind == ApplyKind::Using
            && !matches!(
                store.types.try_get(function.ty),
                Some(Type::TermRef {target: TermRefTarget::Symbol(target), ..})
                    if store.symbols.contains(*target) && store.symbols.get(*target).kind == dotty_core::SymbolKind::Method
                    && matches!(store.symbols.info(*target),SymbolInfo::Complete(ty) if matches!(store.types.try_get(*ty), Some(Type::Method(m)) if m.kind != dotty_core::types::MethodKind::Plain))
            )
        {
            return Err(PickleError::Unsupported {
                feature: UnsupportedFeature::BodyExpression,
                symbol: Some(method),
            });
        }
        budget.visit(application.function, depth)?;
        if let TreeKind::Select(selection) = &function.kind
            && let Some(Type::TermRef {
                target: TermRefTarget::Symbol(constructor),
                ..
            }) = store.types.try_get(function.ty)
            && ast
                .try_get(selection.qualifier)
                .is_some_and(|receiver| matches!(receiver.kind, TreeKind::New(_)))
        {
            if !(1..=2).contains(&application.args.len()) {
                return Err(PickleError::Unsupported {
                    feature: UnsupportedFeature::BodyExpression,
                    symbol: Some(method),
                });
            }
            let constructor = *constructor;
            let class = store
                .symbols
                .contains(constructor)
                .then(|| store.symbols.get(constructor).owner)
                .flatten()
                .ok_or(PickleError::InvalidSymbol {
                    symbol: constructor,
                })?;
            let receiver =
                ast.try_get(selection.qualifier)
                    .ok_or(PickleError::InvalidTypedTree {
                        tree: selection.qualifier,
                    })?;
            let TreeKind::New(new_expression) = &receiver.kind else {
                unreachable!("constructor selection shape was checked above")
            };
            budget.visit(selection.qualifier, depth)?;
            let type_tree =
                ast.try_get(new_expression.tpt)
                    .ok_or(PickleError::InvalidTypedTree {
                        tree: new_expression.tpt,
                    })?;
            let receiver_type = context.planned_class_type_syntax(class, type_tree.ty)?;
            let new_expression = context.wire_node(AstNode::Ast {
                tag: NEW_TAG,
                child: receiver_type,
            })?;
            let selected_constructor = context.same_source_constructor_select_in(
                class,
                constructor,
                new_expression,
                type_tree.ty,
            )?;
            let mut fields = vec![AstField::Tree(selected_constructor)];
            let direct_formals = if application.args.len() == 2 {
                application
                    .args
                    .iter()
                    .map(|argument| {
                        let argument = ast.try_get(*argument)?;
                        let Type::TermRef {
                            prefix,
                            target: TermRefTarget::Symbol(formal),
                        } = store.types.try_get(argument.ty)?
                        else {
                            return None;
                        };
                        (matches!(argument.kind, TreeKind::Ident(_))
                            && *prefix == context.definitions().no_prefix
                            && parameters.contains(formal)
                            && store.symbols.contains(*formal)
                            && store.symbols.get(*formal).kind == dotty_core::SymbolKind::Parameter
                            && store.symbols.get(*formal).owner == Some(method))
                        .then_some(*formal)
                    })
                    .collect::<Option<Vec<_>>>()
            } else {
                None
            };
            if let Some(formals) = direct_formals {
                for (&argument, formal) in application.args.iter().zip(formals) {
                    let argument_depth = child_expression_depth(ast, argument, depth);
                    budget.visit(argument, argument_depth)?;
                    fields.push(AstField::Tree(context.local_reference(formal, None)?));
                }
            } else {
                for &source_argument in &application.args {
                    let argument_depth = child_expression_depth(ast, source_argument, depth);
                    let argument = lower_expression_inner(
                        store,
                        ast,
                        source_argument,
                        method,
                        parameters,
                        ExpressionState {
                            depth: argument_depth,
                            budget,
                        },
                        context,
                    )?;
                    fields.push(AstField::Tree(argument));
                }
            }
            return context.wire_node(AstNode::Length {
                tag: APPLY_TAG,
                fields,
            });
        }
        if let TreeKind::Select(selection) = &function.kind
            && application.args.len() == 1
            && let Some(binding) = context
                .local_receiver_unit_call(method)
                .filter(|binding| binding.typed_apply == root)
                .or_else(|| {
                    context
                        .local_receiver_unit_call_pair(method)
                        .and_then(|calls| {
                            calls
                                .into_iter()
                                .find(|binding| binding.typed_apply == root)
                        })
                })
        {
            let Some(Type::TermRef {
                target: TermRefTarget::Symbol(target),
                ..
            }) = store.types.try_get(function.ty)
            else {
                return Err(PickleError::BodyType {
                    tree: application.function,
                    ty: function.ty,
                });
            };
            let argument =
                ast.try_get(application.args[0])
                    .ok_or(PickleError::InvalidTypedTree {
                        tree: application.args[0],
                    })?;
            let receiver =
                ast.try_get(selection.qualifier)
                    .ok_or(PickleError::InvalidTypedTree {
                        tree: selection.qualifier,
                    })?;
            let Some(Type::TermRef {
                prefix,
                target: TermRefTarget::Symbol(receiver_symbol),
            }) = store.types.try_get(receiver.ty)
            else {
                return Err(PickleError::BodyType {
                    tree: selection.qualifier,
                    ty: receiver.ty,
                });
            };
            let Some(Type::TermRef {
                prefix: argument_prefix,
                target: TermRefTarget::Symbol(argument_symbol),
            }) = store.types.try_get(argument.ty)
            else {
                return Err(PickleError::BodyType {
                    tree: application.args[0],
                    ty: argument.ty,
                });
            };
            let target_owner = store
                .symbols
                .contains(*target)
                .then(|| store.symbols.get(*target).owner)
                .flatten()
                .ok_or(PickleError::InvalidSymbol { symbol: *target })?;
            let SymbolInfo::Complete(receiver_type) = store.symbols.get(*receiver_symbol).info
            else {
                return Err(PickleError::IncompleteSymbol {
                    symbol: *receiver_symbol,
                    info: store.symbols.get(*receiver_symbol).info,
                });
            };
            if binding.typed_apply != root
                || binding.typed_select != application.function
                || binding.typed_receiver != selection.qualifier
                || binding.typed_argument != application.args[0]
                || binding.method != *target
                || binding.receiver != *receiver_symbol
                || binding.argument_formal != *argument_symbol
                || !parameters.contains(argument_symbol)
                || *prefix != context.definitions().no_prefix
                || *argument_prefix != context.definitions().no_prefix
                || !matches!(receiver.kind, TreeKind::Ident(_))
                || tree.ty != context.definitions().unit
                || store.symbols.get(*target).kind != dotty_core::SymbolKind::Method
                || !matches!(store.symbols.get(*target).info, dotty_core::SymbolInfo::Complete(signature)
                    if matches!(store.types.try_get(signature), Some(Type::Method(method_signature))
                        if method_signature.params.len() == 1
                            && method_signature.params[0].ty == context.definitions().int
                            && method_signature.result == context.definitions().unit))
            {
                return Err(PickleError::Reference {
                    symbol: *target,
                    reason: crate::ReferenceError::Owner,
                });
            }
            let receiver_label = lower_expression_inner(
                store,
                ast,
                selection.qualifier,
                method,
                parameters,
                ExpressionState { depth, budget },
                context,
            )?;
            let selected = context.same_source_method_select_in(
                target_owner,
                *target,
                receiver_label,
                receiver_type,
                true,
                &[],
            )?;
            let argument_label = lower_expression_inner(
                store,
                ast,
                application.args[0],
                method,
                parameters,
                ExpressionState { depth, budget },
                context,
            )?;
            return context.wire_node(AstNode::Length {
                tag: APPLY_TAG,
                fields: vec![AstField::Tree(selected), AstField::Tree(argument_label)],
            });
        }
        let same_class_target = matches!(store.types.try_get(function.ty), Some(Type::TermRef { target: TermRefTarget::Symbol(target), .. })
            if store.symbols.contains(*target) && store.symbols.contains(method)
                && store.symbols.get(*target).owner == store.symbols.get(method).owner);
        let sibling_target = matches!(store.types.try_get(function.ty), Some(Type::TermRef {target:TermRefTarget::Symbol(target),..})
            if store.symbols.contains(*target) && store.symbols.get(*target).owner.is_some_and(|owner| context.is_same_source_external_class(owner)));
        if (application.args.is_empty()
            || (matches!(application.args.len(), 1 | 2) && sibling_target))
            && !same_class_target
        {
            let TreeKind::Select(selection) = &function.kind else {
                return Err(PickleError::Unsupported {
                    feature: UnsupportedFeature::BodyExpression,
                    symbol: Some(method),
                });
            };
            let Some(Type::TermRef {
                prefix,
                target: TermRefTarget::Symbol(target),
            }) = store.types.try_get(function.ty)
            else {
                return Err(PickleError::BodyType {
                    tree: application.function,
                    ty: function.ty,
                });
            };
            let target = *target;
            let target_owner = store
                .symbols
                .contains(target)
                .then(|| store.symbols.get(target).owner)
                .flatten()
                .ok_or(PickleError::InvalidSymbol { symbol: target })?;
            let typed_receiver =
                ast.try_get(selection.qualifier)
                    .ok_or(PickleError::InvalidTypedTree {
                        tree: selection.qualifier,
                    })?;
            let Some(Type::TermRef {
                target: TermRefTarget::Symbol(receiver_symbol),
                ..
            }) = store.types.try_get(typed_receiver.ty)
            else {
                return Err(PickleError::BodyType {
                    tree: selection.qualifier,
                    ty: typed_receiver.ty,
                });
            };
            let SymbolInfo::Complete(owner_type) = store.symbols.get(*receiver_symbol).info else {
                return Err(PickleError::IncompleteSymbol {
                    symbol: *receiver_symbol,
                    info: store.symbols.get(*receiver_symbol).info,
                });
            };
            if !matches!(
                store.types.try_get(owner_type),
                Some(Type::TypeRef {
                    target: dotty_core::TypeRefTarget::Symbol(class),
                    ..
                }) if *class == target_owner
            ) {
                return Err(PickleError::Reference {
                    symbol: target,
                    reason: crate::ReferenceError::Owner,
                });
            }
            if target_owner
                == store
                    .symbols
                    .get(method)
                    .owner
                    .ok_or(PickleError::InvalidSymbol { symbol: method })?
                || *prefix
                    != ast
                        .try_get(selection.qualifier)
                        .ok_or(PickleError::InvalidTypedTree {
                            tree: selection.qualifier,
                        })?
                        .ty
            {
                return Err(PickleError::Reference {
                    symbol: target,
                    reason: crate::ReferenceError::Owner,
                });
            }
            let receiver = lower_expression_inner(
                store,
                ast,
                selection.qualifier,
                method,
                parameters,
                ExpressionState { depth, budget },
                context,
            )?;
            let primitive_arguments = application
                .args
                .iter()
                .enumerate()
                .map(|(index, &argument)| {
                    let node = ast
                        .try_get(argument)
                        .ok_or(PickleError::InvalidTypedTree { tree: argument })?;
                    if matches!(node.kind, TreeKind::If(_)) {
                        // The validated conditional may have a singleton result.
                        // Its signed call parameter remains the exact canonical
                        // category of the callee, not a reconstructed node type.
                        let SymbolInfo::Complete(signature_type) = store.symbols.get(target).info else {
                            return Err(PickleError::IncompleteSymbol {
                                symbol: target, info: store.symbols.get(target).info,
                            });
                        };
                        let Some(Type::Method(signature)) = store.types.try_get(signature_type) else {
                            return Err(PickleError::MalformedType {
                                ty: signature_type, role: crate::TypeRole::Parameter,
                            });
                        };
                        let parameter = signature.params.get(index).ok_or(PickleError::MalformedType {
                            ty: signature_type, role: crate::TypeRole::Parameter,
                        })?;
                        return Ok(parameter.ty);
                    }
                    if matches!(node.kind, TreeKind::Apply(_))
                        && (node.ty == context.definitions().int
                            || matches!(store.types.try_get(node.ty), Some(Type::Constant(Constant::Int(_)))))
                    {
                        // The validated plan restricts these operands to canonical
                        // Int arithmetic; reuse its existing expression projection.
                        return Ok(context.definitions().int);
                    }
                    if (matches!(node.kind, TreeKind::Apply(_))
                        && (node.ty == context.definitions().boolean
                            || matches!(store.types.try_get(node.ty), Some(Type::Constant(Constant::Boolean(_))))))
                        || (matches!(node.kind, TreeKind::Select(_))
                            && matches!(store.types.try_get(node.ty), Some(Type::TermRef {target: TermRefTarget::Symbol(target), ..})
                                if context.is_registered_boolean_unary_not_target(*target)?))
                    {
                        return Ok(context.definitions().boolean);
                    }
                    if let TreeKind::Literal(literal) = &node.kind {
                        if !matches!(store.types.try_get(node.ty),Some(Type::Constant(value)) if value==&literal.value) {
                            return Err(PickleError::BodyType {tree:argument,ty:node.ty});
                        }
                        let definitions = context.definitions();
                        return match literal.value {
                            Constant::Int(_) => Ok(definitions.int),
                            Constant::Boolean(_) => Ok(definitions.boolean),
                            Constant::Long(_) => Ok(definitions.long),
                            Constant::FloatBits(_) => Ok(definitions.float),
                            Constant::DoubleBits(_) => Ok(definitions.double),
                            _ => Err(PickleError::BodyType {tree:argument,ty:node.ty}),
                        };
                    }
                    let Some(Type::TermRef {
                        prefix,
                        target: TermRefTarget::Symbol(formal),
                    }) = store.types.try_get(node.ty)
                    else {
                        return Err(PickleError::BodyType {
                            tree: argument,
                            ty: node.ty,
                        });
                    };
                    if store.symbols.contains(*formal)
                        && store.symbols.get(*formal).kind == dotty_core::SymbolKind::Field
                        && matches!(node.kind, TreeKind::Ident(_) | TreeKind::Select(_))
                        && store.symbols.get(*formal).owner == store.symbols.get(method).owner
                        && matches!(store.types.try_get(*prefix), Some(Type::ThisType { class })
                            if Some(*class) == store.symbols.get(method).owner)
                    {
                        let SymbolInfo::Complete(ty) = store.symbols.get(*formal).info else {
                            return Err(PickleError::IncompleteSymbol {
                                symbol: *formal, info: store.symbols.get(*formal).info,
                            });
                        };
                        return Ok(ty);
                    }
                    if *prefix != context.definitions().no_prefix
                        || !parameters.contains(formal)
                        || !matches!(node.kind, TreeKind::Ident(_))
                        || !store.symbols.contains(*formal)
                        || store.symbols.get(*formal).owner != Some(method)
                    {
                        return Err(PickleError::Reference {
                            symbol: *formal,
                            reason: crate::ReferenceError::Owner,
                        });
                    }
                    let SymbolInfo::Complete(ty) = store.symbols.get(*formal).info else {
                        return Err(PickleError::IncompleteSymbol {
                            symbol: *formal,
                            info: store.symbols.get(*formal).info,
                        });
                    };
                    Ok(ty)
                })
                .collect::<Result<Vec<_>, PickleError>>()?;
            let selected = context.same_source_method_select_in(
                target_owner,
                target,
                receiver,
                owner_type,
                false,
                &primitive_arguments,
            )?;
            let mut fields = vec![AstField::Tree(selected)];
            for &argument in &application.args {
                let label = lower_expression_inner(
                    store,
                    ast,
                    argument,
                    method,
                    parameters,
                    ExpressionState {
                        depth: child_expression_depth(ast, argument, depth),
                        budget,
                    },
                    context,
                )?;
                fields.push(AstField::Tree(label));
            }
            return context.wire_node(AstNode::Length {
                tag: APPLY_TAG,
                fields,
            });
        }
        if let TreeKind::Select(selection) = &function.kind
            && let Some(Type::TermRef {
                target: TermRefTarget::Symbol(target),
                ..
            }) = store.types.try_get(function.ty)
            && (context.is_registered_int_arithmetic_target(*target)?
                || context.is_registered_int_comparison_target(*target)?
                || context.int_equality_operator(*target).is_some()
                || context.is_registered_boolean_binary_target(*target)?)
        {
            if application.args.len() != 1 || application.kind != ApplyKind::Regular {
                return Err(PickleError::PrimitiveOperatorArity {
                    symbol: *target,
                    expected: Some(1),
                    actual: Some(application.args.len()),
                });
            }
            let receiver =
                ast.try_get(selection.qualifier)
                    .ok_or(PickleError::InvalidTypedTree {
                        tree: selection.qualifier,
                    })?;
            let receiver_depth = if matches!(
                receiver.kind,
                TreeKind::Apply(_) | TreeKind::Block(_) | TreeKind::If(_) | TreeKind::Select(_)
            ) {
                depth + 1
            } else {
                depth
            };
            let receiver_label = lower_expression_inner(
                store,
                ast,
                selection.qualifier,
                method,
                parameters,
                ExpressionState {
                    depth: receiver_depth,
                    budget,
                },
                context,
            )?;
            let argument = application.args[0];
            let argument_depth = if matches!(
                ast.try_get(argument).map(|argument| &argument.kind),
                Some(
                    TreeKind::Apply(_) | TreeKind::Block(_) | TreeKind::If(_) | TreeKind::Select(_)
                )
            ) {
                depth + 1
            } else {
                depth
            };
            let argument_label = lower_expression_inner(
                store,
                ast,
                argument,
                method,
                parameters,
                ExpressionState {
                    depth: argument_depth,
                    budget,
                },
                context,
            )?;
            let SymbolInfo::Complete(signature_type) = store.symbols.get(*target).info else {
                return Err(PickleError::IncompleteSymbol {
                    symbol: *target,
                    info: store.symbols.get(*target).info,
                });
            };
            let Type::Method(signature) = store
                .types
                .try_get(signature_type)
                .ok_or(PickleError::IncompleteType { ty: signature_type })?
            else {
                return Err(PickleError::MalformedType {
                    ty: signature_type,
                    role: crate::TypeRole::Parameter,
                });
            };
            let parameter_types = signature
                .params
                .iter()
                .map(|parameter| parameter.ty)
                .collect::<Vec<_>>();
            let result_type = signature.result;
            let receiver_type = receiver.ty;
            let selected = if context.int_equality_operator(*target).is_some() {
                context.int_equality_select(*target, receiver_label)?
            } else {
                context.primitive_operator_select(
                    *target,
                    receiver_label,
                    receiver_type,
                    &parameter_types,
                    result_type,
                    Some(1),
                )?
            };
            return context.wire_node(AstNode::Length {
                tag: APPLY_TAG,
                fields: vec![AstField::Tree(selected), AstField::Tree(argument_label)],
            });
        }
        let Type::TermRef {
            prefix,
            target: TermRefTarget::Symbol(target),
        } = store
            .types
            .try_get(function.ty)
            .ok_or(PickleError::BodyType {
                tree: application.function,
                ty: function.ty,
            })?
        else {
            return Err(PickleError::BodyType {
                tree: application.function,
                ty: function.ty,
            });
        };
        let explicit_this = matches!(function.kind, TreeKind::Select(_));
        if let TreeKind::Select(selection) = &function.kind {
            budget.visit(selection.qualifier, depth)?;
        }
        let class = store
            .symbols
            .get(method)
            .owner
            .ok_or(PickleError::InvalidSymbol { symbol: method })?;
        if !matches!(store.types.try_get(*prefix), Some(Type::ThisType { class: prefix_class }) if *prefix_class == class)
        {
            return Err(PickleError::Reference {
                symbol: *target,
                reason: crate::ReferenceError::Owner,
            });
        }
        if ![
            context.definitions().int,
            context.definitions().boolean,
            context.definitions().long,
            context.definitions().float,
            context.definitions().double,
            context.definitions().unit,
        ]
        .contains(&tree.ty)
        {
            if application.args.len() != 1 {
                return Err(PickleError::Unsupported {
                    feature: UnsupportedFeature::BodyExpression,
                    symbol: Some(method),
                });
            }
            let Some(binding) = context.planned_call(method) else {
                return Err(PickleError::Unsupported {
                    feature: UnsupportedFeature::BodyExpression,
                    symbol: Some(method),
                });
            };
            let encoded_receiver = match &function.kind {
                TreeKind::Ident(_) => None,
                TreeKind::Select(selection) => Some(selection.qualifier),
                _ => None,
            };
            let argument =
                ast.try_get(application.args[0])
                    .ok_or(PickleError::InvalidTypedTree {
                        tree: application.args[0],
                    })?;
            if binding.typed_apply != root
                || binding.typed_function != application.function
                || binding.typed_argument != application.args[0]
                || binding.typed_receiver != encoded_receiver
                || binding.method != *target
                || binding.owner != class
                || binding.result_type != tree.ty
                || binding.formal_type != context.definitions().int
                || !parameters.contains(&binding.caller_formal)
                || !matches!(store.types.try_get(argument.ty), Some(Type::TermRef {
                    prefix,
                    target: TermRefTarget::Symbol(symbol),
                }) if *prefix == context.definitions().no_prefix && *symbol == binding.caller_formal)
            {
                return Err(PickleError::Reference {
                    symbol: binding.method,
                    reason: crate::ReferenceError::Owner,
                });
            }
        }
        let function_label = context.same_class_method_select_in(
            class,
            *target,
            explicit_this,
            application.args.len(),
        )?;
        let mut fields = vec![AstField::Tree(function_label)];
        for &argument in &application.args {
            let argument_depth = child_expression_depth(ast, argument, depth);
            fields.push(AstField::Tree(lower_expression_inner(
                store,
                ast,
                argument,
                method,
                parameters,
                ExpressionState {
                    depth: argument_depth,
                    budget,
                },
                context,
            )?));
        }
        return context.wire_node(AstNode::Length {
            tag: APPLY_TAG,
            fields,
        });
    }
    if let TreeKind::Ident(_) = &tree.kind {
        let Type::TermRef {
            prefix,
            target: TermRefTarget::Symbol(target),
        } = store.types.try_get(tree.ty).ok_or(PickleError::BodyType {
            tree: root,
            ty: tree.ty,
        })?
        else {
            return Err(PickleError::BodyType {
                tree: root,
                ty: tree.ty,
            });
        };
        if parameters.contains(target) {
            if !matches!(store.types.try_get(*prefix), Some(Type::NoPrefix)) {
                return Err(PickleError::Reference {
                    symbol: *target,
                    reason: crate::ReferenceError::Owner,
                });
            }
            return context.local_reference(*target, None);
        }
        if store.symbols.contains(*target)
            && store.symbols.get(*target).kind == dotty_core::SymbolKind::Local
            && store.symbols.get(*target).owner == Some(method)
        {
            if !matches!(store.types.try_get(*prefix), Some(Type::NoPrefix)) {
                return Err(PickleError::Reference {
                    symbol: *target,
                    reason: crate::ReferenceError::Owner,
                });
            }
            return context.local_reference(*target, None);
        }
        let class = store
            .symbols
            .contains(method)
            .then(|| store.symbols.get(method).owner)
            .flatten()
            .ok_or(PickleError::InvalidSymbol { symbol: method })?;
        if store.symbols.contains(*target)
            && store.symbols.get(*target).kind == dotty_core::SymbolKind::Method
            && store.symbols.get(*target).owner == Some(class)
            && matches!(store.types.try_get(*prefix), Some(Type::ThisType { class: prefix_class }) if *prefix_class == class)
        {
            return context.same_class_method_select(class, *target);
        }
        if store.symbols.contains(*target)
            && store.symbols.get(*target).kind == dotty_core::SymbolKind::Field
        {
            return context.same_class_field_select(class, *target, false);
        }
        if !parameters.contains(target) {
            return Err(PickleError::Reference {
                symbol: *target,
                reason: crate::ReferenceError::NotRegistered,
            });
        }
        return context.local_reference(*target, None);
    }
    if let TreeKind::Select(selection) = &tree.kind {
        if let Some(Type::TermRef {
            target: TermRefTarget::Symbol(target),
            ..
        }) = store.types.try_get(tree.ty)
            && context.is_registered_boolean_unary_not_target(*target)?
        {
            let receiver =
                ast.try_get(selection.qualifier)
                    .ok_or(PickleError::InvalidTypedTree {
                        tree: selection.qualifier,
                    })?;
            let receiver_depth = if matches!(
                receiver.kind,
                TreeKind::Apply(_) | TreeKind::Block(_) | TreeKind::If(_) | TreeKind::Select(_)
            ) {
                depth + 1
            } else {
                depth
            };
            let receiver_label = lower_expression_inner(
                store,
                ast,
                selection.qualifier,
                method,
                parameters,
                ExpressionState {
                    depth: receiver_depth,
                    budget,
                },
                context,
            )?;
            let SymbolInfo::Complete(result_type) = store.symbols.get(*target).info else {
                return Err(PickleError::IncompleteSymbol {
                    symbol: *target,
                    info: store.symbols.get(*target).info,
                });
            };
            return context.primitive_operator_select(
                *target,
                receiver_label,
                receiver.ty,
                &[],
                result_type,
                None,
            );
        }
        let qualifier = ast
            .try_get(selection.qualifier)
            .ok_or(PickleError::InvalidTypedTree {
                tree: selection.qualifier,
            })?;
        if !matches!(qualifier.kind, TreeKind::This(this) if this.qual.is_none()) {
            return Err(PickleError::Unsupported {
                feature: UnsupportedFeature::BodyExpression,
                symbol: Some(method),
            });
        }
        let Type::TermRef {
            prefix,
            target: TermRefTarget::Symbol(target),
        } = store.types.try_get(tree.ty).ok_or(PickleError::BodyType {
            tree: root,
            ty: tree.ty,
        })?
        else {
            return Err(PickleError::BodyType {
                tree: root,
                ty: tree.ty,
            });
        };
        let class = store
            .symbols
            .contains(method)
            .then(|| store.symbols.get(method).owner)
            .flatten()
            .ok_or(PickleError::InvalidSymbol { symbol: method })?;
        if !store.symbols.contains(*target)
            || store.symbols.get(*target).owner != Some(class)
            || !matches!(store.types.try_get(*prefix), Some(Type::ThisType { class: prefix_class }) if *prefix_class == class)
            || !matches!(store.types.try_get(qualifier.ty), Some(Type::ThisType { class: qualifier_class }) if *qualifier_class == class)
        {
            return Err(PickleError::Reference {
                symbol: *target,
                reason: crate::ReferenceError::Owner,
            });
        }
        return match store.symbols.get(*target).kind {
            dotty_core::SymbolKind::Method => {
                context.same_class_method_select_on_this(class, *target)
            }
            dotty_core::SymbolKind::Field => context.same_class_field_select(class, *target, true),
            _ => Err(PickleError::Reference {
                symbol: *target,
                reason: crate::ReferenceError::Kind,
            }),
        };
    }
    let TreeKind::Literal(literal) = &tree.kind else {
        return Err(PickleError::Unsupported {
            feature: UnsupportedFeature::BodyExpression,
            symbol: Some(method),
        });
    };
    // Primitive constants retain their singleton semantic type but serialize
    // directly as their Scala 3.9 constant leaves.
    let tag_and_value = match (&literal.value, store.types.try_get(tree.ty)) {
        (Constant::Int(value), Some(Type::Constant(Constant::Int(type_value))))
            if value == type_value =>
        {
            (INTCONST_TAG, TermValue::Int(*value))
        }
        (Constant::Long(value), Some(Type::Constant(Constant::Long(type_value))))
            if value == type_value =>
        {
            (LONGCONST_TAG, TermValue::LongInt(*value))
        }
        (Constant::FloatBits(value), Some(Type::Constant(Constant::FloatBits(type_value))))
            if value == type_value =>
        {
            (
                dotty_tasty::tasty::FLOATCONST_TAG,
                TermValue::Int(i32::from_ne_bytes(value.to_ne_bytes())),
            )
        }
        (Constant::DoubleBits(value), Some(Type::Constant(Constant::DoubleBits(type_value))))
            if value == type_value =>
        {
            (
                dotty_tasty::tasty::DOUBLECONST_TAG,
                TermValue::LongInt(i64::from_ne_bytes(value.to_ne_bytes())),
            )
        }
        (Constant::Boolean(value), Some(Type::Constant(Constant::Boolean(type_value))))
            if value == type_value =>
        {
            (
                if *value {
                    TRUECONST_TAG
                } else {
                    FALSECONST_TAG
                },
                TermValue::Boolean(*value),
            )
        }
        (Constant::Unit, Some(Type::Constant(Constant::Unit))) => (UNITCONST_TAG, TermValue::Unit),
        (Constant::Unit, _) if tree.ty == context.definitions().unit => {
            (UNITCONST_TAG, TermValue::Unit)
        }
        _ => {
            return Err(PickleError::BodyType {
                tree: root,
                ty: tree.ty,
            });
        }
    };
    let term = SimpleTerm::new(tag_and_value.0, tag_and_value.1).map_err(|cause| {
        PickleError::Encoding {
            cause: Box::new(cause.into()),
        }
    })?;
    context.wire_node(AstNode::Leaf(term))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MAX_EXPRESSION_DEPTH;

    #[test]
    fn configured_expression_depth_cannot_raise_recursive_stack_ceiling() {
        let budget = ExpressionBudget {
            max_depth: bounded_expression_depth(usize::MAX),
            item_limit: 1_000,
            remaining: 1_000,
            visited: HashSet::new(),
        };
        assert_eq!(
            budget.check_depth(MAX_EXPRESSION_DEPTH + 1),
            Err(PickleError::LimitExceeded {
                kind: LimitKind::ExpressionDepth,
                limit: MAX_EXPRESSION_DEPTH,
            })
        );
    }
}
