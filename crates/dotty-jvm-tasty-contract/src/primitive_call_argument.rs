use super::*;
use dotty_classfile::constant_pool::ConstantPool;
use dotty_jvm::{JvmParameterLocal, JvmType};

// A streaming audit of the already validated, bounded primitive operand tree.
// Return the peak relative stack usage; successful operands leave their width.
pub(super) struct ArgumentAudit<'a> {
    pub pool: &'a ConstantPool,
    pub code: &'a [u8],
    pub store: &'a SemanticStore,
    pub definitions: &'a Definitions,
    pub ast: &'a AstArena<Typed>,
    pub fields: &'a [dotty_jvm::JvmFieldMetadata],
    pub class: SymbolId,
    pub internal_name: &'a str,
    pub parameters: &'a [JvmParameterLocal],
    pub remaining: usize,
}

impl ArgumentAudit<'_> {
    pub fn take(
        &mut self,
        argument: TreeId<Typed>,
        expected: &JvmType,
        pc: &mut usize,
        depth: usize,
    ) -> Result<u16, String> {
        if depth > dotty_jvm::JVM_EXPRESSION_DEPTH_LIMIT || self.remaining == 0 {
            return Err("primitive argument expression exceeds the JVM audit limits".into());
        }
        self.remaining -= 1;
        let node = self
            .ast
            .try_get(argument)
            .ok_or("stale primitive argument")?;
        if let TreeKind::Typed(ascription) = &node.kind {
            let category = match expected {
                JvmType::Int => self.definitions.int,
                JvmType::Boolean => self.definitions.boolean,
                JvmType::Long => self.definitions.long,
                JvmType::Float => self.definitions.float,
                JvmType::Double => self.definitions.double,
                JvmType::Reference(_) => return Err("ascribed argument is not primitive".into()),
            };
            if self.remaining == 0 {
                return Err("ascribed argument exceeds the JVM audit limits".into());
            }
            self.remaining -= 1;
            let tpt = self
                .ast
                .try_get(ascription.tpt)
                .ok_or("stale argument type tree")?;
            if node.ty != category
                || tpt.ty != category
                || !matches!(tpt.kind, TreeKind::TypeTree(_))
            {
                return Err("ascribed argument has a different category or type tree".into());
            }
            // Same-category ascriptions preserve the operand's instructions,
            // result width and peak stack, and introduce no conversion.
            return self.take(ascription.expr, expected, pc, depth + 1);
        }
        if let TreeKind::If(branch) = &node.kind {
            let expected_descriptor = match expected {
                JvmType::Int => "I",
                JvmType::Boolean => "Z",
                JvmType::Long => "J",
                JvmType::Float => "F",
                JvmType::Double => "D",
                JvmType::Reference(_) => return Err("conditional argument is not primitive".into()),
            };
            let actual_descriptor = match self.store.types.try_get(node.ty) {
                Some(Type::Constant(value)) => match value {
                    dotty_core::Constant::Int(_) => Some("I"),
                    dotty_core::Constant::Boolean(_) => Some("Z"),
                    dotty_core::Constant::Long(_) => Some("J"),
                    dotty_core::Constant::FloatBits(_) => Some("F"),
                    dotty_core::Constant::DoubleBits(_) => Some("D"),
                    _ => None,
                },
                _ => primitive_descriptor(self.definitions, node.ty),
            };
            if actual_descriptor != Some(expected_descriptor) {
                return Err("conditional argument has a different result category".into());
            }
            let condition = self.take(branch.cond, &JvmType::Boolean, pc, depth + 1)?;
            let if_pc = *pc;
            take_factory_call_opcode(self.code, pc, 0x99, "conditional argument ifeq")?;
            let else_target = take_factory_branch_target(self.code, pc, if_pc)?;
            let then_peak = self.take(branch.then_branch, expected, pc, depth + 1)?;
            let goto_pc = *pc;
            take_factory_call_opcode(self.code, pc, 0xa7, "conditional argument goto")?;
            let join = take_factory_branch_target(self.code, pc, goto_pc)?;
            if else_target != *pc {
                return Err("conditional else differs from canonical target".into());
            }
            let else_peak = self.take(branch.else_branch, expected, pc, depth + 1)?;
            if join != *pc {
                return Err("conditional join differs from canonical target".into());
            }
            return Ok(condition.max(then_peak).max(else_peak));
        }
        if let TreeKind::Apply(call) = &node.kind {
            let result_matches = match expected {
                JvmType::Int => {
                    node.ty == self.definitions.int
                        || matches!(
                            self.store.types.try_get(node.ty),
                            Some(Type::Constant(dotty_core::types::Constant::Int(_)))
                        )
                }
                JvmType::Boolean => {
                    node.ty == self.definitions.boolean
                        || matches!(
                            self.store.types.try_get(node.ty),
                            Some(Type::Constant(dotty_core::types::Constant::Boolean(_)))
                        )
                }
                _ => false,
            };
            if !result_matches
                || call.kind != dotty_core::ast::ApplyKind::Regular
                || call.args.len() != 1
            {
                return Err("unsupported computed primitive argument".into());
            }
            let function = self
                .ast
                .try_get(call.function)
                .ok_or("stale argument operator")?;
            let TreeKind::Select(select) = &function.kind else {
                return Err("argument operator is not selected".into());
            };
            let Some(Type::TermRef {
                prefix,
                target: TermRefTarget::Symbol(target),
            }) = self.store.types.try_get(function.ty)
            else {
                return Err("argument operator has no canonical identity".into());
            };
            if self
                .ast
                .try_get(select.qualifier)
                .is_none_or(|n| n.ty != *prefix)
            {
                return Err("argument operator prefix differs from its operand".into());
            }
            if *expected == JvmType::Boolean
                && let Some(operators) = self.definitions.boolean_primitive_operator_ids()
                && [operators.and_then, operators.or_else].contains(target)
            {
                let and = *target == operators.and_then;
                let branch_opcode = if and { 0x99 } else { 0x9a };
                let left = self.take(select.qualifier, expected, pc, depth + 1)?;
                let left_pc = *pc;
                take_factory_call_opcode(self.code, pc, branch_opcode, "short-circuit left test")?;
                let left_skip = take_factory_branch_target(self.code, pc, left_pc)?;
                // The first conditional consumes the left Boolean. RHS starts
                // with the enclosing call's stack, without a saved left value.
                let right = self.take(call.args[0], expected, pc, depth + 1)?;
                let right_pc = *pc;
                take_factory_call_opcode(self.code, pc, branch_opcode, "short-circuit right test")?;
                let right_skip = take_factory_branch_target(self.code, pc, right_pc)?;
                take_factory_call_opcode(
                    self.code,
                    pc,
                    if and { 0x04 } else { 0x03 },
                    "short-circuit normal result",
                )?;
                let goto_pc = *pc;
                take_factory_call_opcode(self.code, pc, 0xa7, "short-circuit goto")?;
                let join = take_factory_branch_target(self.code, pc, goto_pc)?;
                if left_skip != *pc || right_skip != *pc {
                    return Err("short-circuit tests do not reach the canonical skip block".into());
                }
                take_factory_call_opcode(
                    self.code,
                    pc,
                    if and { 0x03 } else { 0x04 },
                    "short-circuit skipped result",
                )?;
                if join != *pc {
                    return Err("short-circuit join differs from canonical target".into());
                }
                return Ok(left.max(right).max(1));
            }
            let (operand_type, opcode, comparison) = if *expected == JvmType::Boolean {
                let operators = self
                    .definitions
                    .boolean_primitive_operator_ids()
                    .ok_or("missing canonical Boolean operators")?;
                let int = self
                    .definitions
                    .int_primitive_operator_symbols(self.store)
                    .ok_or("missing canonical Int operators")?;
                let equality = self
                    .definitions
                    .any_equality_operator_symbols(self.store)
                    .ok_or("missing canonical equality operators")?;
                [
                    (operators.eager_and, JvmType::Boolean, 0x7e, false),
                    (operators.eager_or, JvmType::Boolean, 0x80, false),
                    (operators.xor, JvmType::Boolean, 0x82, false),
                    (operators.equal, JvmType::Boolean, 0x9f, true),
                    (operators.not_equal, JvmType::Boolean, 0xa0, true),
                    (int.less_than, JvmType::Int, 0xa1, true),
                    (int.less_or_equal, JvmType::Int, 0xa4, true),
                    (int.greater_than, JvmType::Int, 0xa3, true),
                    (int.greater_or_equal, JvmType::Int, 0xa2, true),
                    (equality.equal, JvmType::Int, 0x9f, true),
                    (equality.not_equal, JvmType::Int, 0xa0, true),
                ]
                .into_iter()
                .find_map(|(symbol, ty, opcode, comparison)| {
                    (symbol == *target).then_some((ty, opcode, comparison))
                })
                .ok_or("argument is not canonical Boolean logic or a primitive comparison")?
            } else {
                let operators = self
                    .definitions
                    .int_primitive_operator_symbols(self.store)
                    .ok_or("missing canonical Int operators")?;
                let opcode = [
                    (operators.plus, 0x60),
                    (operators.minus, 0x64),
                    (operators.multiply, 0x68),
                    (operators.divide, 0x6c),
                    (operators.remainder, 0x70),
                    (operators.bitwise_and, 0x7e),
                ]
                .into_iter()
                .find_map(|(symbol, opcode)| (symbol == *target).then_some(opcode))
                .ok_or("argument is not canonical Int arithmetic or bitwise conjunction")?;
                (JvmType::Int, opcode, false)
            };
            let left = self.take(select.qualifier, &operand_type, pc, depth + 1)?;
            let right = self.take(call.args[0], &operand_type, pc, depth + 1)?;
            let branch_pc = *pc;
            take_factory_call_opcode(self.code, pc, opcode, "primitive argument operator")?;
            if comparison {
                let truthy = take_factory_branch_target(self.code, pc, branch_pc)?;
                take_factory_call_opcode(self.code, pc, 0x03, "comparison false iconst_0")?;
                let goto_pc = *pc;
                take_factory_call_opcode(self.code, pc, 0xa7, "comparison goto")?;
                let join = take_factory_branch_target(self.code, pc, goto_pc)?;
                if truthy != *pc {
                    return Err("comparison true branch differs from canonical target".into());
                }
                take_factory_call_opcode(self.code, pc, 0x04, "comparison true iconst_1")?;
                if join != *pc {
                    return Err("comparison join differs from canonical target".into());
                }
            }
            return Ok(left.max(1 + right));
        }
        if let TreeKind::Select(select) = &node.kind
            && let Some(Type::TermRef {
                prefix,
                target: TermRefTarget::Symbol(target),
            }) = self.store.types.try_get(node.ty)
            && self
                .definitions
                .boolean_primitive_operator_ids()
                .is_some_and(|ops| ops.unary_not == *target)
        {
            if *expected != JvmType::Boolean
                || self
                    .ast
                    .try_get(select.qualifier)
                    .is_none_or(|n| n.ty != *prefix)
            {
                return Err("Boolean negation argument has a different type or prefix".into());
            }
            let peak = self.take(select.qualifier, &JvmType::Boolean, pc, depth + 1)?;
            take_factory_call_opcode(self.code, pc, 0x04, "Boolean negation iconst_1")?;
            take_factory_call_opcode(self.code, pc, 0x82, "Boolean negation ixor")?;
            return Ok(peak.max(2));
        }
        if let TreeKind::Literal(literal) = &node.kind {
            let category_matches = matches!(
                (&literal.value, expected),
                (dotty_core::types::Constant::Int(_), JvmType::Int)
                    | (dotty_core::types::Constant::Boolean(_), JvmType::Boolean)
                    | (dotty_core::types::Constant::Long(_), JvmType::Long)
                    | (dotty_core::types::Constant::FloatBits(_), JvmType::Float)
                    | (dotty_core::types::Constant::DoubleBits(_), JvmType::Double)
            );
            if !category_matches
                || !matches!(self.store.types.try_get(node.ty),Some(Type::Constant(value)) if value==&literal.value)
            {
                return Err(
                    "literal category or singleton type differs from canonical target".into(),
                );
            }
            literal_call_argument::take_literal(self.pool, self.code, pc, &literal.value)?;
            return Ok(u16::from(expected.slot_width()));
        }
        let Type::TermRef {
            prefix,
            target: TermRefTarget::Symbol(symbol),
        } = self
            .store
            .types
            .try_get(node.ty)
            .ok_or("stale primitive argument type")?
        else {
            return Err("primitive argument has no canonical formal".into());
        };
        if let Some(field) = self.fields.iter().find(|f| f.symbol() == *symbol) {
            let class = self.class;
            if field.owner() != class
                || field.value_type() != *expected
                || !matches!(self.store.types.try_get(*prefix), Some(Type::ThisType { class: owner }) if *owner == class)
            {
                return Err(
                    "primitive argument field differs from its canonical owner or type".into(),
                );
            }
            match &node.kind {
                TreeKind::Ident(_) => {}
                TreeKind::Select(select) => {
                    let qualifier = self
                        .ast
                        .try_get(select.qualifier)
                        .ok_or("stale field qualifier")?;
                    if !matches!(qualifier.kind, TreeKind::This(this) if this.qual.is_none())
                        || qualifier.ty != *prefix
                    {
                        return Err("primitive argument field is not read from current this".into());
                    }
                }
                _ => return Err("unsupported primitive field operand".into()),
            }
            take_factory_local(self.code, pc, false, 0)?;
            let index =
                take_factory_call_operand(self.code, pc, 0xb4, "primitive argument getfield")?;
            let Some(dotty_classfile::constant_pool::ConstantPoolEntry::Fieldref {
                class_index,
                name_and_type_index,
            }) = self.pool.get(index)
            else {
                return Err("primitive argument operand is not a Fieldref".into());
            };
            if self
                .pool
                .class_name(*class_index)
                .map_err(|e| format!("{e:?}"))?
                != self.internal_name
                || self
                    .pool
                    .name_and_type(*name_and_type_index)
                    .map_err(|e| format!("{e:?}"))?
                    != (field.name(), field.descriptor())
            {
                return Err("primitive argument Fieldref differs from canonical field".into());
            }
            return Ok(u16::from(expected.slot_width()));
        }
        if !matches!(node.kind, TreeKind::Ident(_)) {
            return Err("unsupported primitive argument expression".into());
        }
        let argument_local = self
            .parameters
            .iter()
            .find(|p| p.symbol() == *symbol)
            .ok_or_else(|| "primitive argument is not a caller formal".to_owned())?;
        let (load, compact) = match argument_local.ty() {
            JvmType::Int | JvmType::Boolean => (0x15, 0x1a),
            JvmType::Long => (0x16, 0x1e),
            JvmType::Float => (0x17, 0x22),
            JvmType::Double => (0x18, 0x26),
            JvmType::Reference(_) => return Err("sibling argument is not primitive".into()),
        };
        if argument_local.ty() != *expected {
            return Err(
                "primitive argument category differs from the exact target parameter".into(),
            );
        }
        let slot = argument_local.slot();
        if slot <= 3 {
            take_factory_call_opcode(self.code, pc, compact + slot as u8, "primitive formal load")?;
        } else {
            take_factory_call_opcode(self.code, pc, load, "primitive formal load")?;
            if self.code.get(*pc).copied().map(u16::from) != Some(slot) {
                return Err("primitive argument loads a different formal slot".into());
            }
            *pc += 1;
        }
        Ok(u16::from(expected.slot_width()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn int_call_arguments_limits_reject_before_tree_lookup_or_mutation() {
        let mut store = SemanticStore::new();
        let definitions = Definitions::bootstrap(&mut store);
        let Type::TypeRef {
            target: dotty_core::TypeRefTarget::Symbol(class),
            ..
        } = store.types.get(definitions.int)
        else {
            panic!()
        };
        let class = *class;
        let before = store.checkpoint();
        let pool = ConstantPool::from_entries(vec![]);
        let mut arena = AstArena::<Typed>::new();
        let tree = arena.alloc(dotty_core::ast::Tree {
            kind: TreeKind::Literal(dotty_core::ast::Literal {
                value: dotty_core::types::Constant::Int(0),
            }),
            position: None,
            ty: definitions.int,
        });
        let ast = AstArena::new();
        for (remaining, depth) in [(0, 0), (1, dotty_jvm::JVM_EXPRESSION_DEPTH_LIMIT + 1)] {
            let mut audit = ArgumentAudit {
                pool: &pool,
                code: &[],
                store: &store,
                definitions: &definitions,
                ast: &ast,
                fields: &[],
                class,
                internal_name: "unused",
                parameters: &[],
                remaining,
            };
            let mut pc = 0;
            assert_eq!(
                audit.take(tree, &JvmType::Int, &mut pc, depth),
                Err("primitive argument expression exceeds the JVM audit limits".into())
            );
            assert_eq!(pc, 0);
            assert_eq!(before, store.checkpoint());
        }
    }
}
