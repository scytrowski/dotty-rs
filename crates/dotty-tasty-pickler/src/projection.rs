//! Canonical semantics to owned wire names and fresh labelled type fragments.

use std::collections::{HashMap, HashSet};

use dotty_core::*;
use dotty_tasty::tasty::*;

use crate::{
    Builtin, DistinctReferenceMethodSignature, LimitKind, PickleError, ReferenceError,
    ValidatedClassStatePlan, ValidatedPicklePlan, ValidatedSameBatchReferenceField,
};

mod contextual_closure;
mod contextual_default;
mod primitive_operator;

/// Budgets for semantic projection; type and expression recursion have hard
/// ceilings of 256 for stack safety.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProjectionLimits {
    /// Maximum recursive type depth accepted by validation.
    pub max_type_depth: usize,
    /// Maximum owner-chain depth accepted by validation.
    pub max_owner_depth: usize,
    /// Maximum recursive expression depth accepted by validation.
    pub max_expression_depth: usize,
    /// Maximum number of items processed by the bounded operation.
    pub max_items: usize,
    /// Maximum number of names permitted in the output name table.
    pub max_names: usize,
    /// Maximum byte length accepted for a name.
    pub max_name_bytes: usize,
    /// Limits applied by the structural AST builder.
    pub wire: AstBuildLimits,
}

impl Default for ProjectionLimits {
    fn default() -> Self {
        Self {
            max_type_depth: 256,
            max_owner_depth: 256,
            max_expression_depth: 256,
            max_items: 1_000_000,
            max_names: 100_000,
            max_name_bytes: 4096,
            wire: AstBuildLimits::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum NameKey {
    Utf8(String),
    DefaultGetter(NameRef, u32),
    Qualified(NameRef, NameRef),
    SignedEmpty(NameRef, NameRef),
    SignedMany(NameRef, NameRef, Vec<i32>),
}

/// Owned wire result only; no semantic records are copied and no file is assembled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectedFragment {
    /// Owned TASTy name table whose references are used by the projected AST.
    pub names: NameTable,
    /// Owned syntax arena or structural AST produced by the operation.
    pub ast: BuiltAst,
}

/// Projection of only a method's formal and result signature roots.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectedMethodSignature {
    /// Projected structural fragment retained for encoding.
    pub fragment: ProjectedFragment,
    /// Address of the first formal, retained for the one-formal projection API.
    pub parameter_address: u32,
    /// Addresses of all projected formals in source/signature order.
    pub parameter_addresses: Vec<u32>,
    /// Byte address in the TASTy AST section for this node or reference.
    pub result_address: u32,
}

/// One compilation session's canonical identity maps and deterministic wire builder.
///
/// Calls establish emission order; hash maps are lookup-only. Local declarations
/// are reserved before references and bound once by the downstream tree producer.
/// Each returned label must occur exactly once among finish roots/child fields.
/// Repeated TypeIds produce backward SHAREDtype nodes, so callers must preserve
/// projection order. On any mutating-call error the context is poisoned; discard
/// it and start again. No partial result or semantic mutation is exposed.
pub struct EncodingContext<'a> {
    store: &'a SemanticStore,
    definitions: &'a Definitions,
    source_index: &'a SourceSemanticIndex,
    source: SourceId,
    limits: ProjectionLimits,
    remaining: usize,
    failed: bool,
    names: NameTableBuilder,
    name_refs: HashMap<NameKey, NameRef>,
    wire: AstBuilder,
    declarations: HashMap<SymbolId, AstLabel>,
    planned_calls: HashMap<SymbolId, crate::PlannedCallBinding>,
    local_receiver_unit_calls: HashMap<SymbolId, crate::LocalReceiverUnitCallBinding>,
    local_receiver_unit_call_pairs: HashMap<SymbolId, [crate::LocalReceiverUnitCallBinding; 2]>,
    mutable_counter_assignments: HashMap<SymbolId, crate::MutableCounterReferenceAssignmentBinding>,
    conditional_mutable_assignments:
        HashMap<SymbolId, crate::ConditionalMutableReferenceAssignmentBinding>,
    local_values_by_typed_declaration: HashMap<TreeId<Typed>, SymbolId>,
    local_value_symbols: HashSet<SymbolId>,
    proof_local_symbols: HashSet<SymbolId>,
    local_reference_targets: HashMap<(SymbolId, Option<TypeId>), AstLabel>,
    conditional_selection_ifs: HashMap<(SymbolId, TreeId<Typed>), [SymbolId; 2]>,
    external: HashMap<SymbolId, (NameRef, NameRef)>,
    same_source_external: HashSet<SymbolId>,
    types: HashMap<TypeId, AstLabel>,
    type_order: Vec<(TypeId, AstLabel)>,
    active: HashSet<TypeId>,
}

fn construction(error: AstBuildError) -> PickleError {
    PickleError::Construction {
        cause: Box::new(error),
    }
}
fn encoding(error: impl Into<TastyFileError>) -> PickleError {
    PickleError::Encoding {
        cause: Box::new(error.into()),
    }
}
fn reference(symbol: SymbolId, reason: ReferenceError) -> PickleError {
    PickleError::Reference { symbol, reason }
}

