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
    // The local layout contains only this/formals in this bounded call shape.
    // Match selectors reserve their primitive width after evaluating their selector, release
    // it after all bodies, and retain the high-water mark across sibling arms.
    pub next_local: u16,
    pub max_locals: u16,
}

impl ArgumentAudit<'_> {
    // The caller charged the root pattern. Charge each descendant before
    // following it, and flatten only authenticated primitive literals in source order.
    fn collect_literal_alternatives(
        &mut self,
        pattern: TreeId<Typed>,
        family: dotty_core::TypeId,
        depth: usize,
        values: &mut Vec<dotty_core::Constant>,
    ) -> Result<(), String> {
        if depth > dotty_jvm::JVM_EXPRESSION_DEPTH_LIMIT {
            return Err("match argument alternative exceeds the JVM depth limit".into());
        }
        let node = self.ast.try_get(pattern).ok_or("stale match alternative")?;
        match &node.kind {
            TreeKind::Literal(literal)
                if ((family == self.definitions.boolean
                    && matches!(literal.value, dotty_core::Constant::Boolean(_)))
                    || (family == self.definitions.int
                        && matches!(literal.value, dotty_core::Constant::Int(_)))
                    || (family == self.definitions.long
                        && matches!(literal.value, dotty_core::Constant::Long(_)))
                    || (family == self.definitions.float
                        && matches!(literal.value, dotty_core::Constant::FloatBits(bits) if f32::from_bits(bits).is_finite()))
                    || (family == self.definitions.double
                        && matches!(literal.value, dotty_core::Constant::DoubleBits(bits) if f64::from_bits(bits).is_finite())))
                    && matches!(self.store.types.try_get(node.ty), Some(Type::Constant(value)) if *value == literal.value) =>
            {
                values.push(literal.value.clone());
            }
            TreeKind::Alternative(alternative)
                if node.ty == family
                    && !alternative.alternatives.is_empty()
                    && alternative.alternatives.len() <= self.remaining =>
            {
                for &child in &alternative.alternatives {
                    if self.remaining == 0 {
                        return Err("match alternative exceeds the JVM node budget".into());
                    }
                    self.remaining -= 1;
                    self.collect_literal_alternatives(child, family, depth + 1, values)?;
                }
            }
            _ => {
                return Err(
                    "match argument has an invalid or oversized primitive alternative".into(),
                );
            }
        }
        Ok(())
    }

    // The case root is already charged. Authenticate both genuine typed-pattern
    // children before accepting the proved irrefutable family; never treat an
    // expression ascription or a binder as a typed wildcard.
    fn typed_wildcard_family(
        &mut self,
        pattern: TreeId<Typed>,
        depth: usize,
    ) -> Result<JvmType, String> {
        if depth + 1 > dotty_jvm::JVM_EXPRESSION_DEPTH_LIMIT || self.remaining < 2 {
            return Err("typed wildcard exceeds the JVM audit limits".into());
        }
        self.remaining -= 2;
        let node = self.ast.try_get(pattern).ok_or("stale typed wildcard")?;
        let TreeKind::Typed(typed) = &node.kind else {
            return Err("fallback is not typed".into());
        };
        let family = [
            (self.definitions.int, JvmType::Int),
            (self.definitions.boolean, JvmType::Boolean),
            (self.definitions.long, JvmType::Long),
            (self.definitions.float, JvmType::Float),
            (self.definitions.double, JvmType::Double),
        ]
        .into_iter()
        .find(|(ty, _)| *ty == node.ty)
        .map(|(_, family)| family)
        .ok_or("typed wildcard is not a canonical primitive")?;
        let tpt = self
            .ast
            .try_get(typed.tpt)
            .ok_or("stale fallback type tree")?;
        let wildcard = self
            .ast
            .try_get(typed.expr)
            .ok_or("stale fallback wildcard")?;
        if tpt.ty != node.ty
            || !matches!(tpt.kind, TreeKind::TypeTree(_))
            || wildcard.ty != node.ty
            || !matches!(&wildcard.kind,TreeKind::Ident(ident) if !ident.backquoted && ident.name.is_term()
                && self.store.names.try_resolve(ident.name.text())==Some("_"))
        {
            return Err("typed wildcard differs from its canonical primitive wildcard".into());
        }
        Ok(family)
    }

    fn take_case_body(
        &mut self,
        body: TreeId<Typed>,
        expected: &JvmType,
        pc: &mut usize,
        depth: usize,
    ) -> Result<u16, String> {
        if let Some(TreeKind::Block(block)) = self.ast.try_get(body).map(|n| &n.kind) {
            if !block.stats.is_empty()
                || depth > dotty_jvm::JVM_EXPRESSION_DEPTH_LIMIT
                || self.remaining == 0
            {
                return Err("unsupported or oversized match argument body".into());
            }
            self.remaining -= 1;
            return self.take(block.expr, expected, pc, depth + 1);
        }
        self.take(body, expected, pc, depth)
    }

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
        if let TreeKind::Block(block) = &node.kind {
            if self.remaining == 0 || depth == dotty_jvm::JVM_EXPRESSION_DEPTH_LIMIT {
                return Err("primitive argument expression exceeds the JVM audit limits".into());
            }
            let result = self.ast.try_get(block.expr).ok_or("stale block result")?;
            if !block.stats.is_empty() || node.ty != result.ty {
                return Err(
                    "primitive argument block has statements or a different result type".into(),
                );
            }
            // This genuine empty block adds no instructions or temporary slots.
            // The child authenticates its category and complete code sequence.
            return self.take(block.expr, expected, pc, depth + 1);
        }
        if let TreeKind::Match(matched) = &node.kind {
            let count = matched.cases.len();
            // Bound allocation before following externally supplied case IDs.
            if count == 0 || count > self.remaining / 2 {
                return Err("match argument has an unsupported or oversized case list".into());
            }
            let mut cases = Vec::with_capacity(count);
            for &case in &matched.cases {
                if self.remaining < 2 {
                    return Err("match argument exceeds the JVM audit limits".into());
                }
                self.remaining -= 2;
                let Some(TreeKind::CaseDef(case)) = self.ast.try_get(case).map(|n| &n.kind) else {
                    return Err("match argument has no canonical case".into());
                };
                let pattern = self
                    .ast
                    .try_get(case.pattern)
                    .ok_or("stale match argument pattern")?;
                let mut wildcard_family = None;
                let values = match &pattern.kind {
                    TreeKind::Literal(literal) => {
                        if !matches!(
                            literal.value,
                            dotty_core::Constant::Boolean(_)
                                | dotty_core::Constant::Int(_)
                                | dotty_core::Constant::Long(_)
                                | dotty_core::Constant::FloatBits(_)
                                | dotty_core::Constant::DoubleBits(_)
                        ) {
                            return Err("match argument has a non-numeric/Boolean pattern".into());
                        }
                        if matches!(literal.value, dotty_core::Constant::FloatBits(bits) if !f32::from_bits(bits).is_finite())
                            || matches!(literal.value, dotty_core::Constant::DoubleBits(bits) if !f64::from_bits(bits).is_finite())
                        {
                            return Err("match argument has a non-finite floating pattern".into());
                        }
                        vec![literal.value.clone()]
                    }
                    TreeKind::Alternative(_)
                        if cases.len() + 1 < count || pattern.ty == self.definitions.boolean =>
                    {
                        let mut values = Vec::new();
                        if ![
                            self.definitions.boolean,
                            self.definitions.int,
                            self.definitions.long,
                            self.definitions.float,
                            self.definitions.double,
                        ]
                        .contains(&pattern.ty)
                        {
                            return Err("match alternative is not a primitive family".into());
                        }
                        self.collect_literal_alternatives(
                            case.pattern,
                            pattern.ty,
                            depth + 2,
                            &mut values,
                        )?;
                        values
                    }
                    TreeKind::Typed(_)
                        if (cases.len() + 1 == count && case.guard.is_none())
                            || (cases.len() + 1 < count && case.guard.is_some()) =>
                    {
                        wildcard_family =
                            Some(self.typed_wildcard_family(case.pattern, depth + 2)?);
                        Vec::new()
                    }
                    TreeKind::Ident(ident)
                        if (cases.len() + 1 == count || case.guard.is_some())
                            && !ident.backquoted
                            && ident.name.is_term()
                            && self.store.names.try_resolve(ident.name.text()) == Some("_") =>
                    {
                        // The canonical wildcard's type authenticates the selector
                        // family even when no literal or typed pattern precedes it.
                        wildcard_family =
                            Some(match primitive_descriptor(self.definitions, pattern.ty) {
                                Some("I") => JvmType::Int,
                                Some("Z") => JvmType::Boolean,
                                Some("J") => JvmType::Long,
                                Some("F") => JvmType::Float,
                                Some("D") => JvmType::Double,
                                _ => {
                                    return Err(
                                        "match wildcard is not a canonical primitive".into()
                                    );
                                }
                            });
                        Vec::new()
                    }
                    _ => return Err("match argument has an unsupported pattern".into()),
                };
                if case.guard.is_some() && cases.len() + 1 == count {
                    return Err("match argument has a guarded final case".into());
                }
                cases.push((values, case.body, case.guard, wildcard_family));
            }
            let selector_type = if let Some(family) = cases[0].3 {
                family
            } else {
                match cases[0]
                    .0
                    .first()
                    .ok_or("match prefix is not a literal or wildcard")?
                {
                    dotty_core::Constant::Int(_) => JvmType::Int,
                    dotty_core::Constant::Boolean(_) => JvmType::Boolean,
                    dotty_core::Constant::Long(_) => JvmType::Long,
                    dotty_core::Constant::FloatBits(_) => JvmType::Float,
                    dotty_core::Constant::DoubleBits(_) => JvmType::Double,
                    _ => return Err("match argument has an unsupported literal family".into()),
                }
            };
            for (ordinal, (values, _, guard, family)) in cases.iter().enumerate() {
                if family.is_some_and(|family| family != selector_type)
                    || (ordinal + 1 < count
                        && values.is_empty()
                        && (family.is_none() || guard.is_none()))
                    || values.iter().any(|value| {
                        !matches!(
                            (selector_type, value),
                            (JvmType::Int, dotty_core::Constant::Int(_))
                                | (JvmType::Boolean, dotty_core::Constant::Boolean(_))
                                | (JvmType::Long, dotty_core::Constant::Long(_))
                                | (JvmType::Float, dotty_core::Constant::FloatBits(_))
                                | (JvmType::Double, dotty_core::Constant::DoubleBits(_))
                        )
                    })
                {
                    return Err("match argument differs from its canonical primitive family or guarded wildcard prefix".into());
                }
            }
            // A guarded literal promises no coverage. Only the established
            // exhaustive Boolean closing case may omit a final wildcard.
            if !cases[count - 1].0.is_empty() {
                let coverage = cases
                    .iter()
                    .filter(|(_, _, guard, _)| guard.is_none())
                    .flat_map(|(values, _, _, _)| values)
                    .fold(0, |bits, value| match value {
                        dotty_core::Constant::Boolean(false) => bits | 1,
                        dotty_core::Constant::Boolean(true) => bits | 2,
                        _ => bits,
                    });
                if selector_type != JvmType::Boolean || coverage != 3 {
                    return Err("match argument requires an unguarded exhaustive final case".into());
                }
            }
            if count == 1 && cases[0].3.is_none() && selector_type != JvmType::Boolean {
                return Err("single-case match argument requires a typed wildcard or exhaustive Boolean alternatives".into());
            }
            let selector = self.take(matched.selector, &selector_type, pc, depth + 1)?;
            let slot = self.next_local;
            let comparison = match selector_type {
                JvmType::Long => Some(0x94),
                JvmType::Float => Some(0x95),
                JvmType::Double => Some(0x97),
                _ => None,
            };
            self.next_local = slot
                .checked_add(u16::from(selector_type.slot_width()))
                .ok_or("match argument local overflow")?;
            let (store, compact_store, load, compact_load) = match selector_type {
                JvmType::Long => (0x37, 0x3f, 0x16, 0x1e),
                JvmType::Float => (0x38, 0x43, 0x17, 0x22),
                JvmType::Double => (0x39, 0x47, 0x18, 0x26),
                _ => (0x36, 0x3b, 0x15, 0x1a),
            };
            self.max_locals = self.max_locals.max(self.next_local);
            if slot <= 3 {
                take_factory_call_opcode(
                    self.code,
                    pc,
                    compact_store + slot as u8,
                    "match selector store",
                )?;
            } else {
                take_factory_call_opcode(self.code, pc, store, "match selector store")?;
                take_factory_call_opcode(
                    self.code,
                    pc,
                    u8::try_from(slot).map_err(|_| "match selector slot exceeds bounded layout")?,
                    "match selector slot",
                )?;
            }
            let mut peak = selector;
            let mut join = None;
            for (patterns, body, guard, _) in &cases[..count - 1] {
                if !patterns.is_empty() {
                    peak = peak.max(2 * u16::from(selector_type.slot_width()));
                }
                let mut hit = None;
                let mut next = None;
                for (ordinal, pattern) in patterns.iter().enumerate() {
                    if slot <= 3 {
                        take_factory_call_opcode(
                            self.code,
                            pc,
                            compact_load + slot as u8,
                            "match selector load",
                        )?;
                    } else {
                        take_factory_call_opcode(self.code, pc, load, "match selector load")?;
                        take_factory_call_opcode(
                            self.code,
                            pc,
                            u8::try_from(slot)
                                .map_err(|_| "match selector slot exceeds bounded layout")?,
                            "match selector slot",
                        )?;
                    }
                    literal_call_argument::take_literal(self.pool, self.code, pc, pattern)?;
                    if let Some(opcode) = comparison {
                        take_factory_call_opcode(
                            self.code,
                            pc,
                            opcode,
                            "numeric match comparison",
                        )?;
                    }
                    let branch_pc = *pc;
                    let last = ordinal + 1 == patterns.len();
                    take_factory_call_opcode(
                        self.code,
                        pc,
                        match (comparison.is_some(), last) {
                            (true, true) => 0x9a,
                            (true, false) => 0x99,
                            (false, true) => 0xa0,
                            (false, false) => 0x9f,
                        },
                        "match alternative comparison",
                    )?;
                    let target = take_factory_branch_target(self.code, pc, branch_pc)?;
                    if last {
                        next = Some(target);
                    } else {
                        if hit.is_some_and(|hit| hit != target) {
                            return Err(
                                "match alternatives differ from the shared hit target".into()
                            );
                        }
                        hit = Some(target);
                    }
                }
                if hit.is_some_and(|hit| hit != *pc) {
                    return Err("match alternative hit skips the canonical guard/body".into());
                }
                if let Some(guard) = guard {
                    peak = peak.max(self.take(*guard, &JvmType::Boolean, pc, depth + 2)?);
                    let guard_pc = *pc;
                    take_factory_call_opcode(self.code, pc, 0x99, "match guard ifeq")?;
                    let guard_next = take_factory_branch_target(self.code, pc, guard_pc)?;
                    if next.is_some_and(|target| target != guard_next) {
                        return Err("match guard differs from canonical next-case target".into());
                    }
                    next = Some(guard_next);
                }
                let next = next.ok_or("match prefix has no literal test or guard")?;
                peak = peak.max(self.take_case_body(*body, expected, pc, depth + 2)?);
                let goto_pc = *pc;
                take_factory_call_opcode(self.code, pc, 0xa7, "match result goto")?;
                let target = take_factory_branch_target(self.code, pc, goto_pc)?;
                if join.is_some_and(|join| join != target) {
                    return Err("match cases differ from canonical result join".into());
                }
                join = Some(target);
                if next != *pc {
                    return Err("match next case differs from canonical target".into());
                }
            }
            peak = peak.max(self.take_case_body(cases[count - 1].1, expected, pc, depth + 2)?);
            if count > 1 && join != Some(*pc) {
                return Err("match join differs from canonical target".into());
            }
            self.next_local = slot;
            return Ok(peak);
        }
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
                next_local: 1,
                max_locals: 1,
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

    #[test]
    fn match_argument_audit_reuses_selector_slot_between_operands() {
        use dotty_core::ast::{CaseDef, Literal, Match, Tree};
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
        let mut ast = AstArena::<Typed>::new();
        let mut literal = |value: dotty_core::Constant| {
            let ty = store.types.alloc(Type::Constant(value.clone()));
            ast.alloc(Tree {
                kind: TreeKind::Literal(Literal { value }),
                position: None,
                ty,
            })
        };
        let selector = literal(dotty_core::Constant::Boolean(true));
        let first = literal(dotty_core::Constant::Int(0));
        let last = literal(dotty_core::Constant::Int(1));
        let false_pattern = literal(dotty_core::Constant::Boolean(false));
        let cases = [(selector, first), (false_pattern, last)].map(|(pattern, body)| {
            let ty = ast.get(body).ty;
            ast.alloc(Tree {
                kind: TreeKind::CaseDef(CaseDef {
                    pattern,
                    guard: None,
                    body,
                }),
                position: None,
                ty,
            })
        });
        let matched = ast.alloc(Tree {
            kind: TreeKind::Match(Match {
                selector,
                cases: cases.to_vec(),
            }),
            position: None,
            ty: definitions.int,
        });
        let pool = ConstantPool::from_entries(vec![]);
        let code = [0x04, 0x3e, 0x1d, 0x04, 0xa0, 0, 7, 0x03, 0xa7, 0, 4, 0x04].repeat(2);
        let mut audit = ArgumentAudit {
            pool: &pool,
            code: &code,
            store: &store,
            definitions: &definitions,
            ast: &ast,
            fields: &[],
            class,
            internal_name: "unused",
            parameters: &[],
            remaining: dotty_jvm::JVM_EXPRESSION_NODE_BUDGET,
            next_local: 3,
            max_locals: 3,
        };
        let mut pc = 0;
        for expected_pc in [12, 24] {
            assert_eq!(audit.take(matched, &JvmType::Int, &mut pc, 0), Ok(2));
            assert_eq!(pc, expected_pc);
            assert_eq!(audit.next_local, 3);
            assert_eq!(audit.max_locals, 4);
        }
    }
    #[test]
    fn long_match_argument_audit_reuses_two_slot_temporary_with_compact_loads() {
        use dotty_core::ast::{CaseDef, Ident, Literal, Match, Tree};
        use dotty_core::names::{Name, Namespace};
        let mut store = SemanticStore::new();
        let definitions = Definitions::bootstrap(&mut store);
        let Type::TypeRef {
            target: TypeRefTarget::Symbol(class),
            ..
        } = store.types.get(definitions.int)
        else {
            panic!()
        };
        let class = *class;
        let mut ast = AstArena::<Typed>::new();
        let (selector, pattern, first, last) = {
            let mut literal = |value: dotty_core::Constant| {
                let ty = store.types.alloc(Type::Constant(value.clone()));
                ast.alloc(Tree {
                    kind: TreeKind::Literal(Literal { value }),
                    position: None,
                    ty,
                })
            };
            (
                literal(dotty_core::Constant::Long(0)),
                literal(dotty_core::Constant::Long(1)),
                literal(dotty_core::Constant::Int(1)),
                literal(dotty_core::Constant::Int(0)),
            )
        };
        let wildcard = ast.alloc(Tree {
            kind: TreeKind::Ident(Ident {
                name: Name::new(store.names.intern("_"), Namespace::Term),
                backquoted: false,
            }),
            position: None,
            ty: definitions.long,
        });
        let cases = [(pattern, first), (wildcard, last)].map(|(pattern, body)| {
            let ty = ast.get(body).ty;
            ast.alloc(Tree {
                kind: TreeKind::CaseDef(CaseDef {
                    pattern,
                    guard: None,
                    body,
                }),
                position: None,
                ty,
            })
        });
        let matched = ast.alloc(Tree {
            kind: TreeKind::Match(Match {
                selector,
                cases: cases.to_vec(),
            }),
            position: None,
            ty: definitions.int,
        });
        let pool = ConstantPool::from_entries(vec![]);
        let code = [
            0x09, 0x40, 0x1f, 0x0a, 0x94, 0x9a, 0, 7, 0x04, 0xa7, 0, 4, 0x03,
        ]
        .repeat(2);
        let before = store.checkpoint();
        let mut audit = ArgumentAudit {
            pool: &pool,
            code: &code,
            store: &store,
            definitions: &definitions,
            ast: &ast,
            fields: &[],
            class,
            internal_name: "unused",
            parameters: &[],
            remaining: dotty_jvm::JVM_EXPRESSION_NODE_BUDGET,
            next_local: 1,
            max_locals: 1,
        };
        let mut pc = 0;
        for expected_pc in [13, 26] {
            assert_eq!(audit.take(matched, &JvmType::Int, &mut pc, 0), Ok(4));
            assert_eq!(pc, expected_pc);
            assert_eq!(audit.next_local, 1);
            assert_eq!(audit.max_locals, 3);
        }
        assert_eq!(before, store.checkpoint());
    }
    #[test]
    fn floating_match_argument_audit_reuses_compact_one_and_two_slot_temporaries() {
        use dotty_core::ast::{CaseDef, Ident, Literal, Match, Tree};
        use dotty_core::names::{Name, Namespace};
        for single in [true, false] {
            let mut store = SemanticStore::new();
            let definitions = Definitions::bootstrap(&mut store);
            let Type::TypeRef {
                target: TypeRefTarget::Symbol(class),
                ..
            } = store.types.get(definitions.int)
            else {
                panic!()
            };
            let class = *class;
            let mut ast = AstArena::<Typed>::new();
            let (selector, pattern, first, last) = {
                let mut literal = |value: dotty_core::Constant| {
                    let ty = store.types.alloc(Type::Constant(value.clone()));
                    ast.alloc(Tree {
                        kind: TreeKind::Literal(Literal { value }),
                        position: None,
                        ty,
                    })
                };
                (
                    literal(if single {
                        dotty_core::Constant::FloatBits(0)
                    } else {
                        dotty_core::Constant::DoubleBits(0)
                    }),
                    literal(if single {
                        dotty_core::Constant::FloatBits(1.0f32.to_bits())
                    } else {
                        dotty_core::Constant::DoubleBits(1.0f64.to_bits())
                    }),
                    literal(dotty_core::Constant::Int(1)),
                    literal(dotty_core::Constant::Int(0)),
                )
            };
            let wildcard = ast.alloc(Tree {
                kind: TreeKind::Ident(Ident {
                    name: Name::new(store.names.intern("_"), Namespace::Term),
                    backquoted: false,
                }),
                position: None,
                ty: if single {
                    definitions.float
                } else {
                    definitions.double
                },
            });
            let cases = [(pattern, first), (wildcard, last)].map(|(pattern, body)| {
                let ty = ast.get(body).ty;
                ast.alloc(Tree {
                    kind: TreeKind::CaseDef(CaseDef {
                        pattern,
                        guard: None,
                        body,
                    }),
                    position: None,
                    ty,
                })
            });
            let matched = ast.alloc(Tree {
                kind: TreeKind::Match(Match {
                    selector,
                    cases: cases.to_vec(),
                }),
                position: None,
                ty: definitions.int,
            });
            let pool = ConstantPool::from_entries(vec![]);
            let code = [
                if single { 0x0b } else { 0x0e },
                if single { 0x44 } else { 0x48 },
                if single { 0x23 } else { 0x27 },
                if single { 0x0c } else { 0x0f },
                if single { 0x95 } else { 0x97 },
                0x9a,
                0,
                7,
                0x04,
                0xa7,
                0,
                4,
                0x03,
            ]
            .repeat(2);
            let before = store.checkpoint();
            let mut audit = ArgumentAudit {
                pool: &pool,
                code: &code,
                store: &store,
                definitions: &definitions,
                ast: &ast,
                fields: &[],
                class,
                internal_name: "unused",
                parameters: &[],
                remaining: dotty_jvm::JVM_EXPRESSION_NODE_BUDGET,
                next_local: 1,
                max_locals: 1,
            };
            let mut pc = 0;
            for expected_pc in [13, 26] {
                assert_eq!(
                    audit.take(matched, &JvmType::Int, &mut pc, 0),
                    Ok(if single { 2 } else { 4 })
                );
                assert_eq!(pc, expected_pc);
                assert_eq!(audit.next_local, 1);
                assert_eq!(audit.max_locals, if single { 2 } else { 3 });
            }
            assert_eq!(before, store.checkpoint());
        }
    }
    #[test]
    fn typed_fallback_children_authenticate_family_and_charge_limits_before_lookup() {
        use dotty_core::ast::{Ident, Tree, TypeTree, TypedExpr};
        use dotty_core::names::{Name, Namespace};
        let mut store = SemanticStore::new();
        let definitions = Definitions::bootstrap(&mut store);
        let Type::TypeRef {
            target: TypeRefTarget::Symbol(class),
            ..
        } = store.types.get(definitions.int)
        else {
            panic!()
        };
        let class = *class;
        let name = Name::new(store.names.intern("_"), Namespace::Term);
        let mut ast = AstArena::<Typed>::new();
        let mut patterns = Vec::new();
        for (ty, expected) in [
            (definitions.int, JvmType::Int),
            (definitions.boolean, JvmType::Boolean),
            (definitions.long, JvmType::Long),
            (definitions.float, JvmType::Float),
            (definitions.double, JvmType::Double),
        ] {
            let expr = ast.alloc(Tree {
                kind: TreeKind::Ident(Ident {
                    name,
                    backquoted: false,
                }),
                position: None,
                ty,
            });
            let tpt = ast.alloc(Tree {
                kind: TreeKind::TypeTree(TypeTree),
                position: None,
                ty,
            });
            let pattern = ast.alloc(Tree {
                kind: TreeKind::Typed(TypedExpr { expr, tpt }),
                position: None,
                ty,
            });
            patterns.push((pattern, expected));
        }
        let pool = ConstantPool::from_entries(vec![]);
        let before = store.checkpoint();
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
            remaining: 2,
            next_local: 1,
            max_locals: 1,
        };
        for (pattern, expected) in patterns {
            audit.remaining = 2;
            assert_eq!(audit.typed_wildcard_family(pattern, 0), Ok(expected));
            assert_eq!(audit.remaining, 0);
        }
        let empty = AstArena::<Typed>::new();
        audit.ast = &empty;
        let missing = ast.iter().next().unwrap().0;
        for (remaining, depth) in [(1, 0), (2, dotty_jvm::JVM_EXPRESSION_DEPTH_LIMIT)] {
            audit.remaining = remaining;
            assert_eq!(
                audit.typed_wildcard_family(missing, depth),
                Err("typed wildcard exceeds the JVM audit limits".into())
            );
            assert_eq!(audit.remaining, remaining);
        }
        assert_eq!(audit.next_local, 1);
        assert_eq!(audit.max_locals, 1);
        assert_eq!(before, store.checkpoint());
    }
    #[test]
    fn guarded_typed_prefix_audit_uses_no_literal_comparison_and_reuses_slots() {
        irrefutable_pattern_audit(false, false);
    }

    #[test]
    fn guarded_plain_wildcard_audit_uses_no_comparison_and_reuses_slots() {
        irrefutable_pattern_audit(true, false);
    }

    #[test]
    fn single_plain_wildcard_audit_preserves_selector_stack_peak_and_reuses_slots() {
        irrefutable_pattern_audit(true, true);
    }

    fn irrefutable_pattern_audit(plain: bool, single: bool) {
        use dotty_core::ast::{CaseDef, Ident, Literal, Match, Tree, TypeTree, TypedExpr};
        use dotty_core::names::{Name, Namespace};
        for (constant, kind, selector_opcode, store_opcode, width) in [
            (dotty_core::Constant::Int(0), JvmType::Int, 0x03, 0x3c, 1),
            (
                dotty_core::Constant::Boolean(false),
                JvmType::Boolean,
                0x03,
                0x3c,
                1,
            ),
            (dotty_core::Constant::Long(0), JvmType::Long, 0x09, 0x40, 2),
            (
                dotty_core::Constant::FloatBits(0),
                JvmType::Float,
                0x0b,
                0x44,
                1,
            ),
            (
                dotty_core::Constant::DoubleBits(0),
                JvmType::Double,
                0x0e,
                0x48,
                2,
            ),
        ] {
            let mut store = SemanticStore::new();
            let definitions = Definitions::bootstrap(&mut store);
            let Type::TypeRef {
                target: TypeRefTarget::Symbol(class),
                ..
            } = store.types.get(definitions.int)
            else {
                panic!()
            };
            let class = *class;
            let family = match kind {
                JvmType::Int => definitions.int,
                JvmType::Boolean => definitions.boolean,
                JvmType::Long => definitions.long,
                JvmType::Float => definitions.float,
                JvmType::Double => definitions.double,
                _ => unreachable!(),
            };
            let name = Name::new(store.names.intern("_"), Namespace::Term);
            let mut ast = AstArena::<Typed>::new();
            let (selector, guard, first, last) = {
                let mut literal = |value: dotty_core::Constant| {
                    let ty = store.types.alloc(Type::Constant(value.clone()));
                    ast.alloc(Tree {
                        kind: TreeKind::Literal(Literal { value }),
                        position: None,
                        ty,
                    })
                };
                (
                    literal(constant),
                    literal(dotty_core::Constant::Boolean(false)),
                    literal(dotty_core::Constant::Int(1)),
                    literal(dotty_core::Constant::Int(0)),
                )
            };
            let wildcard = ast.alloc(Tree {
                kind: TreeKind::Ident(Ident {
                    name,
                    backquoted: false,
                }),
                position: None,
                ty: family,
            });
            let tpt = ast.alloc(Tree {
                kind: TreeKind::TypeTree(TypeTree),
                position: None,
                ty: family,
            });
            let pattern = if plain {
                wildcard
            } else {
                ast.alloc(Tree {
                    kind: TreeKind::Typed(TypedExpr {
                        expr: wildcard,
                        tpt,
                    }),
                    position: None,
                    ty: family,
                })
            };
            let fallback = ast.alloc(Tree {
                kind: TreeKind::Ident(Ident {
                    name,
                    backquoted: false,
                }),
                position: None,
                ty: family,
            });
            let cases = if single {
                vec![(pattern, None, last)]
            } else {
                vec![(pattern, Some(guard), first), (fallback, None, last)]
            }
            .into_iter()
            .map(|(pattern, guard, body)| {
                ast.alloc(Tree {
                    kind: TreeKind::CaseDef(CaseDef {
                        pattern,
                        guard,
                        body,
                    }),
                    position: None,
                    ty: definitions.int,
                })
            })
            .collect();
            let matched = ast.alloc(Tree {
                kind: TreeKind::Match(Match { selector, cases }),
                position: None,
                ty: definitions.int,
            });
            let pool = ConstantPool::from_entries(vec![]);
            let code = if single {
                vec![selector_opcode, store_opcode, 0x03]
            } else {
                vec![
                    selector_opcode,
                    store_opcode,
                    0x03,
                    0x99,
                    0,
                    7,
                    0x04,
                    0xa7,
                    0,
                    4,
                    0x03,
                ]
            };
            let step = code.len();
            let code = code.repeat(2);
            let before = store.checkpoint();
            let mut audit = ArgumentAudit {
                pool: &pool,
                code: &code,
                store: &store,
                definitions: &definitions,
                ast: &ast,
                fields: &[],
                class,
                internal_name: "unused",
                parameters: &[],
                remaining: dotty_jvm::JVM_EXPRESSION_NODE_BUDGET,
                next_local: 1,
                max_locals: 1,
            };
            let mut pc = 0;
            for expected in [step, 2 * step] {
                assert_eq!(audit.take(matched, &JvmType::Int, &mut pc, 0), Ok(width));
                assert_eq!(pc, expected);
                assert_eq!(audit.next_local, 1);
                assert_eq!(audit.max_locals, 1 + width);
            }
            assert_eq!(before, store.checkpoint());
        }
    }
    #[test]
    fn boolean_alternative_collection_preserves_order_duplicates_and_bounds() {
        use dotty_core::ast::{Alternative, Literal, Tree};
        let mut store = SemanticStore::new();
        let definitions = Definitions::bootstrap(&mut store);
        let Type::TypeRef {
            target: TypeRefTarget::Symbol(class),
            ..
        } = store.types.get(definitions.int)
        else {
            panic!()
        };
        let class = *class;
        let mut ast = AstArena::<Typed>::new();
        let leaves = [false, true].map(|value| {
            let value = dotty_core::Constant::Boolean(value);
            let ty = store.types.alloc(Type::Constant(value.clone()));
            ast.alloc(Tree {
                kind: TreeKind::Literal(Literal { value }),
                position: None,
                ty,
            })
        });
        let nested = ast.alloc(Tree {
            kind: TreeKind::Alternative(Alternative {
                alternatives: leaves.to_vec(),
            }),
            position: None,
            ty: definitions.boolean,
        });
        let pattern = ast.alloc(Tree {
            kind: TreeKind::Alternative(Alternative {
                alternatives: vec![nested, leaves[1]],
            }),
            position: None,
            ty: definitions.boolean,
        });
        let before = store.checkpoint();
        let pool = ConstantPool::from_entries(vec![]);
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
            remaining: 4,
            next_local: 1,
            max_locals: 1,
        };
        let mut values = Vec::new();
        assert_eq!(
            audit.collect_literal_alternatives(pattern, definitions.boolean, 0, &mut values),
            Ok(())
        );
        assert_eq!(
            values,
            vec![
                dotty_core::Constant::Boolean(false),
                dotty_core::Constant::Boolean(true),
                dotty_core::Constant::Boolean(true)
            ]
        );
        assert_eq!(audit.remaining, 0);
        audit.remaining = 0;
        assert_eq!(
            audit.collect_literal_alternatives(pattern, definitions.boolean, 0, &mut Vec::new()),
            Err("match argument has an invalid or oversized primitive alternative".into())
        );
        audit.remaining = 4;
        assert_eq!(
            audit.collect_literal_alternatives(
                pattern,
                definitions.boolean,
                dotty_jvm::JVM_EXPRESSION_DEPTH_LIMIT,
                &mut Vec::new()
            ),
            Err("match argument alternative exceeds the JVM depth limit".into())
        );
        assert_eq!(before, store.checkpoint());
    }
    #[test]
    fn empty_blocks_preserve_peaks_and_slots_and_reject_malformed_wrappers_before_code() {
        use dotty_core::ast::{Block, Literal, Tree};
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
        let pool = ConstantPool::from_entries(vec![]);
        for (value, expected, opcode) in [
            (dotty_core::Constant::Int(0), JvmType::Int, 0x03),
            (dotty_core::Constant::Boolean(false), JvmType::Boolean, 0x03),
            (dotty_core::Constant::Long(0), JvmType::Long, 0x09),
            (dotty_core::Constant::FloatBits(0), JvmType::Float, 0x0b),
            (dotty_core::Constant::DoubleBits(0), JvmType::Double, 0x0e),
        ] {
            let ty = store.types.alloc(Type::Constant(value.clone()));
            let before = store.checkpoint();
            let mut original = AstArena::<Typed>::new();
            let leaf = original.alloc(Tree {
                kind: TreeKind::Literal(Literal { value }),
                position: None,
                ty,
            });
            let inner = original.alloc(Tree {
                kind: TreeKind::Block(Block {
                    stats: vec![],
                    expr: leaf,
                }),
                position: None,
                ty,
            });
            let root = original.alloc(Tree {
                kind: TreeKind::Block(Block {
                    stats: vec![],
                    expr: inner,
                }),
                position: None,
                ty,
            });
            let stale = original.alloc(original.get(leaf).clone());
            for mutation in 0..5 {
                let mut ast = AstArena::<Typed>::new();
                for (_, node) in original.iter().take(3) {
                    ast.alloc(node.clone());
                }
                if mutation == 2 {
                    ast.get_mut(root).ty = definitions.unit;
                } else if mutation != 0 {
                    let TreeKind::Block(b) = &mut ast.get_mut(root).kind else {
                        panic!()
                    };
                    match mutation {
                        1 => b.stats.push(leaf),
                        3 => b.expr = root,
                        4 => b.expr = stale,
                        _ => unreachable!(),
                    };
                }
                let code = [opcode, opcode];
                let mut audit = ArgumentAudit {
                    pool: &pool,
                    code: &code,
                    store: &store,
                    definitions: &definitions,
                    ast: &ast,
                    fields: &[],
                    class,
                    internal_name: "unused",
                    parameters: &[],
                    remaining: 128,
                    next_local: 7,
                    max_locals: 7,
                };
                let mut pc = 0;
                if mutation == 0 {
                    for end in [1, 2] {
                        assert_eq!(
                            audit.take(root, &expected, &mut pc, 0),
                            Ok(u16::from(expected.slot_width()))
                        );
                        assert_eq!(pc, end);
                    }
                } else {
                    let error = audit.take(root, &expected, &mut pc, 0).unwrap_err();
                    assert_eq!(
                        error,
                        match mutation {
                            1 | 2 =>
                                "primitive argument block has statements or a different result type",
                            3 => "primitive argument expression exceeds the JVM audit limits",
                            4 => "stale block result",
                            _ => unreachable!(),
                        }
                    );
                    assert_eq!(pc, 0);
                }
                assert_eq!((audit.next_local, audit.max_locals), (7, 7));
                assert_eq!(before, store.checkpoint());
            }
        }
    }
}
