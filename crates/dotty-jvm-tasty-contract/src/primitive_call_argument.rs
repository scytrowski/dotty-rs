use super::*;
use dotty_classfile::constant_pool::ConstantPool;
use dotty_jvm::{JvmParameterLocal, JvmType};

// A streaming audit of the already validated, straight-line operand tree.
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
            let opcode = if *expected == JvmType::Boolean {
                let operators = self
                    .definitions
                    .boolean_primitive_operator_ids()
                    .ok_or("missing canonical Boolean operators")?;
                [
                    (operators.eager_and, 0x7e),
                    (operators.eager_or, 0x80),
                    (operators.xor, 0x82),
                ]
                .into_iter()
                .find_map(|(symbol, opcode)| (symbol == *target).then_some(opcode))
                .ok_or("argument is not canonical eager Boolean logic")?
            } else {
                let operators = self
                    .definitions
                    .int_primitive_operator_symbols(self.store)
                    .ok_or("missing canonical Int operators")?;
                [
                    (operators.plus, 0x60),
                    (operators.minus, 0x64),
                    (operators.multiply, 0x68),
                    (operators.divide, 0x6c),
                    (operators.remainder, 0x70),
                ]
                .into_iter()
                .find_map(|(symbol, opcode)| (symbol == *target).then_some(opcode))
                .ok_or("argument is not canonical Int arithmetic")?
            };
            let left = self.take(select.qualifier, expected, pc, depth + 1)?;
            let right = self.take(call.args[0], expected, pc, depth + 1)?;
            take_factory_call_opcode(self.code, pc, opcode, "primitive argument operator")?;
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