impl<'a> EncodingContext<'a> {
    pub(crate) fn definitions(&self) -> &'a Definitions {
        self.definitions
    }

    pub(crate) fn planned_call(&self, caller: SymbolId) -> Option<crate::PlannedCallBinding> {
        self.planned_calls.get(&caller).copied()
    }

    pub(crate) fn local_receiver_unit_call(
        &self,
        caller: SymbolId,
    ) -> Option<crate::LocalReceiverUnitCallBinding> {
        self.local_receiver_unit_calls.get(&caller).copied()
    }

    pub(crate) fn local_receiver_unit_call_pair(
        &self,
        caller: SymbolId,
    ) -> Option<[crate::LocalReceiverUnitCallBinding; 2]> {
        self.local_receiver_unit_call_pairs.get(&caller).copied()
    }

    pub(crate) fn register_local_receiver_unit_call(
        &mut self,
        caller: SymbolId,
        binding: crate::LocalReceiverUnitCallBinding,
    ) -> Result<(), PickleError> {
        self.run(|context| {
            if context.symbol(caller)?.kind != SymbolKind::Method
                || context
                    .local_receiver_unit_calls
                    .insert(caller, binding)
                    .is_some()
            {
                return Err(reference(caller, ReferenceError::Metadata));
            }
            Ok(())
        })
    }

    pub(crate) fn register_local_receiver_unit_call_pair(
        &mut self,
        caller: SymbolId,
        bindings: [crate::LocalReceiverUnitCallBinding; 2],
    ) -> Result<(), PickleError> {
        self.run(|context| {
            if context.symbol(caller)?.kind != SymbolKind::Method
                || context
                    .local_receiver_unit_call_pairs
                    .insert(caller, bindings)
                    .is_some()
            {
                return Err(reference(caller, ReferenceError::Metadata));
            }
            Ok(())
        })
    }

    pub(crate) fn register_mutable_counter_assignment(
        &mut self,
        method: SymbolId,
        binding: crate::MutableCounterReferenceAssignmentBinding,
    ) -> Result<(), PickleError> {
        self.run(|context| {
            if binding.method != method || binding.source_id != context.source {
                return Err(reference(binding.local, ReferenceError::Metadata));
            }
            if context
                .mutable_counter_assignments
                .insert(method, binding)
                .is_some()
            {
                return Err(reference(binding.local, ReferenceError::Metadata));
            }
            Ok(())
        })
    }

    pub(crate) fn mutable_counter_assignment(
        &self,
        method: SymbolId,
        typed_assignment: TreeId<Typed>,
    ) -> Option<crate::MutableCounterReferenceAssignmentBinding> {
        self.mutable_counter_assignments
            .get(&method)
            .copied()
            .filter(|binding| binding.typed_assignment == typed_assignment)
    }

    pub(crate) fn register_conditional_mutable_assignment(
        &mut self,
        method: SymbolId,
        binding: crate::ConditionalMutableReferenceAssignmentBinding,
    ) -> Result<(), PickleError> {
        self.run(|context| {
            if binding.method != method || binding.source_id != context.source {
                return Err(reference(binding.local, ReferenceError::Metadata));
            }
            if context
                .conditional_mutable_assignments
                .insert(method, binding)
                .is_some()
            {
                return Err(reference(binding.local, ReferenceError::Metadata));
            }
            Ok(())
        })
    }

    pub(crate) fn conditional_mutable_assignment(
        &self,
        method: SymbolId,
        typed_assignment: TreeId<Typed>,
    ) -> Option<(crate::ConditionalMutableReferenceAssignmentBinding, usize)> {
        self.conditional_mutable_assignments
            .get(&method)
            .copied()
            .and_then(|binding| {
                binding
                    .typed_assignments
                    .iter()
                    .position(|&assignment| assignment == typed_assignment)
                    .map(|index| (binding, index))
            })
    }

    pub(crate) fn register_planned_call(
        &mut self,
        caller: SymbolId,
        binding: crate::PlannedCallBinding,
    ) -> Result<(), PickleError> {
        self.run(|context| {
            let caller_record = context.symbol(caller)?;
            let owner = caller_record
                .owner
                .ok_or(reference(caller, ReferenceError::Owner))?;
            let helper_record = context.symbol(binding.method)?;
            if caller_record.kind != SymbolKind::Method
                || owner != binding.owner
                || helper_record.kind != SymbolKind::Method
                || helper_record.owner != Some(binding.owner)
                || context.planned_calls.contains_key(&caller)
            {
                return Err(reference(caller, ReferenceError::Metadata));
            }
            context.planned_calls.insert(caller, binding);
            Ok(())
        })
    }

    /// Standalone entry point. IDs, index and Definitions must come from these
    /// borrowed arenas in one session. Each supplied symbol/type is checked.
    pub fn new(
        store: &'a SemanticStore,
        definitions: &'a Definitions,
        source_index: &'a SourceSemanticIndex,
        source: SourceId,
        limits: ProjectionLimits,
    ) -> Result<Self, PickleError> {
        let mut context = Self {
            store,
            definitions,
            source_index,
            source,
            limits,
            remaining: limits.max_items,
            failed: false,
            names: NameTableBuilder::new(),
            name_refs: HashMap::new(),
            wire: AstBuilder::new(limits.wire),
            declarations: HashMap::new(),
            planned_calls: HashMap::new(),
            local_receiver_unit_calls: HashMap::new(),
            local_receiver_unit_call_pairs: HashMap::new(),
            mutable_counter_assignments: HashMap::new(),
            conditional_mutable_assignments: HashMap::new(),
            local_values_by_typed_declaration: HashMap::new(),
            local_value_symbols: HashSet::new(),
            proof_local_symbols: HashSet::new(),
            local_reference_targets: HashMap::new(),
            conditional_selection_ifs: HashMap::new(),
            external: HashMap::new(),
            same_source_external: HashSet::new(),
            types: HashMap::new(),
            type_order: Vec::new(),
            active: HashSet::new(),
        };
        if !matches!(context.ty(definitions.no_prefix)?, Type::NoPrefix) {
            return Err(PickleError::MalformedType {
                ty: definitions.no_prefix,
                role: crate::TypeRole::NoPrefix,
            });
        }
        for builtin in [
            Builtin::Int,
            Builtin::Boolean,
            Builtin::Unit,
            Builtin::Object,
        ] {
            context.builtin(builtin)?;
        }
        Ok(context)
    }
    /// Seeds declaration reservations from the already validated source plan.
    pub fn for_plan(
        plan: &ValidatedPicklePlan<'_, 'a>,
        limits: ProjectionLimits,
    ) -> Result<Self, PickleError> {
        Self::for_plan_with_local_values(plan, limits, true)
    }

    pub(crate) fn for_plan_with_local_values(
        plan: &ValidatedPicklePlan<'_, 'a>,
        limits: ProjectionLimits,
        include_local_values: bool,
    ) -> Result<Self, PickleError> {
        let p = plan.plan();
        let mut context = Self::new(p.store, p.definitions, p.source_index, p.source.id, limits)?;
        context.reserve_declaration(p.class)?;
        context.reserve_declaration(p.constructor.symbol)?;
        let constructor_tree = p.source_ast.try_get(p.constructor.source_tree).ok_or(
            PickleError::InvalidSourceTree {
                tree: p.constructor.source_tree,
            },
        )?;
        let dotty_core::ast::TreeKind::DefDef(constructor_definition) = &constructor_tree.kind
        else {
            return Err(PickleError::SourceShape {
                tree: p.constructor.source_tree,
                expected: crate::SourceRole::Constructor,
            });
        };
        for (source_clause, symbols) in constructor_definition
            .value_param_clauses
            .iter()
            .zip(&p.constructor.parameter_clauses)
        {
            for (&tree, &parameter) in source_clause.iter().zip(symbols) {
                let template_parameter = p
                    .source_index
                    .symbol_at(p.source.id, tree)
                    .ok_or(PickleError::SourceDefinition { symbol: parameter })?;
                context.reserve_template_parameter(
                    template_parameter,
                    p.class,
                    p.source.id,
                    tree,
                )?;
                context.reserve_primary_constructor_parameter(
                    parameter,
                    p.constructor.symbol,
                    p.source.id,
                    tree,
                )?;
            }
        }
        for method in p.methods {
            context.reserve_declaration(method.symbol)?;
            for parameter in method.parameter_clauses.iter().flatten() {
                context.reserve_declaration(*parameter)?;
            }
            if let Some(selection) = p
                .typed_bindings
                .conditional_local_reference_selection(p.source.id, method.symbol)
            {
                context.register_conditional_local_reference_selection(method.symbol, selection)?;
            }
            if let Some(assignment) = p
                .typed_bindings
                .mutable_counter_reference_assignment(p.source.id, method.symbol)
            {
                context.register_mutable_counter_assignment(method.symbol, assignment)?;
            }
            if let Some(assignment) = p
                .typed_bindings
                .conditional_mutable_reference_assignment(p.source.id, method.symbol)
            {
                context.register_conditional_mutable_assignment(method.symbol, assignment)?;
            }
        }
        let mut registered_classes = Vec::new();
        for method in p.methods {
            let signature_type = context.complete(method.symbol)?;
            let (parameters, result) = match context.ty(signature_type)? {
                Type::Method(signature) => (
                    signature
                        .params
                        .iter()
                        .map(|parameter| parameter.ty)
                        .collect::<Vec<_>>(),
                    signature.result,
                ),
                _ => (Vec::new(), signature_type),
            };
            for ty in parameters.into_iter().chain(std::iter::once(result)) {
                let Some(Type::TypeRef {
                    target: TypeRefTarget::Symbol(class),
                    ..
                }) = context.store.types.try_get(ty)
                else {
                    continue;
                };
                let class = *class;
                if class == p.class
                    || !p.typed_bindings.planned_class_symbols().contains(&class)
                    || registered_classes.contains(&class)
                {
                    continue;
                }
                let Some(SourceDefinition::Canonical { source, tree }) =
                    p.source_index.definition_of(class)
                else {
                    return Err(PickleError::SourceDefinition { symbol: class });
                };
                if source != p.source.id {
                    return Err(PickleError::SourceDefinition { symbol: class });
                }
                context.register_planned_source_class(
                    class,
                    tree,
                    p.typed_bindings.planned_class_symbols(),
                )?;
                registered_classes.push(class);
            }
        }
        for local in p.local_values {
            let Some(Type::TypeRef {
                target: TypeRefTarget::Symbol(class),
                ..
            }) = context.store.types.try_get(context.complete(local.symbol)?)
            else {
                continue;
            };
            let class = *class;
            if class == p.class
                || !p.typed_bindings.planned_class_symbols().contains(&class)
                || registered_classes.contains(&class)
            {
                continue;
            }
            let Some(SourceDefinition::Canonical { source, tree }) =
                p.source_index.definition_of(class)
            else {
                return Err(PickleError::SourceDefinition { symbol: class });
            };
            if source != p.source.id {
                return Err(PickleError::SourceDefinition { symbol: class });
            }
            context.register_planned_source_class(
                class,
                tree,
                p.typed_bindings.planned_class_symbols(),
            )?;
            registered_classes.push(class);
        }
        if include_local_values {
            for local in p.local_values {
                let owner = context
                    .symbol(local.symbol)?
                    .owner
                    .ok_or(reference(local.symbol, ReferenceError::Owner))?;
                context.reserve_local_value(local.symbol, owner, local.scope)?;
                context.local_value_symbols.insert(local.symbol);
                if context
                    .local_values_by_typed_declaration
                    .insert(local.typed_declaration, local.symbol)
                    .is_some()
                {
                    return Err(PickleError::DuplicateDeclaration {
                        symbol: local.symbol,
                    });
                }
            }
        }
        Ok(context)
    }

    pub(crate) fn reserve_local_value(
        &mut self,
        symbol: SymbolId,
        method: SymbolId,
        scope_id: ScopeId,
    ) -> Result<AstLabel, PickleError> {
        self.run(|context| {
            context.charge(1)?;
            let record = context.symbol(symbol)?;
            if record.kind != SymbolKind::Local
                || record.origin != SymbolOrigin::Source(context.source)
                || record.owner != Some(method)
                || record.visibility != Visibility::Public
                || !(record.flags.is_empty() || record.flags == SymbolFlags::MUTABLE)
                || !record.annotations.is_empty()
            {
                return Err(reference(symbol, ReferenceError::Metadata));
            }
            context.namespace(symbol, false)?;
            context.text(record.name.text())?;
            context.complete(symbol)?;
            if !context.store.scopes.contains(scope_id) {
                return Err(PickleError::InvalidScope { scope: scope_id });
            }
            let scope = context.store.scopes.get(scope_id);
            if scope.owner != Some(method) || scope.lookup_all(&record.name) != [symbol] {
                return Err(reference(symbol, ReferenceError::Owner));
            }
            if context.declarations.contains_key(&symbol) {
                return Err(PickleError::DuplicateDeclaration { symbol });
            }
            let label = context.wire.reserve().map_err(construction)?;
            context.declarations.insert(symbol, label);
            Ok(label)
        })
    }

    pub(crate) fn local_value_symbol(&self, typed_declaration: TreeId<Typed>) -> Option<SymbolId> {
        self.local_values_by_typed_declaration
            .get(&typed_declaration)
            .copied()
    }

    pub(crate) fn reserve_local_binding(
        &mut self,
        binding: crate::LocalValueBinding,
    ) -> Result<(), PickleError> {
        let owner = self
            .symbol(binding.symbol)?
            .owner
            .ok_or(reference(binding.symbol, ReferenceError::Owner))?;
        self.reserve_local_value(binding.symbol, owner, binding.scope)?;
        self.local_value_symbols.insert(binding.symbol);
        if self
            .local_values_by_typed_declaration
            .insert(binding.typed_declaration, binding.symbol)
            .is_some()
        {
            return Err(PickleError::DuplicateDeclaration {
                symbol: binding.symbol,
            });
        }
        Ok(())
    }

    /// Reserve a local whose identity was validated through the explicit
    /// SourceTyper/proof binding port. The ordinary local path continues to
    /// require a SourceSemanticIndex declaration.
    pub(crate) fn reserve_fragment_local_binding(
        &mut self,
        binding: crate::LocalValueBinding,
    ) -> Result<(), PickleError> {
        self.run(|context| {
            context.charge(1)?;
            let record = context.symbol(binding.symbol)?;
            let owner = record
                .owner
                .ok_or(reference(binding.symbol, ReferenceError::Owner))?;
            if record.kind != SymbolKind::Local
                || record.origin != SymbolOrigin::Source(context.source)
                || record.visibility != Visibility::Public
                || !record.annotations.is_empty()
                || !context.store.scopes.contains(binding.scope)
                || context.store.scopes.get(binding.scope).owner != Some(owner)
            {
                return Err(reference(binding.symbol, ReferenceError::Metadata));
            }
            if context.declarations.contains_key(&binding.symbol)
                || context
                    .local_values_by_typed_declaration
                    .contains_key(&binding.typed_declaration)
            {
                return Err(PickleError::DuplicateDeclaration {
                    symbol: binding.symbol,
                });
            }
            let label = context.wire.reserve().map_err(construction)?;
            context.declarations.insert(binding.symbol, label);
            context.local_value_symbols.insert(binding.symbol);
            context.proof_local_symbols.insert(binding.symbol);
            context
                .local_values_by_typed_declaration
                .insert(binding.typed_declaration, binding.symbol);
            Ok(())
        })
    }
    fn run<T>(
        &mut self,
        operation: impl FnOnce(&mut Self) -> Result<T, PickleError>,
    ) -> Result<T, PickleError> {
        if self.failed {
            return Err(PickleError::ProjectionAborted);
        }
        let result = operation(self);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    fn charge(&mut self, count: usize) -> Result<(), PickleError> {
        self.remaining = self
            .remaining
            .checked_sub(count)
            .ok_or(PickleError::LimitExceeded {
                kind: LimitKind::Items,
                limit: self.limits.max_items,
            })?;
        Ok(())
    }
    fn text(&self, name: NameId) -> Result<&'a str, PickleError> {
        let text = self
            .store
            .names
            .try_resolve(name)
            .ok_or(PickleError::InvalidName { name })?;
        if text.len() > self.limits.max_name_bytes {
            return Err(PickleError::LimitExceeded {
                kind: LimitKind::NameBytes,
                limit: self.limits.max_name_bytes,
            });
        }
        if text.is_empty() || text.contains(['.', '/', '\\', '\0']) {
            return Err(PickleError::Unsupported {
                feature: crate::UnsupportedFeature::Name,
                symbol: None,
            });
        }
        Ok(text)
    }
    fn symbol(&self, symbol: SymbolId) -> Result<&'a Symbol, PickleError> {
        if !self.store.symbols.contains(symbol) {
            return Err(PickleError::InvalidSymbol { symbol });
        }
        let found = self.store.symbols.get(symbol);
        self.store
            .names
            .try_resolve(found.name.text())
            .ok_or(PickleError::InvalidName {
                name: found.name.text(),
            })?;
        Ok(found)
    }
    fn ty(&self, ty: TypeId) -> Result<&'a Type, PickleError> {
        let value = self.store.types.try_get(ty).ok_or_else(|| {
            if self.store.types.contains(ty) {
                PickleError::IncompleteType { ty }
            } else {
                PickleError::InvalidType { ty }
            }
        })?;
        if matches!(value, Type::NoType | Type::Error(_)) {
            return Err(PickleError::IncompleteType { ty });
        }
        Ok(value)
    }
    fn complete(&self, symbol: SymbolId) -> Result<TypeId, PickleError> {
        let info = self.symbol(symbol)?.info;
        let SymbolInfo::Complete(ty) = info else {
            return Err(PickleError::IncompleteSymbol { symbol, info });
        };
        self.ty(ty)?;
        Ok(ty)
    }
    fn class_scope(&self, symbol: SymbolId) -> Result<ScopeId, PickleError> {
        let ty = self.complete(symbol)?;
        let Type::ClassInfo(info) = self.ty(ty)? else {
            return Err(PickleError::MalformedType {
                ty,
                role: crate::TypeRole::ClassInfo,
            });
        };
        if info.class != symbol || info.prefix != self.definitions.no_prefix {
            return Err(PickleError::MalformedType {
                ty,
                role: crate::TypeRole::ClassInfo,
            });
        }
        if !self.store.scopes.contains(info.declarations) {
            return Err(PickleError::InvalidScope {
                scope: info.declarations,
            });
        }
        if self.store.scopes.get(info.declarations).owner != Some(symbol) {
            return Err(reference(symbol, ReferenceError::Owner));
        }
        Ok(info.declarations)
    }
    fn builtin(&mut self, builtin: Builtin) -> Result<SymbolId, PickleError> {
        self.charge(1)?;
        let (ty, expected) = match builtin {
            Builtin::Int => (self.definitions.int, "Int"),
            Builtin::Long => (self.definitions.long, "Long"),
            Builtin::Float => (self.definitions.float, "Float"),
            Builtin::Double => (self.definitions.double, "Double"),
            Builtin::Boolean => (self.definitions.boolean, "Boolean"),
            Builtin::Unit => (self.definitions.unit, "Unit"),
            Builtin::Object => (self.definitions.object_type, "Object"),
        };
        let Type::TypeRef {
            prefix,
            target: TypeRefTarget::Symbol(symbol),
        } = self.ty(ty)?
        else {
            return Err(PickleError::BuiltinIdentity { builtin, ty });
        };
        let s = self.symbol(*symbol)?;
        if *prefix != self.definitions.no_prefix
            || s.origin != SymbolOrigin::Builtin
            || s.owner.is_some()
            || s.kind != SymbolKind::Class
            || !s.name.is_type()
            || self.text(s.name.text())? != expected
            || s.visibility != Visibility::Public
            || !s.flags.is_empty()
            || !s.annotations.is_empty()
            || (builtin == Builtin::Object && *symbol != self.definitions.object_class)
        {
            return Err(PickleError::BuiltinIdentity { builtin, ty });
        }
        Ok(*symbol)
    }
    fn intern(&mut self, key: NameKey) -> Result<NameRef, PickleError> {
        self.charge(1)?;
        if let Some(&reference) = self.name_refs.get(&key) {
            return Ok(reference);
        }
        if self.names.len() >= self.limits.max_names {
            return Err(PickleError::LimitExceeded {
                kind: LimitKind::Names,
                limit: self.limits.max_names,
            });
        }
        let raw = match &key {
            NameKey::DefaultGetter(underlying, index) => RawName::DefaultGetter {
                underlying: *underlying,
                index: *index,
            },
            NameKey::Utf8(text) => RawName::Utf8(text.clone()),
            NameKey::Qualified(prefix, selector) => RawName::Qualified {
                prefix: *prefix,
                selector: *selector,
            },
            NameKey::SignedEmpty(original, result_signature) => RawName::Signed {
                original: *original,
                result_signature: *result_signature,
                parameter_signatures: vec![],
            },
            NameKey::SignedMany(original, result_signature, parameters) => RawName::Signed {
                original: *original,
                result_signature: *result_signature,
                parameter_signatures: parameters.clone(),
            },
        };
        let reference = self.names.intern(raw).map_err(encoding)?;
        self.name_refs.insert(key, reference);
        Ok(reference)
    }
    fn utf8(&mut self, text: &str) -> Result<NameRef, PickleError> {
        if text.len() > self.limits.max_name_bytes {
            return Err(PickleError::LimitExceeded {
                kind: LimitKind::NameBytes,
                limit: self.limits.max_name_bytes,
            });
        }
        self.intern(NameKey::Utf8(text.to_owned()))
    }
    /// Interns ordinary names; term/type namespaces share bytes as in NameBuffer.
    /// Namespace is retained by reference tags, never by inventing new spelling.
    pub fn intern_name(&mut self, name: Name) -> Result<NameRef, PickleError> {
        self.run(|c| c.utf8(c.text(name.text())?))
    }
    /// Bounded wire metadata, which is not an ordinary semantic identifier.
    pub(crate) fn intern_wire_text(&mut self, text: &str) -> Result<NameRef, PickleError> {
        self.run(|c| c.utf8(text))
    }
    fn package_name(&mut self, package: SymbolId) -> Result<NameRef, PickleError> {
        let mut path = vec![];
        let mut seen = HashSet::new();
        let mut at = Some(package);
        while let Some(id) = at {
            self.charge(1)?;
            if path.len() >= self.limits.max_owner_depth {
                return Err(PickleError::LimitExceeded {
                    kind: LimitKind::OwnerDepth,
                    limit: self.limits.max_owner_depth,
                });
            }
            if !seen.insert(id) {
                return Err(PickleError::OwnerCycle { symbol: id });
            }
            let s = self.symbol(id)?;
            if s.kind != SymbolKind::Package || !s.name.is_term() {
                return Err(reference(id, ReferenceError::Owner));
            }
            let text =
                self.store
                    .names
                    .try_resolve(s.name.text())
                    .ok_or(PickleError::InvalidName {
                        name: s.name.text(),
                    })?;
            if s.owner.is_none() {
                if !text.is_empty() || path.is_empty() {
                    return Err(reference(id, ReferenceError::Owner));
                }
                break;
            }
            path.push(self.text(s.name.text())?);
            at = s.owner;
        }
        let mut path = path.into_iter().rev();
        let first = path
            .next()
            .ok_or(reference(package, ReferenceError::Owner))?;
        let mut name = self.utf8(first)?;
        for segment in path {
            let selector = self.utf8(segment)?;
            name = self.intern(NameKey::Qualified(name, selector))?;
        }
        Ok(name)
    }
    fn leaf(&mut self, tag: u8, value: TermValue) -> Result<AstLabel, PickleError> {
        let leaf = SimpleTerm::new(tag, value).map_err(encoding)?;
        self.wire.push(AstNode::Leaf(leaf)).map_err(construction)
    }
    fn package_inner(&mut self, package: SymbolId, is_type: bool) -> Result<AstLabel, PickleError> {
        let name = self.package_name(package)?;
        self.leaf(
            if is_type {
                TYPEREFPKG_TAG
            } else {
                TERMREFPKG_TAG
            },
            TermValue::NameRef(name),
        )
    }
    /// Projects a canonical package path as TERMREFpkg, in owner order.
    pub fn package_reference(&mut self, package: SymbolId) -> Result<AstLabel, PickleError> {
        self.run(|c| c.package_inner(package, false))
    }
    fn namespace(&self, symbol: SymbolId, is_type: bool) -> Result<(), PickleError> {
        let s = self.symbol(symbol)?;
        if s.name.is_type() != is_type {
            return Err(reference(symbol, ReferenceError::Namespace));
        }
        let valid = if is_type {
            matches!(s.kind, SymbolKind::Class | SymbolKind::TypeParameter)
        } else {
            matches!(
                s.kind,
                SymbolKind::Method
                    | SymbolKind::Constructor
                    | SymbolKind::Value
                    | SymbolKind::Field
                    | SymbolKind::Parameter
                    | SymbolKind::Local
            )
        };
        if !valid {
            return Err(reference(symbol, ReferenceError::Kind));
        }
        Ok(())
    }
    fn local(&mut self, symbol: SymbolId) -> Result<(), PickleError> {
        self.charge(1)?;
        let s = self.symbol(symbol)?;
        if s.origin != SymbolOrigin::Source(self.source) {
            return Err(reference(symbol, ReferenceError::NotLocal));
        }
        if !self.proof_local_symbols.contains(&symbol) {
            let Some(SourceDefinition::Canonical { source, tree }) =
                self.source_index.definition_of(symbol)
            else {
                return Err(PickleError::SourceDefinition { symbol });
            };
            if source != self.source || self.source_index.symbol_at(source, tree) != Some(symbol) {
                return Err(PickleError::SourceDefinition { symbol });
            }
        }
        self.namespace(symbol, s.name.is_type())?;
        self.text(s.name.text())?;
        let flags_are_supported = s.flags.is_empty()
            || (s.kind == SymbolKind::Parameter
                && matches!(s.flags, SymbolFlags::GIVEN | SymbolFlags::IMPLICIT))
            || (s.flags == SymbolFlags::MUTABLE && self.local_value_symbols.contains(&symbol));
        if s.visibility != Visibility::Public || !flags_are_supported || !s.annotations.is_empty() {
            return Err(reference(symbol, ReferenceError::Metadata));
        }
        self.complete(symbol)?;
        if s.kind == SymbolKind::Class
            && self.source_index.scope_of(symbol) != Some(self.class_scope(symbol)?)
        {
            return Err(reference(symbol, ReferenceError::Owner));
        }
        let direct_owner = s.owner.ok_or(reference(symbol, ReferenceError::Owner))?;
        let scope_id = self
            .source_index
            .scope_of(direct_owner)
            .ok_or(reference(symbol, ReferenceError::Owner))?;
        if !self.store.scopes.contains(scope_id) {
            return Err(PickleError::InvalidScope { scope: scope_id });
        }
        let scope = self.store.scopes.get(scope_id);
        if scope.owner != Some(direct_owner) {
            return Err(reference(symbol, ReferenceError::Owner));
        }
        if self.symbol(direct_owner)?.kind == SymbolKind::Class
            && self.class_scope(direct_owner)? != scope_id
        {
            return Err(reference(symbol, ReferenceError::Owner));
        }
        if scope.lookup_all(&s.name) != [symbol] {
            return Err(reference(symbol, ReferenceError::Ambiguous));
        }
        let mut seen = HashSet::from([symbol]);
        let mut owner = s.owner.ok_or(reference(symbol, ReferenceError::Owner))?;
        for _ in 0..self.limits.max_owner_depth {
            self.charge(1)?;
            if !seen.insert(owner) {
                return Err(PickleError::OwnerCycle { symbol: owner });
            }
            let parent = self.symbol(owner)?;
            if parent.kind == SymbolKind::Package {
                self.package_name(owner)?;
                return Ok(());
            }
            if parent.origin != SymbolOrigin::Source(self.source)
                || !matches!(
                    parent.kind,
                    SymbolKind::Class | SymbolKind::Method | SymbolKind::Constructor
                )
            {
                return Err(reference(symbol, ReferenceError::Owner));
            }
            owner = parent
                .owner
                .ok_or(reference(symbol, ReferenceError::Owner))?;
        }
        Err(PickleError::LimitExceeded {
            kind: LimitKind::OwnerDepth,
            limit: self.limits.max_owner_depth,
        })
    }
    /// Reserves the canonical declaration identity before any forward reference.
    pub fn reserve_declaration(&mut self, symbol: SymbolId) -> Result<AstLabel, PickleError> {
        self.run(|c| {
            c.local(symbol)?;
            if c.declarations.contains_key(&symbol) {
                return Err(PickleError::DuplicateDeclaration { symbol });
            }
            let label = c.wire.reserve().map_err(construction)?;
            c.declarations.insert(symbol, label);
            Ok(label)
        })
    }

    /// Reserves the private class-owned PARAM used by Scala's template header
    /// for a plain primary-constructor parameter. Its public constructor-owned
    /// derived identity is serialized separately inside `<init>`.
    pub(crate) fn reserve_template_parameter(
        &mut self,
        symbol: SymbolId,
        class: SymbolId,
        source: SourceId,
        tree: dotty_core::TreeId<dotty_core::Untyped>,
    ) -> Result<AstLabel, PickleError> {
        self.run(|context| {
            context.charge(1)?;
            let record = context.symbol(symbol)?;
            if context.source != source
                || context.source_index.symbol_at(source, tree) != Some(symbol)
                || record.kind != SymbolKind::Parameter
                || record.origin != SymbolOrigin::Source(source)
                || record.owner != Some(class)
                || record.visibility != Visibility::Private
                || !record.flags.is_empty()
                || !record.annotations.is_empty()
            {
                return Err(reference(symbol, ReferenceError::Metadata));
            }
            context.namespace(symbol, false)?;
            context.text(record.name.text())?;
            if context.declarations.contains_key(&symbol) {
                return Err(PickleError::DuplicateDeclaration { symbol });
            }
            let label = context.wire.reserve().map_err(construction)?;
            context.declarations.insert(symbol, label);
            Ok(label)
        })
    }

    /// Reserves the exact constructor-owned derived PARAM paired with one
    /// source parameter tree, without treating the template's class-owned
    /// identity as the constructor signature binder.
    pub(crate) fn reserve_primary_constructor_parameter(
        &mut self,
        symbol: SymbolId,
        constructor: SymbolId,
        source: SourceId,
        tree: dotty_core::TreeId<dotty_core::Untyped>,
    ) -> Result<AstLabel, PickleError> {
        self.reserve_derived(
            symbol,
            constructor,
            source,
            tree,
            SymbolKind::Parameter,
            SymbolFlags::EMPTY,
        )
    }
    fn reserve_derived(
        &mut self,
        symbol: SymbolId,
        owner: SymbolId,
        source: SourceId,
        tree: dotty_core::TreeId<dotty_core::Untyped>,
        kind: SymbolKind,
        flags: SymbolFlags,
    ) -> Result<AstLabel, PickleError> {
        self.run(|context| {
            context.charge(1)?;
            let record = context.symbol(symbol)?;
            if context.source != source
                || context.source_index.derived_symbol_at(owner, source, tree) != Some(symbol)
                || record.kind != kind
                || record.origin != SymbolOrigin::Source(source)
                || record.owner != Some(owner)
                || record.visibility != Visibility::Public
                || record.flags != flags
                || !record.annotations.is_empty()
            {
                return Err(reference(symbol, ReferenceError::Metadata));
            }
            context.namespace(symbol, false)?;
            context.text(record.name.text())?;
            context.complete(symbol)?;
            if context.declarations.contains_key(&symbol) {
                return Err(PickleError::DuplicateDeclaration { symbol });
            }
            let label = context.wire.reserve().map_err(construction)?;
            context.declarations.insert(symbol, label);
            Ok(label)
        })
    }

    /// Reserves the canonical class-owned private field identity after its
    /// source/member contract has been validated by `ClassStatePicklePlan`.
    pub fn reserve_class_field(
        &mut self,
        symbol: SymbolId,
        class: SymbolId,
        source_tree: dotty_core::TreeId<dotty_core::Untyped>,
    ) -> Result<AstLabel, PickleError> {
        self.run(|context| {
            context.charge(1)?;
            let record = context.symbol(symbol)?;
            if record.kind != SymbolKind::Field
                || record.origin != SymbolOrigin::Source(context.source)
                || record.owner != Some(class)
                || record.visibility != Visibility::Private
                || !(record.flags.is_empty() || record.flags == SymbolFlags::MUTABLE)
                || !record.annotations.is_empty()
                || context.source_index.symbol_at(context.source, source_tree) != Some(symbol)
            {
                return Err(reference(symbol, ReferenceError::Metadata));
            }
            context.namespace(symbol, false)?;
            context.text(record.name.text())?;
            context.complete(symbol)?;
            if context.declarations.contains_key(&symbol) {
                return Err(PickleError::DuplicateDeclaration { symbol });
            }
            let label = context.wire.reserve().map_err(construction)?;
            context.declarations.insert(symbol, label);
            Ok(label)
        })
    }
    /// Binds an existing declaration to a downstream-supplied wire node. This
    /// increment does not build definition trees. Its tag must match symbol kind.
    pub fn bind_declaration(&mut self, symbol: SymbolId, node: AstNode) -> Result<(), PickleError> {
        self.run(|c| {
            let label = *c
                .declarations
                .get(&symbol)
                .ok_or(reference(symbol, ReferenceError::NotRegistered))?;
            let tag = match c.symbol(symbol)?.kind {
                SymbolKind::Class => TYPEDEF_TAG,
                SymbolKind::TypeParameter => TYPEPARAM_TAG,
                SymbolKind::Method | SymbolKind::Constructor => DEFDEF_TAG,
                SymbolKind::Parameter => PARAM_TAG,
                _ => VALDEF_TAG,
            };
            if node.tag() != tag {
                return Err(reference(symbol, ReferenceError::DeclarationTag));
            }
            c.wire.bind(label, node).map_err(construction)
        })
    }
    pub(crate) fn bind_pattern_declaration(
        &mut self,
        symbol: SymbolId,
        node: AstNode,
    ) -> Result<AstLabel, PickleError> {
        self.run(|c| {
            if c.symbol(symbol)?.kind != SymbolKind::Local
                || node.tag() != dotty_tasty::tasty::BIND_TAG
                || !c.local_value_symbols.contains(&symbol)
            {
                return Err(reference(symbol, ReferenceError::DeclarationTag));
            }
            let label = *c
                .declarations
                .get(&symbol)
                .ok_or(reference(symbol, ReferenceError::NotRegistered))?;
            c.wire.bind(label, node).map_err(construction)?;
            Ok(label)
        })
    }

    /// Returns this context's reserved label for an exact canonical declaration.
    pub fn declaration_label(&self, symbol: SymbolId) -> Option<AstLabel> {
        self.declarations.get(&symbol).copied()
    }
    /// Adds a caller-supplied wire node (e.g. a later definition's body).
    /// Reference leaves/category-four operands use symbolic labels; payload
    /// grammar remains the downstream producer's responsibility.
    pub fn wire_node(&mut self, node: AstNode) -> Result<AstLabel, PickleError> {
        self.run(|c| {
            c.charge(1)?;
            c.wire.push(node).map_err(construction)
        })
    }
    fn local_inner(
        &mut self,
        symbol: SymbolId,
        prefix: Option<TypeId>,
        depth: usize,
    ) -> Result<AstLabel, PickleError> {
        self.charge(1)?;
        let label = *self
            .declarations
            .get(&symbol)
            .ok_or(reference(symbol, ReferenceError::NotRegistered))?;
        let is_type = self.symbol(symbol)?.name.is_type();
        self.namespace(symbol, is_type)?;
        if let Some(prefix) = prefix {
            self.check_prefix(symbol, prefix)?;
            let child = self.lower(prefix, depth + 1)?;
            self.wire
                .push(AstNode::NatAst {
                    tag: if is_type {
                        TYPEREFSYMBOL_TAG
                    } else {
                        TERMREFSYMBOL_TAG
                    },
                    value: AstOperand::Reference(label),
                    child,
                })
                .map_err(construction)
        } else {
            let reference = self
                .wire
                .push(AstNode::Reference {
                    tag: if is_type {
                        TYPEREFDIRECT_TAG
                    } else {
                        TERMREFDIRECT_TAG
                    },
                    target: label,
                })
                .map_err(construction)?;
            if !is_type {
                self.local_reference_targets
                    .entry((symbol, None))
                    .or_insert(reference);
            }
            Ok(reference)
        }
    }
    /// References a reserved local declaration, directly or with its checked prefix.
    pub fn local_reference(
        &mut self,
        symbol: SymbolId,
        prefix: Option<TypeId>,
    ) -> Result<AstLabel, PickleError> {
        self.run(|c| c.local_inner(symbol, prefix, 0))
    }

    /// Reuses the original source occurrence of one selected local reference.
    /// This is only used by a receipt-authenticated conditional initializer.
    pub(crate) fn shared_selected_local_reference(
        &mut self,
        symbol: SymbolId,
    ) -> Result<AstLabel, PickleError> {
        self.run(|context| {
            context.charge(1)?;
            let target = context
                .local_reference_targets
                .get(&(symbol, None))
                .copied()
                .ok_or(reference(symbol, ReferenceError::NotRegistered))?;
            context
                .wire
                .push(AstNode::Reference {
                    tag: SHAREDTYPE_TAG,
                    target,
                })
                .map_err(construction)
        })
    }

    pub(crate) fn conditional_selection_targets(
        &self,
        method: SymbolId,
        if_tree: TreeId<Typed>,
    ) -> Option<[SymbolId; 2]> {
        self.conditional_selection_ifs
            .get(&(method, if_tree))
            .copied()
    }

    pub(crate) fn register_conditional_local_reference_selection(
        &mut self,
        method: SymbolId,
        selection: crate::ConditionalLocalReferenceSelectionBinding,
    ) -> Result<(), PickleError> {
        if self
            .conditional_selection_ifs
            .insert((method, selection.typed_if), selection.targets)
            .is_some()
        {
            return Err(reference(method, ReferenceError::Metadata));
        }
        Ok(())
    }

    /// Lowers the frozen Scala 3.9 wire form for an unqualified same-class
    /// method selection using `QUALTHIS` and the canonical class declaration.
    pub fn same_class_method_select(
        &mut self,
        class: SymbolId,
        method: SymbolId,
    ) -> Result<AstLabel, PickleError> {
        self.run(|c| c.same_class_method_select_inner(class, method, false))
    }

    /// Lowers the same-class method selection with an explicit `this` receiver.
    pub fn same_class_method_select_on_this(
        &mut self,
        class: SymbolId,
        method: SymbolId,
    ) -> Result<AstLabel, PickleError> {
        self.run(|c| c.same_class_method_select_inner(class, method, true))
    }

    /// Lowers a class-field read to the Scala 3.9 name-bearing SELECT form.
    /// The canonical field label must already be reserved, but the wire tree
    /// intentionally selects by name from the current class receiver.
    pub(crate) fn same_class_field_select(
        &mut self,
        class: SymbolId,
        field: SymbolId,
        explicit_this: bool,
    ) -> Result<AstLabel, PickleError> {
        self.run(|context| {
            let class_label = *context
                .declarations
                .get(&class)
                .ok_or(reference(class, ReferenceError::NotRegistered))?;
            if !context.declarations.contains_key(&field) {
                return Err(reference(field, ReferenceError::NotRegistered));
            }
            let class_record = context.symbol(class)?;
            let field_record = context.symbol(field)?;
            if class_record.kind != SymbolKind::Class
                || field_record.kind != SymbolKind::Field
                || field_record.owner != Some(class)
                || field_record.origin != SymbolOrigin::Source(context.source)
                || field_record.visibility != Visibility::Private
                || !(field_record.flags.is_empty() || field_record.flags == SymbolFlags::MUTABLE)
                || !field_record.annotations.is_empty()
                || !field_record.name.is_term()
            {
                return Err(reference(field, ReferenceError::Metadata));
            }
            let SymbolInfo::Complete(field_type) = field_record.info else {
                return Err(PickleError::IncompleteSymbol {
                    symbol: field,
                    info: field_record.info,
                });
            };
            let primitive_field = [context.definitions.int, context.definitions.boolean, context.definitions.long, context.definitions.float, context.definitions.double].contains(&field_type);
            let same_package_reference_field = field_record.flags.is_empty()
                && matches!(
                    context.store.types.try_get(field_type),
                    Some(Type::TypeRef {
                        prefix,
                        target: TypeRefTarget::Symbol(target),
                    }) if *target != class
                        && context.store.symbols.contains(*target)
                        && {
                            let target_record = context.store.symbols.get(*target);
                            let package = class_record.owner;
                            target_record.kind == SymbolKind::Class
                                && target_record.origin == SymbolOrigin::Source(context.source)
                                && target_record.owner == package
                                && target_record.visibility == Visibility::Public
                                && target_record.flags.is_empty()
                                && target_record.annotations.is_empty()
                                && package.is_some_and(|package| matches!(
                                    context.store.types.try_get(*prefix),
                                    Some(Type::TypeRef {
                                        prefix: package_prefix,
                                        target: TypeRefTarget::Symbol(type_package),
                                    }) if *package_prefix == context.definitions.no_prefix
                                        && *type_package == package
                                ))
                                && matches!(
                                    context.source_index.definition_of(*target),
                                    Some(dotty_core::SourceDefinition::Canonical { source, tree })
                                        if source == context.source
                                            && context.source_index.symbol_at(source, tree) == Some(*target)
                                )
                        }
                );
            if !primitive_field && !same_package_reference_field {
                return Err(PickleError::UnsupportedTypeReference { ty: field_type });
            }
            let package = class_record
                .owner
                .ok_or(reference(class, ReferenceError::Owner))?;
            let package_ref = context.package_reference(package)?;
            let class_name = context.utf8(context.text(class_record.name.text())?)?;
            let type_ref = context
                .wire
                .push(AstNode::NatAst {
                    tag: TYPEREFSYMBOL_TAG,
                    value: AstOperand::Reference(class_label),
                    child: package_ref,
                })
                .map_err(construction)?;
            let receiver = if explicit_this {
                context
                    .wire
                    .push(AstNode::Ast {
                        tag: THIS_TAG,
                        child: type_ref,
                    })
                    .map_err(construction)?
            } else {
                let class_syntax = context
                    .wire
                    .push(AstNode::NatAst {
                        tag: IDENTTPT_TAG,
                        value: AstOperand::Nat(class_name),
                        child: type_ref,
                    })
                    .map_err(construction)?;
                context
                    .wire
                    .push(AstNode::Ast {
                        tag: QUALTHIS_TAG,
                        child: class_syntax,
                    })
                    .map_err(construction)?
            };
            let field_name = context.utf8(context.text(field_record.name.text())?)?;
            context
                .wire
                .push(AstNode::NatAst {
                    tag: SELECT_TAG,
                    value: AstOperand::Nat(field_name),
                    child: receiver,
                })
                .map_err(construction)
        })
    }

    /// Emits a checked reference to a class-owned template PARAM from a field
    /// initializer. Scala 3.9 encodes this as TERMREFsymbol(param, THIS(class)).
    pub(crate) fn class_template_parameter_reference(
        &mut self,
        class: SymbolId,
        parameter: SymbolId,
    ) -> Result<AstLabel, PickleError> {
        self.run(|context| {
            let class_label = *context
                .declarations
                .get(&class)
                .ok_or(reference(class, ReferenceError::NotRegistered))?;
            let parameter_label = *context
                .declarations
                .get(&parameter)
                .ok_or(reference(parameter, ReferenceError::NotRegistered))?;
            let class_record = context.symbol(class)?;
            let parameter_record = context.symbol(parameter)?;
            if class_record.kind != SymbolKind::Class
                || class_record.origin != SymbolOrigin::Source(context.source)
                || parameter_record.kind != SymbolKind::Parameter
                || parameter_record.owner != Some(class)
                || parameter_record.origin != SymbolOrigin::Source(context.source)
                || !parameter_record.name.is_term()
            {
                return Err(reference(parameter, ReferenceError::Metadata));
            }
            let package = class_record
                .owner
                .ok_or(reference(class, ReferenceError::Owner))?;
            let package_ref = context.package_reference(package)?;
            let type_ref = context
                .wire
                .push(AstNode::NatAst {
                    tag: TYPEREFSYMBOL_TAG,
                    value: AstOperand::Reference(class_label),
                    child: package_ref,
                })
                .map_err(construction)?;
            let receiver = context
                .wire
                .push(AstNode::Ast {
                    tag: THIS_TAG,
                    child: type_ref,
                })
                .map_err(construction)?;
            context
                .wire
                .push(AstNode::NatAst {
                    tag: TERMREFSYMBOL_TAG,
                    value: AstOperand::Reference(parameter_label),
                    child: receiver,
                })
                .map_err(construction)
        })
    }

    /// Lowers a verified Int/Boolean application or the existing reference factory target.
    pub(crate) fn same_class_method_select_in(
        &mut self,
        class: SymbolId,
        method: SymbolId,
        explicit_this: bool,
        parameter_count: usize,
    ) -> Result<AstLabel, PickleError> {
        self.run(|c| {
            if parameter_count > c.limits.max_items {
                return Err(PickleError::LimitExceeded {
                    kind: LimitKind::Items,
                    limit: c.limits.max_items,
                });
            }
            let class_label = *c
                .declarations
                .get(&class)
                .ok_or(reference(class, ReferenceError::NotRegistered))?;
            let record = c.symbol(class)?;
            let method_record = c.symbol(method)?;
            if record.kind != SymbolKind::Class
                || method_record.kind != SymbolKind::Method
                || method_record.owner != Some(class)
            {
                return Err(reference(method, ReferenceError::Owner));
            }
            c.local(method)?;
            let SymbolInfo::Complete(signature_type) = method_record.info else {
                return Err(PickleError::IncompleteSymbol {
                    symbol: method,
                    info: method_record.info,
                });
            };
            let Type::Method(signature) = c.ty(signature_type)? else {
                return Err(PickleError::MalformedType {
                    ty: signature_type,
                    role: crate::TypeRole::Parameter,
                });
            };
            let primitive_types = [
                c.definitions.int,
                c.definitions.boolean,
                c.definitions.long,
                c.definitions.float,
                c.definitions.double,
            ];
            if (signature.kind != dotty_core::MethodKind::Plain
                && (signature.result != c.definitions.int
                    || signature
                        .params
                        .iter()
                        .any(|parameter| parameter.ty != c.definitions.int)))
                || signature.params.len() != parameter_count
                || signature.params.iter().any(|parameter| {
                    parameter.erased
                        || parameter.varargs
                        || !primitive_types.contains(&parameter.ty)
                })
            {
                return Err(reference(method, ReferenceError::Metadata));
            }
            let package = record
                .owner
                .ok_or(reference(class, ReferenceError::Owner))?;
            let package_ref = c.package_reference(package)?;
            let owner_package_ref = c.package_reference(package)?;
            let class_name = c.utf8(c.text(record.name.text())?)?;
            let method_name = c.utf8(c.text(method_record.name.text())?)?;
            let mut parameter_signatures = Vec::with_capacity(parameter_count);
            for parameter in &signature.params {
                let name = c.primitive_type_name(parameter.ty)?;
                parameter_signatures.push(i32::try_from(name).map_err(|_| {
                    PickleError::LimitExceeded {
                        kind: LimitKind::Names,
                        limit: i32::MAX as usize,
                    }
                })?);
            }
            let result_signature = if primitive_types.contains(&signature.result)
                || signature.result == c.definitions.unit
            {
                c.primitive_type_name(signature.result)?
            } else {
                let Type::TypeRef {
                    prefix,
                    target: TypeRefTarget::Symbol(result_class),
                } = c.ty(signature.result)?
                else {
                    return Err(reference(method, ReferenceError::Metadata));
                };
                let result_record = c.symbol(*result_class)?;
                let result_owner = result_record
                    .owner
                    .ok_or(reference(*result_class, ReferenceError::Owner))?;
                if !matches!(
                    c.ty(*prefix)?,
                    Type::TypeRef {
                        prefix: package_prefix,
                        target: TypeRefTarget::Symbol(package),
                    } if *package_prefix == c.definitions.no_prefix && *package == result_owner
                ) || result_record.kind != SymbolKind::Class
                    || result_record.origin != SymbolOrigin::Source(c.source)
                    || result_record.visibility != Visibility::Public
                    || !result_record.flags.is_empty()
                    || !result_record.annotations.is_empty()
                {
                    return Err(reference(*result_class, ReferenceError::Metadata));
                }
                if !c.same_source_external.contains(result_class) {
                    return Err(reference(*result_class, ReferenceError::NotRegistered));
                }
                let package = c.package_name(result_owner)?;
                let result_name = c.utf8(c.text(result_record.name.text())?)?;
                c.intern(NameKey::Qualified(package, result_name))?
            };
            let signed_name = c.intern(NameKey::SignedMany(
                method_name,
                result_signature,
                parameter_signatures,
            ))?;
            let type_ref = c
                .wire
                .push(AstNode::NatAst {
                    tag: TYPEREFSYMBOL_TAG,
                    value: AstOperand::Reference(class_label),
                    child: package_ref,
                })
                .map_err(construction)?;
            let receiver = if explicit_this {
                c.wire
                    .push(AstNode::Ast {
                        tag: THIS_TAG,
                        child: type_ref,
                    })
                    .map_err(construction)?
            } else {
                let class_syntax = c
                    .wire
                    .push(AstNode::NatAst {
                        tag: IDENTTPT_TAG,
                        value: AstOperand::Nat(class_name),
                        child: type_ref,
                    })
                    .map_err(construction)?;
                c.wire
                    .push(AstNode::Ast {
                        tag: QUALTHIS_TAG,
                        child: class_syntax,
                    })
                    .map_err(construction)?
            };
            let owner_type = c
                .wire
                .push(AstNode::NatAst {
                    tag: TYPEREFSYMBOL_TAG,
                    value: AstOperand::Reference(class_label),
                    child: owner_package_ref,
                })
                .map_err(construction)?;
            c.wire
                .push(AstNode::Length {
                    tag: SELECTIN_TAG,
                    fields: vec![
                        AstField::Nat(signed_name),
                        AstField::Tree(receiver),
                        AstField::Tree(owner_type),
                    ],
                })
                .map_err(construction)
        })
    }

    pub(crate) fn is_same_source_external_class(&self, class: SymbolId) -> bool {
        self.same_source_external.contains(&class)
    }

    /// Lowers bounded same-source primitive/Unit calls with zero or one direct
    /// primitive argument and the separate legacy Int/Unit setter shape. The
    /// receiver and owner type are already validated by the source/typed plan;
    /// this boundary still checks the canonical sibling and exact signature.
    pub(crate) fn same_source_method_select_in(
        &mut self,
        class: SymbolId,
        method: SymbolId,
        receiver: AstLabel,
        owner_type: TypeId,
        unit_argument_call: bool,
        primitive_arguments: &[TypeId],
    ) -> Result<AstLabel, PickleError> {
        self.run(|c| {
            if !c.same_source_external.contains(&class) {
                return Err(reference(class, ReferenceError::NotRegistered));
            }
            let class_record = c.symbol(class)?;
            let method_record = c.symbol(method)?;
            if class_record.kind != SymbolKind::Class
                || method_record.kind != SymbolKind::Method
                || method_record.owner != Some(class)
                || method_record.origin != dotty_core::SymbolOrigin::Source(c.source)
                || method_record.visibility != dotty_core::Visibility::Public
                || !method_record.flags.is_empty()
                || !method_record.annotations.is_empty()
                || c.source_index.definition_of(method).is_none()
            {
                return Err(reference(method, ReferenceError::Metadata));
            }
            let SymbolInfo::Complete(signature_type) = method_record.info else {
                return Err(PickleError::IncompleteSymbol {
                    symbol: method,
                    info: method_record.info,
                });
            };
            let Type::Method(signature) = c.ty(signature_type)? else {
                return Err(PickleError::MalformedType {
                    ty: signature_type,
                    role: crate::TypeRole::Parameter,
                });
            };
            let signature_matches = signature.kind == dotty_core::MethodKind::Plain
                && if unit_argument_call {
                    signature.params.len() == 1
                        && signature.params[0].ty == c.definitions.int
                        && signature.result == c.definitions.unit
                } else {
                    primitive_arguments.len() <= 2
                        && signature.params.len() == primitive_arguments.len()
                        && signature
                            .params
                            .iter()
                            .zip(primitive_arguments)
                            .all(|(p, ty)| p.ty == *ty && !p.erased && !p.varargs)
                        && primitive_arguments.iter().all(|ty| {
                            [
                                c.definitions.int,
                                c.definitions.boolean,
                                c.definitions.long,
                                c.definitions.float,
                                c.definitions.double,
                            ]
                            .contains(ty)
                        })
                        && [
                            c.definitions.int,
                            c.definitions.boolean,
                            c.definitions.long,
                            c.definitions.float,
                            c.definitions.double,
                            c.definitions.unit,
                        ]
                        .contains(&signature.result)
                };
            if !signature_matches {
                return Err(reference(method, ReferenceError::Metadata));
            }
            // Preserve the historical intern order for ordinary `get(): Int`
            // selections: these entries contribute to the serialized name
            // table and therefore to frozen TASTy bytes and linked UUIDs.
            let method_name = c.utf8(c.text(method_record.name.text())?)?;
            let scala = c.utf8("scala")?;
            let result_type = signature.result;
            let (result_signature, parameters) = if unit_argument_call {
                let int = c.utf8("Int")?;
                let int_signature = c.intern(NameKey::Qualified(scala, int))?;
                let unit = c.utf8("Unit")?;
                let unit_signature = c.intern(NameKey::Qualified(scala, unit))?;
                (
                    unit_signature,
                    vec![
                        i32::try_from(int_signature).map_err(|_| PickleError::LimitExceeded {
                            kind: LimitKind::Names,
                            limit: i32::MAX as usize,
                        })?,
                    ],
                )
            } else {
                let parameters = primitive_arguments
                    .iter()
                    .map(|&ty| {
                        i32::try_from(c.primitive_type_name(ty)?).map_err(|_| {
                            PickleError::LimitExceeded {
                                kind: LimitKind::Names,
                                limit: i32::MAX as usize,
                            }
                        })
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                (c.primitive_type_name(result_type)?, parameters)
            };
            let signed = c.intern(NameKey::SignedMany(
                method_name,
                result_signature,
                parameters,
            ))?;
            let owner_type = c.lower_same_source_class_type(class, owner_type)?;
            c.wire
                .push(AstNode::Length {
                    tag: SELECTIN_TAG,
                    fields: vec![
                        AstField::Nat(signed),
                        AstField::Tree(receiver),
                        AstField::Tree(owner_type),
                    ],
                })
                .map_err(construction)
        })
    }

    /// Lowers the type syntax for one registered same-source sibling class.
    /// This is used by the bounded `NEW` expression path after validation has
    /// proved the source type tree and canonical class identity.
    pub(crate) fn planned_class_type_syntax(
        &mut self,
        class: SymbolId,
        class_type: TypeId,
    ) -> Result<AstLabel, PickleError> {
        self.run(|c| {
            if !c.same_source_external.contains(&class) || c.declarations.contains_key(&class) {
                return Err(reference(class, ReferenceError::NotRegistered));
            }
            let class_record = c.symbol(class)?;
            if class_record.kind != SymbolKind::Class
                || class_record.origin != SymbolOrigin::Source(c.source)
                || class_record.visibility != Visibility::Public
                || !class_record.flags.is_empty()
                || !class_record.annotations.is_empty()
            {
                return Err(reference(class, ReferenceError::Metadata));
            }
            let name = c.utf8(c.text(class_record.name.text())?)?;
            let child = c.lower_same_source_class_type(class, class_type)?;
            c.wire
                .push(AstNode::NatAst {
                    tag: IDENTTPT_TAG,
                    value: AstOperand::Nat(name),
                    child,
                })
                .map_err(construction)
        })
    }

    /// Lowers the exact public primary constructor selection for one planned
    /// sibling class. The symbol is checked against its canonical source
    /// declaration and one of the bounded supported signatures before a
    /// signed name is emitted; no constructor is copied into the current sidecar.
    pub(crate) fn same_source_constructor_select_in(
        &mut self,
        class: SymbolId,
        constructor: SymbolId,
        receiver: AstLabel,
        owner_type: TypeId,
    ) -> Result<AstLabel, PickleError> {
        self.run(|c| {
            if !c.same_source_external.contains(&class) || c.declarations.contains_key(&class) {
                return Err(reference(class, ReferenceError::NotRegistered));
            }
            let class_record = c.symbol(class)?;
            let constructor_record = c.symbol(constructor)?;
            if class_record.kind != SymbolKind::Class
                || class_record.origin != SymbolOrigin::Source(c.source)
                || class_record.visibility != Visibility::Public
                || !class_record.flags.is_empty()
                || !class_record.annotations.is_empty()
                || constructor_record.kind != SymbolKind::Constructor
                || constructor_record.owner != Some(class)
                || constructor_record.origin != SymbolOrigin::Source(c.source)
                || constructor_record.visibility != Visibility::Public
                || !constructor_record.flags.is_empty()
                || !constructor_record.annotations.is_empty()
                || c.source_index
                    .definition_of(constructor)
                    .is_none_or(|definition| {
                        !matches!(definition,
                        SourceDefinition::Canonical { source, .. } if source == c.source)
                    })
            {
                return Err(reference(constructor, ReferenceError::Metadata));
            }
            let SymbolInfo::Complete(signature_type) = constructor_record.info else {
                return Err(PickleError::IncompleteSymbol {
                    symbol: constructor,
                    info: constructor_record.info,
                });
            };
            let Type::Method(signature) = c.ty(signature_type)? else {
                return Err(PickleError::MalformedType {
                    ty: signature_type,
                    role: crate::TypeRole::ConstructorSignature,
                });
            };
            if signature.kind != MethodKind::Plain
                || !matches!(c.ty(signature.result)?, Type::TypeRef {
                    prefix,
                    target: TypeRefTarget::Symbol(target),
                } if *prefix == c.definitions.no_prefix && *target == class)
            {
                return Err(reference(constructor, ReferenceError::Metadata));
            }
            if signature
                .params
                .iter()
                .any(|parameter| parameter.erased || parameter.varargs)
            {
                return Err(reference(constructor, ReferenceError::Metadata));
            }
            let reference_parameter_class = |ty| {
                let Type::TypeRef {
                    prefix,
                    target: TypeRefTarget::Symbol(parameter_class),
                } = c.ty(ty)?
                else {
                    return Err(reference(constructor, ReferenceError::Metadata));
                };
                let parameter_class = *parameter_class;
                let parameter_record = c.symbol(parameter_class)?;
                if parameter_class == class
                    || !c.same_source_external.contains(&parameter_class)
                    || parameter_record.kind != SymbolKind::Class
                    || parameter_record.origin != SymbolOrigin::Source(c.source)
                    || parameter_record.visibility != Visibility::Public
                    || !parameter_record.flags.is_empty()
                    || !parameter_record.annotations.is_empty()
                    || parameter_record.owner != class_record.owner
                    || !matches!(c.ty(*prefix)?, Type::TypeRef {
                        prefix,
                        target: TypeRefTarget::Symbol(package),
                    } if *prefix == c.definitions.no_prefix
                        && Some(*package) == class_record.owner)
                {
                    return Err(reference(constructor, ReferenceError::Metadata));
                }
                Ok(parameter_class)
            };
            let parameter_classes = match signature.params.as_slice() {
                [parameter]
                    if [
                        c.definitions.int,
                        c.definitions.boolean,
                        c.definitions.long,
                        c.definitions.float,
                        c.definitions.double,
                    ]
                    .contains(&parameter.ty) =>
                {
                    vec![None]
                }
                [parameter] => vec![Some(reference_parameter_class(parameter.ty)?)],
                [first, second] => {
                    let first_class = reference_parameter_class(first.ty)?;
                    let second_class = reference_parameter_class(second.ty)?;
                    if first_class != second_class {
                        return Err(reference(constructor, ReferenceError::Metadata));
                    }
                    vec![Some(first_class), Some(second_class)]
                }
                _ => return Err(reference(constructor, ReferenceError::Metadata)),
            };
            let owner = class_record
                .owner
                .ok_or(reference(class, ReferenceError::Owner))?;
            let owner_record = c.symbol(owner)?;
            if owner_record.kind != SymbolKind::Package {
                return Err(reference(class, ReferenceError::Owner));
            }
            let package_name = c.package_name(owner)?;
            let class_name = c.utf8(c.text(class_record.name.text())?)?;
            let result_signature = c.intern(NameKey::Qualified(package_name, class_name))?;
            let original = c.utf8("<init>")?;
            let mut parameter_signatures = Vec::with_capacity(parameter_classes.len());
            for (parameter, parameter_class) in signature.params.iter().zip(parameter_classes) {
                let parameter_signature = if let Some(parameter_class) = parameter_class {
                    let parameter_record = c.symbol(parameter_class)?;
                    let parameter_package = parameter_record
                        .owner
                        .ok_or(reference(parameter_class, ReferenceError::Owner))?;
                    let parameter_package = c.package_name(parameter_package)?;
                    let parameter_name = c.utf8(c.text(parameter_record.name.text())?)?;
                    c.intern(NameKey::Qualified(parameter_package, parameter_name))?
                } else {
                    c.primitive_type_name(parameter.ty)?
                };
                parameter_signatures.push(i32::try_from(parameter_signature).map_err(|_| {
                    PickleError::LimitExceeded {
                        kind: LimitKind::Names,
                        limit: i32::MAX as usize,
                    }
                })?);
            }
            let signed_name = c.intern(NameKey::SignedMany(
                original,
                result_signature,
                parameter_signatures,
            ))?;
            let owner_type = c.lower_same_source_class_type(class, owner_type)?;
            c.wire
                .push(AstNode::Length {
                    tag: SELECTIN_TAG,
                    fields: vec![
                        AstField::Nat(signed_name),
                        AstField::Tree(receiver),
                        AstField::Tree(owner_type),
                    ],
                })
                .map_err(construction)
        })
    }

    fn same_class_method_select_inner(
        &mut self,
        class: SymbolId,
        method: SymbolId,
        explicit_this: bool,
    ) -> Result<AstLabel, PickleError> {
        let class_label = *self
            .declarations
            .get(&class)
            .ok_or(reference(class, ReferenceError::NotRegistered))?;
        let record = self.symbol(class)?;
        let method_record = self.symbol(method)?;
        if record.kind != SymbolKind::Class
            || method_record.kind != SymbolKind::Method
            || method_record.owner != Some(class)
        {
            return Err(reference(method, ReferenceError::Owner));
        }
        self.local(method)?;
        let package = record
            .owner
            .ok_or(reference(class, ReferenceError::Owner))?;
        let package_ref = self.package_reference(package)?;
        let class_name = self.utf8(self.text(record.name.text())?)?;
        let method_name = self.utf8(self.text(method_record.name.text())?)?;
        let type_ref = self
            .wire
            .push(AstNode::NatAst {
                tag: TYPEREFSYMBOL_TAG,
                value: AstOperand::Reference(class_label),
                child: package_ref,
            })
            .map_err(construction)?;
        let receiver = if explicit_this {
            self.wire
                .push(AstNode::Ast {
                    tag: THIS_TAG,
                    child: type_ref,
                })
                .map_err(construction)?
        } else {
            let class_syntax = self
                .wire
                .push(AstNode::NatAst {
                    tag: IDENTTPT_TAG,
                    value: AstOperand::Nat(class_name),
                    child: type_ref,
                })
                .map_err(construction)?;
            self.wire
                .push(AstNode::Ast {
                    tag: QUALTHIS_TAG,
                    child: class_syntax,
                })
                .map_err(construction)?
        };
        self.wire
            .push(AstNode::NatAst {
                tag: SELECT_TAG,
                value: AstOperand::Nat(method_name),
                child: receiver,
            })
            .map_err(construction)
    }
    fn check_prefix(&self, symbol: SymbolId, prefix: TypeId) -> Result<(), PickleError> {
        let owner = self.symbol(symbol)?.owner;
        let target = match self.ty(prefix)? {
            Type::TypeRef {
                target: TypeRefTarget::Symbol(s),
                ..
            }
            | Type::TermRef {
                target: TermRefTarget::Symbol(s),
                ..
            }
            | Type::ThisType { class: s } => Some(*s),
            _ => None,
        };
        if owner.is_none() || owner != target {
            return Err(reference(symbol, ReferenceError::Owner));
        }
        Ok(())
    }
    /// Registers one public package-owned dependency class after exact scope
    /// disambiguation. Arbitrary external method signatures remain deferred.
    pub fn register_external(
        &mut self,
        symbol: SymbolId,
        owner_scope: ScopeId,
    ) -> Result<(), PickleError> {
        self.run(|c| {
            c.charge(1)?;
            c.namespace(symbol, true)?;
            let s = c.symbol(symbol)?;
            if s.origin == SymbolOrigin::Source(c.source) || s.origin == SymbolOrigin::Builtin {
                return Err(reference(symbol, ReferenceError::NotExternal));
            }
            if s.kind != SymbolKind::Class {
                return Err(reference(symbol, ReferenceError::Kind));
            }
            if s.visibility != Visibility::Public
                || !s.flags.is_empty()
                || !s.annotations.is_empty()
            {
                return Err(reference(symbol, ReferenceError::Metadata));
            }
            let owner = s.owner.ok_or(reference(symbol, ReferenceError::Owner))?;
            if !c.store.scopes.contains(owner_scope) {
                return Err(PickleError::InvalidScope { scope: owner_scope });
            }
            let scope = c.store.scopes.get(owner_scope);
            if scope.owner != Some(owner) {
                return Err(reference(symbol, ReferenceError::Owner));
            }
            if scope.lookup_all(&s.name) != [symbol] {
                return Err(reference(symbol, ReferenceError::Ambiguous));
            }
            c.class_scope(symbol)?;
            let package = c.package_name(owner)?;
            let name = c.utf8(c.text(s.name.text())?)?;
            c.external.insert(symbol, (package, name));
            Ok(())
        })
    }

    /// Registers a checked class from the same source batch for signature
    /// projection. The caller supplies the complete producer batch's class
    /// identities; this method additionally verifies canonical source
    /// provenance, same-package ownership, declaration scope, and ClassInfo.
    pub(crate) fn register_planned_source_class(
        &mut self,
        symbol: SymbolId,
        source_tree: dotty_core::TreeId<dotty_core::Untyped>,
        planned_classes: &[SymbolId],
    ) -> Result<(), PickleError> {
        let current_class = self
            .declarations
            .keys()
            .copied()
            .find(|&candidate| {
                self.store.symbols.contains(candidate)
                    && self.store.symbols.get(candidate).kind == SymbolKind::Class
            })
            .ok_or(reference(symbol, ReferenceError::NotRegistered))?;
        self.register_planned_source_class_for_owner(
            symbol,
            source_tree,
            current_class,
            planned_classes,
        )
    }

    pub(crate) fn register_planned_source_class_for_owner(
        &mut self,
        symbol: SymbolId,
        source_tree: TreeId<dotty_core::Untyped>,
        owner_class: SymbolId,
        planned_classes: &[SymbolId],
    ) -> Result<(), PickleError> {
        self.run(|c| {
            c.charge(1)?;
            if !planned_classes.contains(&symbol)
                || c.declarations.contains_key(&symbol)
                || c.source_index.symbol_at(c.source, source_tree) != Some(symbol)
                || c.source_index.definition_of(symbol)
                    != Some(SourceDefinition::Canonical {
                        source: c.source,
                        tree: source_tree,
                    })
            {
                return Err(reference(symbol, ReferenceError::NotRegistered));
            }
            c.namespace(symbol, true)?;
            let sibling = c.symbol(symbol)?;
            if sibling.kind != SymbolKind::Class
                || sibling.origin != SymbolOrigin::Source(c.source)
                || sibling.visibility != Visibility::Public
                || !sibling.flags.is_empty()
                || !sibling.annotations.is_empty()
            {
                return Err(reference(symbol, ReferenceError::Metadata));
            }
            let owner = sibling
                .owner
                .ok_or(reference(symbol, ReferenceError::Owner))?;
            if c.symbol(owner_class)?.kind != SymbolKind::Class
                || c.symbol(owner_class)?.origin != SymbolOrigin::Source(c.source)
                || c.symbol(owner_class)?.owner != Some(owner)
            {
                return Err(reference(symbol, ReferenceError::Owner));
            }
            let class_type = c.complete(symbol)?;
            let Type::ClassInfo(info) = c.ty(class_type)? else {
                return Err(PickleError::MalformedType {
                    ty: class_type,
                    role: crate::TypeRole::ClassInfo,
                });
            };
            if info.class != symbol
                || info.prefix != c.definitions.no_prefix
                || info.parents.as_slice() != [c.definitions.object_type]
                || info.self_type.is_some()
                || c.source_index.scope_of(symbol) != Some(info.declarations)
                || c.class_scope(symbol)? != info.declarations
                || c.store
                    .scopes
                    .get(info.declarations)
                    .entered_symbols()
                    .any(|member| {
                        c.store.symbols.contains(member)
                            && c.store.symbols.get(member).kind == SymbolKind::TypeParameter
                    })
            {
                return Err(PickleError::MalformedType {
                    ty: class_type,
                    role: crate::TypeRole::ClassInfo,
                });
            }
            let package = c.package_name(owner)?;
            let name = c.utf8(c.text(sibling.name.text())?)?;
            c.external.insert(symbol, (package, name));
            c.same_source_external.insert(symbol);
            Ok(())
        })
    }
    fn builtin_ref(&mut self, builtin: Builtin) -> Result<AstLabel, PickleError> {
        let symbol = self.builtin(builtin)?;
        let package = if builtin == Builtin::Object {
            let java = self.utf8("java")?;
            let lang = self.utf8("lang")?;
            self.intern(NameKey::Qualified(java, lang))?
        } else {
            self.utf8("scala")?
        };
        let name = self.utf8(self.text(self.symbol(symbol)?.name.text())?)?;
        let child = self.leaf(TERMREFPKG_TAG, TermValue::NameRef(package))?;
        self.wire
            .push(AstNode::NatAst {
                tag: TYPEREF_TAG,
                value: AstOperand::Nat(name),
                child,
            })
            .map_err(construction)
    }
    // Discover these identities without charging unused builtin validation to
    // legacy Int/Boolean-only plans. builtin_ref authenticates the selected one.
    fn numeric_builtin(&self, symbol: SymbolId) -> Option<Builtin> {
        [(self.definitions.long, Builtin::Long), (self.definitions.float, Builtin::Float), (self.definitions.double, Builtin::Double)]
            .into_iter().find_map(|(ty, builtin)| matches!(self.store.types.try_get(ty), Some(Type::TypeRef { target: TypeRefTarget::Symbol(expected), .. }) if *expected == symbol).then_some(builtin))
    }
    fn external_inner(&mut self, symbol: SymbolId) -> Result<AstLabel, PickleError> {
        for builtin in [
            Builtin::Int,
            Builtin::Boolean,
            Builtin::Unit,
            Builtin::Object,
        ] {
            if self.builtin(builtin)? == symbol {
                return self.builtin_ref(builtin);
            }
        }
        if let Some(builtin) = self.numeric_builtin(symbol) {
            return self.builtin_ref(builtin);
        }
        self.symbol(symbol)?;
        let &(package, name) = self
            .external
            .get(&symbol)
            .ok_or(reference(symbol, ReferenceError::NotRegistered))?;
        let child = self.leaf(TERMREFPKG_TAG, TermValue::NameRef(package))?;
        self.wire
            .push(AstNode::NatAst {
                tag: TYPEREF_TAG,
                value: AstOperand::Nat(name),
                child,
            })
            .map_err(construction)
    }
    /// References a registered dependency or canonical Int/Object builtin.
    /// Unit is available only through the explicit constructor-return API.
    pub fn external_reference(&mut self, symbol: SymbolId) -> Result<AstLabel, PickleError> {
        self.run(|c| {
            if c.builtin(Builtin::Unit)? == symbol {
                return Err(reference(symbol, ReferenceError::Kind));
            }
            c.external_inner(symbol)
        })
    }
    /// Lowers a semantic type, memoized by exact TypeId, never by spelling.
    pub fn lower_type(&mut self, ty: TypeId) -> Result<AstLabel, PickleError> {
        self.run(|c| c.lower(ty, 0))
    }

    fn lower_same_source_class_type(
        &mut self,
        class: SymbolId,
        fallback: TypeId,
    ) -> Result<AstLabel, PickleError> {
        match self.ty(fallback)? {
            Type::TypeRef {
                target: TypeRefTarget::Symbol(symbol),
                ..
            } if *symbol == class => {}
            _ => return Err(reference(class, ReferenceError::Owner)),
        }
        let shared = self.type_order.iter().find_map(|&(ty, label)| {
            matches!(
                self.store.types.try_get(ty),
                Some(Type::TypeRef {
                    prefix,
                    target: TypeRefTarget::Symbol(symbol),
                }) if *symbol == class
            )
            .then_some(label)
        });
        if let Some(target) = shared {
            self.wire
                .push(AstNode::Reference {
                    tag: SHAREDTYPE_TAG,
                    target,
                })
                .map_err(construction)
        } else {
            self.lower(fallback, 0)
        }
    }
    fn lower(&mut self, ty: TypeId, depth: usize) -> Result<AstLabel, PickleError> {
        self.charge(1)?;
        if depth > self.limits.max_type_depth.min(256) {
            return Err(PickleError::LimitExceeded {
                kind: LimitKind::TypeDepth,
                limit: self.limits.max_type_depth.min(256),
            });
        }
        if self.active.contains(&ty) {
            return Err(PickleError::CyclicType { ty });
        }
        if let Some(&target) = self.types.get(&ty) {
            return self
                .wire
                .push(AstNode::Reference {
                    tag: SHAREDTYPE_TAG,
                    target,
                })
                .map_err(construction);
        }
        let value = self.ty(ty)?;
        self.active.insert(ty);
        let label = match value {
            Type::TypeRef {
                prefix,
                target: TypeRefTarget::Symbol(symbol),
            }
            | Type::TermRef {
                prefix,
                target: TermRefTarget::Symbol(symbol),
            } => {
                let is_type = matches!(value, Type::TypeRef { .. });
                let s = self.symbol(*symbol)?;
                self.ty(*prefix)?;
                if s.kind == SymbolKind::Package {
                    if *prefix != self.definitions.no_prefix {
                        return Err(reference(*symbol, ReferenceError::Owner));
                    }
                    self.package_inner(*symbol, is_type)?
                } else {
                    self.namespace(*symbol, is_type)?;
                    if *symbol == self.builtin(Builtin::Unit)? {
                        return Err(PickleError::UnsupportedTypeReference { ty });
                    }
                    if self.declarations.contains_key(symbol) {
                        self.local_inner(
                            *symbol,
                            (*prefix != self.definitions.no_prefix).then_some(*prefix),
                            depth,
                        )?
                    } else if *symbol == self.builtin(Builtin::Int)?
                        || *symbol == self.builtin(Builtin::Boolean)?
                        || *symbol == self.builtin(Builtin::Object)?
                        || self.numeric_builtin(*symbol).is_some()
                    {
                        if *prefix != self.definitions.no_prefix {
                            return Err(reference(*symbol, ReferenceError::Owner));
                        }
                        self.external_inner(*symbol)?
                    } else {
                        self.check_prefix(*symbol, *prefix)?;
                        if self.same_source_external.contains(symbol) {
                            self.external_inner(*symbol)?
                        } else {
                            let &(_, name) = self
                                .external
                                .get(symbol)
                                .ok_or(reference(*symbol, ReferenceError::NotRegistered))?;
                            let child = self.lower(*prefix, depth + 1)?;
                            self.wire
                                .push(AstNode::NatAst {
                                    tag: TYPEREF_TAG,
                                    value: AstOperand::Nat(name),
                                    child,
                                })
                                .map_err(construction)?
                        }
                    }
                }
            }
            Type::ThisType { class } => match self.symbol(*class)?.kind {
                SymbolKind::Package => self.package_inner(*class, false)?,
                SymbolKind::Class => {
                    self.namespace(*class, true)?;
                    let child = self.local_inner(*class, None, depth)?;
                    self.wire
                        .push(AstNode::Ast {
                            tag: THIS_TAG,
                            child,
                        })
                        .map_err(construction)?
                }
                _ => return Err(reference(*class, ReferenceError::Kind)),
            },
            Type::Method(method) => {
                if self.active.contains(&method.result) {
                    return Err(PickleError::CyclicType { ty: method.result });
                }
                if method.kind != MethodKind::Plain
                    || matches!(self.ty(method.result)?, Type::Method(_))
                {
                    return Err(PickleError::UnsupportedTypeReference { ty });
                }
                self.charge(method.params.len())?;
                let result = self.lower(method.result, depth + 1)?;
                let mut fields = vec![AstField::Tree(result)];
                let mut seen = HashSet::new();
                for parameter in &method.params {
                    if self.active.contains(&parameter.ty) {
                        return Err(PickleError::CyclicType { ty: parameter.ty });
                    }
                    if parameter.erased
                        || parameter.varargs
                        || !seen.insert(parameter.name)
                        || matches!(self.ty(parameter.ty)?, Type::Method(_))
                    {
                        return Err(PickleError::UnsupportedTypeReference { ty });
                    }
                    let label = self.lower(parameter.ty, depth + 1)?;
                    let name = self.utf8(self.text(parameter.name.as_name().text())?)?;
                    fields.extend([AstField::Tree(label), AstField::Nat(name)]);
                }
                self.wire
                    .push(AstNode::Length {
                        tag: METHODTYPE_TAG,
                        fields,
                    })
                    .map_err(construction)?
            }
            _ => return Err(PickleError::UnsupportedTypeReference { ty }),
        };
        self.active.remove(&ty);
        self.types.insert(ty, label);
        self.type_order.push((ty, label));
        Ok(label)
    }
    pub(crate) fn scala_named_type(&mut self, name: &str) -> Result<AstLabel, PickleError> {
        self.run(|c| {
            let package = c.utf8("scala")?;
            let prefix = c.leaf(TERMREFPKG_TAG, TermValue::NameRef(package))?;
            let name = c.utf8(name)?;
            c.wire
                .push(AstNode::NatAst {
                    tag: TYPEREF_TAG,
                    value: AstOperand::Nat(name),
                    child: prefix,
                })
                .map_err(construction)
        })
    }

    pub(crate) fn method_type_parameter_syntax(
        &mut self,
        parameter: SymbolId,
    ) -> Result<AstLabel, PickleError> {
        self.run(|c| {
            let name = c.intern_name(c.symbol(parameter)?.name)?;
            let child = c.local_inner(parameter, None, 0)?;
            c.wire
                .push(AstNode::NatAst {
                    tag: IDENTTPT_TAG,
                    value: AstOperand::Nat(name),
                    child,
                })
                .map_err(construction)
        })
    }

    /// An explicit Int result syntax wrapper, distinct from its semantic type.
    pub fn int_type_syntax(&mut self) -> Result<AstLabel, PickleError> {
        self.run(|c| {
            let symbol = c.builtin(Builtin::Int)?;
            let name = c.utf8(c.text(c.symbol(symbol)?.name.text())?)?;
            let child = c.lower(c.definitions.int, 0)?;
            c.wire
                .push(AstNode::NatAst {
                    tag: IDENTTPT_TAG,
                    value: AstOperand::Nat(name),
                    child,
                })
                .map_err(construction)
        })
    }
    /// An explicit Boolean type syntax wrapper, distinct from its semantic type.
    pub fn boolean_type_syntax(&mut self) -> Result<AstLabel, PickleError> {
        self.run(|c| {
            let symbol = c.builtin(Builtin::Boolean)?;
            let name = c.utf8(c.text(c.symbol(symbol)?.name.text())?)?;
            let child = c.lower(c.definitions.boolean, 0)?;
            c.wire
                .push(AstNode::NatAst {
                    tag: IDENTTPT_TAG,
                    value: AstOperand::Nat(name),
                    child,
                })
                .map_err(construction)
        })
    }
    /// Projects explicit source syntax for canonical Int, Boolean, Unit, Long, Float or Double.
    pub fn primitive_type_syntax(&mut self, ty: TypeId) -> Result<AstLabel, PickleError> {
        if ty == self.definitions.int {
            self.int_type_syntax()
        } else if ty == self.definitions.boolean {
            self.boolean_type_syntax()
        } else if [
            self.definitions.long,
            self.definitions.float,
            self.definitions.double,
        ]
        .contains(&ty)
        {
            self.run(|c| {
                let builtin = if ty == c.definitions.long {
                    Builtin::Long
                } else if ty == c.definitions.float {
                    Builtin::Float
                } else {
                    Builtin::Double
                };
                let symbol = c.builtin(builtin)?;
                let name = c.utf8(c.text(c.symbol(symbol)?.name.text())?)?;
                let child = c.lower(ty, 0)?;
                c.wire
                    .push(AstNode::NatAst {
                        tag: IDENTTPT_TAG,
                        value: AstOperand::Nat(name),
                        child,
                    })
                    .map_err(construction)
            })
        } else if ty == self.definitions.unit {
            self.constructor_return_syntax()
        } else {
            Err(PickleError::UnsupportedTypeReference { ty })
        }
    }

    /// Projects the Scala 3.9 `IDENTtpt` wrapper for a canonical same-source
    /// reference type already registered from the validated class plan.
    pub(crate) fn same_source_reference_type_syntax(
        &mut self,
        ty: TypeId,
    ) -> Result<AstLabel, PickleError> {
        self.run(|context| {
            let Type::TypeRef {
                prefix,
                target: TypeRefTarget::Symbol(class),
            } = context.ty(ty)?
            else {
                return Err(PickleError::UnsupportedTypeReference { ty });
            };
            let class = *class;
            let owner = context
                .symbol(class)?
                .owner
                .ok_or(reference(class, ReferenceError::Owner))?;
            if context.symbol(class)?.kind != SymbolKind::Class
                || context.symbol(class)?.origin != SymbolOrigin::Source(context.source)
                || context.symbol(class)?.visibility != Visibility::Public
                || !context.symbol(class)?.flags.is_empty()
                || !context.symbol(class)?.annotations.is_empty()
                || !context.external.contains_key(&class)
                || !matches!(
                    context.ty(*prefix)?,
                    Type::TypeRef {
                        prefix: package_prefix,
                        target: TypeRefTarget::Symbol(package),
                    } if *package_prefix == context.definitions.no_prefix && *package == owner
                )
            {
                return Err(reference(class, ReferenceError::Metadata));
            }
            let child = context.lower(ty, 0)?;
            let name = context.utf8(context.text(context.symbol(class)?.name.text())?)?;
            context
                .wire
                .push(AstNode::NatAst {
                    tag: IDENTTPT_TAG,
                    value: AstOperand::Nat(name),
                    child,
                })
                .map_err(construction)
        })
    }

    /// Projects the Scala 3.9 `IDENTtpt` wrapper for a validated same-batch
    /// reference field. This returns only a type fragment; it does not make
    /// the pending field initializer serializable.
    pub fn same_batch_reference_field_type_syntax(
        &mut self,
        field: &ValidatedSameBatchReferenceField<'_, '_>,
    ) -> Result<AstLabel, PickleError> {
        self.run(|context| {
            let (plan, target, target_tree, type_name, declared_type) = field.projection_parts();
            if !std::ptr::eq(context.store, plan.store)
                || !std::ptr::eq(context.definitions, plan.definitions)
                || !std::ptr::eq(context.source_index, plan.source_index)
                || context.source != plan.source.id
                || !context.declarations.contains_key(&plan.class)
            {
                return Err(reference(target, ReferenceError::NotRegistered));
            }
            context.register_planned_source_class(
                target,
                target_tree,
                plan.typed_bindings.planned_class_symbols(),
            )?;
            let child = context.lower(declared_type, 0)?;
            let name = context.utf8(context.text(type_name.text())?)?;
            context
                .wire
                .push(AstNode::NatAst {
                    tag: IDENTTPT_TAG,
                    value: AstOperand::Nat(name),
                    child,
                })
                .map_err(construction)
        })
    }

    /// Projects a validated distinct-class method signature. The fragment
    /// roots are its `PARAM` declarations in source order and its result
    /// `IDENTtpt`; it intentionally omits the `DEFDEF` body and does not form a
    /// complete TASTy file.
    pub fn distinct_reference_method_signature(
        &mut self,
        validated: &ValidatedClassStatePlan<'_, 'a>,
        signature: &DistinctReferenceMethodSignature,
    ) -> Result<ProjectedMethodSignature, PickleError> {
        self.run(|context| {
            let plan = validated.plan();
            if !std::ptr::eq(context.store, plan.store)
                || !std::ptr::eq(context.definitions, plan.definitions)
                || !std::ptr::eq(context.source_index, plan.source_index)
                || context.source != plan.source.id
                || !plan.members.iter().any(|member| {
                    matches!(member,
                    crate::ClassMemberPicklePlan::Method { symbol, source_tree }
                    if *symbol == signature.method && *source_tree == signature.source_tree)
                })
            {
                return Err(reference(signature.method, ReferenceError::NotRegistered));
            }
            let mut registered_classes = Vec::new();
            let mut parameter_roots = Vec::with_capacity(signature.parameters.len());
            for parameter in &signature.parameters {
                if !registered_classes.contains(&parameter.class) {
                    context.register_planned_source_class_for_owner(
                        parameter.class,
                        parameter.class_tree,
                        plan.class,
                        plan.typed_bindings.planned_class_symbols(),
                    )?;
                    registered_classes.push(parameter.class);
                }
                let TreeKind::Ident(ident) = &plan
                    .source_ast
                    .try_get(parameter.type_syntax)
                    .ok_or(PickleError::InvalidSourceTree {
                        tree: parameter.type_syntax,
                    })?
                    .kind
                else {
                    return Err(PickleError::SourceShape {
                        tree: parameter.type_syntax,
                        expected: crate::SourceRole::TypeSyntax,
                    });
                };
                let child = context.lower(parameter.ty, 0)?;
                let name = context.utf8(context.text(ident.name.text())?)?;
                let type_root = context
                    .wire
                    .push(AstNode::NatAst {
                        tag: IDENTTPT_TAG,
                        value: AstOperand::Nat(name),
                        child,
                    })
                    .map_err(construction)?;
                let formal_name = context.symbol(parameter.symbol)?.name;
                let formal_name = context.utf8(context.text(formal_name.text())?)?;
                let parameter_root = context
                    .wire
                    .push(AstNode::Length {
                        tag: PARAM_TAG,
                        fields: vec![AstField::Nat(formal_name), AstField::Tree(type_root)],
                    })
                    .map_err(construction)?;
                parameter_roots.push((parameter.symbol, parameter_root));
            }
            if !registered_classes.contains(&signature.result_class) {
                context.register_planned_source_class_for_owner(
                    signature.result_class,
                    signature.result_class_tree,
                    plan.class,
                    plan.typed_bindings.planned_class_symbols(),
                )?;
            }
            let TreeKind::Ident(result_ident) = &plan
                .source_ast
                .try_get(signature.result_type_syntax)
                .ok_or(PickleError::InvalidSourceTree {
                    tree: signature.result_type_syntax,
                })?
                .kind
            else {
                return Err(PickleError::SourceShape {
                    tree: signature.result_type_syntax,
                    expected: crate::SourceRole::TypeSyntax,
                });
            };
            let result_child = context.lower(signature.result_type, 0)?;
            let result_name = context.utf8(context.text(result_ident.name.text())?)?;
            let result_root = context
                .wire
                .push(AstNode::NatAst {
                    tag: IDENTTPT_TAG,
                    value: AstOperand::Nat(result_name),
                    child: result_child,
                })
                .map_err(construction)?;
            let mut roots = parameter_roots
                .iter()
                .map(|(_, label)| *label)
                .collect::<Vec<_>>();
            roots.push(result_root);
            let fragment = context.finish(&roots)?;
            let parameter_addresses = parameter_roots
                .iter()
                .map(|(symbol, label)| {
                    fragment.ast.address(*label).ok_or(PickleError::Reference {
                        symbol: *symbol,
                        reason: ReferenceError::NotRegistered,
                    })
                })
                .collect::<Result<Vec<_>, _>>()?;
            let parameter_address = *parameter_addresses
                .first()
                .ok_or(PickleError::ProjectionAborted)?;
            let result_address =
                fragment
                    .ast
                    .address(result_root)
                    .ok_or(PickleError::Reference {
                        symbol: signature.method,
                        reason: ReferenceError::NotRegistered,
                    })?;
            Ok(ProjectedMethodSignature {
                fragment,
                parameter_address,
                parameter_addresses,
                result_address,
            })
        })
    }
    /// The oracle's wire Unit return type for a default constructor. It never
    /// replaces the constructor's canonical class-instance semantic signature.
    pub fn constructor_return_type(&mut self) -> Result<AstLabel, PickleError> {
        self.run(|c| c.builtin_ref(Builtin::Unit))
    }
    /// The corresponding explicit Unit result syntax wrapper.
    pub fn constructor_return_syntax(&mut self) -> Result<AstLabel, PickleError> {
        self.run(|c| {
            let symbol = c.builtin(Builtin::Unit)?;
            let name = c.utf8(c.text(c.symbol(symbol)?.name.text())?)?;
            let child = c.builtin_ref(Builtin::Unit)?;
            c.wire
                .push(AstNode::NatAst {
                    tag: IDENTTPT_TAG,
                    value: AstOperand::Nat(name),
                    child,
                })
                .map_err(construction)
        })
    }
    /// The frozen oracle's zero-parameter Object constructor SIGNED name.
    /// This names a dependency operation; it does not manufacture a constructor
    /// SymbolId for the ownerless bootstrapped Object class. Selection/tree
    /// construction is left to the next increment.
    pub fn object_constructor_name(&mut self) -> Result<NameRef, PickleError> {
        self.run(|c| {
            c.builtin(Builtin::Object)?;
            let original = c.utf8("<init>")?;
            let java = c.utf8("java")?;
            let lang = c.utf8("lang")?;
            let package = c.intern(NameKey::Qualified(java, lang))?;
            let object = c.utf8("Object")?;
            let result = c.intern(NameKey::Qualified(package, object))?;
            c.intern(NameKey::SignedEmpty(original, result))
        })
    }
    /// Resolves symbolic addresses and returns owned name and AST fragments.
    /// This does not assemble sections or establish full-file completeness;
    /// use a validated plan’s pickle method for complete supported output.
    pub fn finish(&self, roots: &[AstLabel]) -> Result<ProjectedFragment, PickleError> {
        if self.failed {
            return Err(PickleError::ProjectionAborted);
        }
        let names = self.names.clone().finish().map_err(encoding)?;
        let ast = self.wire.finish(roots).map_err(construction)?;
        Ok(ProjectedFragment { names, ast })
    }
}
