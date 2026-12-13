//! Exact source/typed validation for bounded Long/Float/Double method values.
use super::*;

impl Validator<'_, '_> {
    pub(super) fn validate_numeric_value(
        &mut self,
        source_id: TreeId<Untyped>,
        typed_id: TreeId<Typed>,
        method: &MethodPicklePlan,
        result_type: TypeId,
        depth: usize,
        visited: &mut HashSet<TreeId<Typed>>,
    ) -> Result<(), PickleError> {
        if depth > self.limits.expression_depth_limit() {
            return Err(PickleError::LimitExceeded {
                kind: LimitKind::ExpressionDepth,
                limit: self.limits.expression_depth_limit(),
            });
        }
        let p = self.plan;
        let source = self.source_tree(source_id)?;
        let typed = p
            .typed_ast
            .try_get(typed_id)
            .ok_or(PickleError::InvalidTypedTree { tree: typed_id })?;
        self.source_typed_binding(source_id, typed_id)?;
        if matches!(source.kind, TreeKind::Block(_))
            && let Some(result) = self.numeric_source_block_result(source_id, typed_id)?
        {
            return self.validate_numeric_value(
                result,
                typed_id,
                method,
                result_type,
                depth + 1,
                visited,
            );
        }
        if let TreeKind::PhaseSpecific(UntypedNode::Parens(parens)) = &source.kind {
            self.span(source.position)?;
            self.charge(1)?;
            return self.validate_numeric_value(
                parens.inner,
                typed_id,
                method,
                result_type,
                depth + 1,
                visited,
            );
        }
        if matches!(
            (&source.kind, &typed.kind),
            (TreeKind::Typed(_), TreeKind::Typed(_))
        ) {
            return self.validate_primitive_ascription(
                source_id,
                typed_id,
                method,
                result_type,
                depth + 1,
                visited,
            );
        }
        if matches!(
            (&source.kind, &typed.kind),
            (TreeKind::Apply(_), TreeKind::Apply(_))
        ) {
            // The shared call validator charges and records this root, then
            // authenticates the exact callee/result and ordered argument edges.
            return self.validate_nested_application(
                source_id,
                typed_id,
                method,
                result_type,
                depth,
                visited,
            );
        }
        if matches!(
            typed.kind,
            TreeKind::Block(_) | TreeKind::If(_) | TreeKind::Match(_)
        ) {
            // Value positions can contain ordinary control flow, but not a
            // nested return that would bypass the initializer/assignment/value.
            if self.contains_local_return(source_id, typed_id) {
                return Err(
                    self.unsupported(UnsupportedFeature::BodyExpression, Some(method.symbol))
                );
            }
            return self
                .validate_return_flow(source_id, typed_id, method, result_type, depth, visited)
                .map(|_| ());
        }
        self.paired_source_typed_span(source.position, typed.position, typed_id)?;
        self.charge(1)?;
        if !visited.insert(typed_id) {
            return Err(PickleError::RepeatedExpression { tree: typed_id });
        }
        match (&source.kind, &typed.kind) {
            (TreeKind::Literal(source), TreeKind::Literal(value)) => {
                let valid = match (&value.value, self.ty(typed.ty)?) {
                    (Constant::Long(actual), Type::Constant(Constant::Long(ty))) => {
                        result_type == p.definitions.long && actual == ty
                    }
                    (Constant::FloatBits(actual), Type::Constant(Constant::FloatBits(ty))) => {
                        result_type == p.definitions.float && actual == ty
                    }
                    (Constant::DoubleBits(actual), Type::Constant(Constant::DoubleBits(ty))) => {
                        result_type == p.definitions.double && actual == ty
                    }
                    _ => false,
                };
                if !valid {
                    return Err(PickleError::BodyType {
                        tree: typed_id,
                        ty: typed.ty,
                    });
                }
                // Constant equality compares raw bits, including signed zero and NaNs.
                if source.value != value.value {
                    return Err(PickleError::SourceShape {
                        tree: source_id,
                        expected: SourceRole::Body,
                    });
                }
            }
            (TreeKind::PhaseSpecific(UntypedNode::Number(number)), TreeKind::Literal(value)) => {
                // Unsuffixed decimal/exponent syntax remains raw in the source AST.
                // Authenticate its spelling with the same finite f64 conversion as
                // the typer, after applying the existing bounded-name check.
                if result_type != p.definitions.double
                    || !matches!(number.kind, NumberKind::Decimal | NumberKind::Floating)
                {
                    return Err(PickleError::SourceShape {
                        tree: source_id,
                        expected: SourceRole::Body,
                    });
                }
                let Constant::DoubleBits(actual) = value.value else {
                    return Err(PickleError::BodyType {
                        tree: typed_id,
                        ty: typed.ty,
                    });
                };
                if !matches!(self.ty(typed.ty)?, Type::Constant(Constant::DoubleBits(bits)) if *bits == actual)
                {
                    return Err(PickleError::BodyType {
                        tree: typed_id,
                        ty: typed.ty,
                    });
                }
                let bits = self
                    .name_text(number.text)?
                    .replace('_', "")
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite())
                    .map(f64::to_bits);
                if bits != Some(actual) {
                    return Err(PickleError::SourceShape {
                        tree: source_id,
                        expected: SourceRole::Body,
                    });
                }
            }
            (TreeKind::Ident(source), TreeKind::Ident(value))
                if source.name == value.name && source.backquoted == value.backquoted =>
            {
                let Type::TermRef {
                    prefix,
                    target: TermRefTarget::Symbol(target),
                } = self.ty(typed.ty)?
                else {
                    return Err(PickleError::BodyType {
                        tree: typed_id,
                        ty: typed.ty,
                    });
                };
                let symbol = self.symbol(*target)?;
                if symbol.kind == SymbolKind::Field && self.class_members.is_some() {
                    if self.unqualified_name_is_shadowed(source.name, method) {
                        return Err(PickleError::Reference {
                            symbol: *target,
                            reason: crate::ReferenceError::NotRegistered,
                        });
                    }
                    return self.same_class_field_target(
                        *target,
                        source.name,
                        *prefix,
                        typed_id,
                        result_type,
                    );
                }
                let formal = symbol.kind == SymbolKind::Parameter
                    && method
                        .parameter_clauses
                        .iter()
                        .flatten()
                        .any(|s| s == target);
                let local = symbol.kind == SymbolKind::Local
                    && self.registered_local_symbols.contains(target)
                    && self.visible_locals.contains(target);
                let complete = self.complete(*target)?;
                // Only authenticated, visible locals may yield their numeric
                // family while retaining a raw-bit-exact singleton declaration.
                let singleton_local = local
                    && match self.ty(complete)? {
                        Type::Constant(Constant::Long(_)) => result_type == p.definitions.long,
                        Type::Constant(Constant::FloatBits(_)) => {
                            result_type == p.definitions.float
                        }
                        Type::Constant(Constant::DoubleBits(_)) => {
                            result_type == p.definitions.double
                        }
                        _ => false,
                    };
                if !formal && !local
                    || symbol.name != value.name
                    || symbol.owner != Some(method.symbol)
                    || *prefix != p.definitions.no_prefix
                    || !matches!(self.ty(*prefix)?, Type::NoPrefix)
                    || (complete != result_type && !singleton_local)
                {
                    return Err(PickleError::Reference {
                        symbol: *target,
                        reason: crate::ReferenceError::NotRegistered,
                    });
                }
            }
            (TreeKind::Select(source), TreeKind::Select(value)) => {
                if source.name != value.name || source.backquoted != value.backquoted {
                    return Err(PickleError::SourceShape {
                        tree: source_id,
                        expected: SourceRole::Body,
                    });
                }
                self.charge(1)?;
                if !visited.insert(value.qualifier) {
                    return Err(PickleError::RepeatedExpression {
                        tree: value.qualifier,
                    });
                }
                let source_receiver = self.source_tree(source.qualifier)?;
                let receiver =
                    p.typed_ast
                        .try_get(value.qualifier)
                        .ok_or(PickleError::InvalidTypedTree {
                            tree: value.qualifier,
                        })?;
                if !matches!(source_receiver.kind, TreeKind::This(this) if this.qual.is_none())
                    || !matches!(receiver.kind, TreeKind::This(this) if this.qual.is_none())
                {
                    return Err(
                        self.unsupported(UnsupportedFeature::BodyExpression, Some(method.symbol))
                    );
                }
                self.source_typed_binding(source.qualifier, value.qualifier)?;
                self.paired_source_typed_span(
                    source_receiver.position,
                    receiver.position,
                    value.qualifier,
                )?;
                let Type::TermRef {
                    prefix,
                    target: TermRefTarget::Symbol(target),
                } = self.ty(typed.ty)?
                else {
                    return Err(PickleError::BodyType {
                        tree: typed_id,
                        ty: typed.ty,
                    });
                };
                if !matches!(self.ty(receiver.ty)?, Type::ThisType {class} if *class == p.class) {
                    return Err(PickleError::Reference {
                        symbol: *target,
                        reason: crate::ReferenceError::Owner,
                    });
                }
                self.same_class_field_target(*target, source.name, *prefix, typed_id, result_type)?;
            }
            _ => {
                return Err(
                    self.unsupported(UnsupportedFeature::BodyExpression, Some(method.symbol))
                );
            }
        }
        Ok(())
    }
}
