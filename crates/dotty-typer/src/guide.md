## Type one named method in its original session

The source adapters and namer below are test dependencies of this crate.
Applications assemble these phases explicitly. This example types one method;
it does not claim whole-program compilation or binary emission.

```rust
use dotty_core::{Definitions, Packages, SemanticStore, SourceId, SourceText, TreeKind};
use dotty_lexer::ContextualScanner;
use dotty_parser::Parser;
use dotty_namer::{name_compilation_unit_with_diagnostics, NamingOutcome, SourceParseStatus};
use dotty_typer::SourceTyper;

let source = SourceId::from_index(0);
let text = "class Answer { def value: Int = { val n = 42; val result: Int = n; result } }";
let mut store = SemanticStore::new();
let definitions = Definitions::bootstrap(&mut store);
let mut packages = Packages::new();
let mut scanner = ContextualScanner::new(text)?;
let lexer_diagnostics = scanner.take_diagnostics();
let parser = Parser::new(
    SourceText::new(text)?, source, scanner, &mut store.names,
);
let parsed = parser.source_compilation_unit();
assert!(parsed.diagnostics.is_empty());
assert!(lexer_diagnostics.is_empty());
let index = match name_compilation_unit_with_diagnostics(
    &parsed.ast, parsed.root, source, "Answer.scala", SourceParseStatus::Clean,
    &mut store, &mut packages,
)? {
    NamingOutcome::Named { index, .. } => index,
    NamingOutcome::Rejected { diagnostics } => {
        return Err(format!("naming rejected: {diagnostics:?}").into());
    }
};
let (method, _) = parsed.ast.iter()
    .find(|(_, tree)| matches!(tree.kind, TreeKind::DefDef(_)))
    .ok_or("expected method declaration")?;
let mut typer = SourceTyper::new(
    &parsed.ast, source, &index, &mut store, definitions, &packages,
);
let owner = index.symbol_at(source, method).ok_or("expected method symbol")?;
let TreeKind::DefDef(def) = &parsed.ast.get(method).kind else { unreachable!() };
let TreeKind::Block(body) = &parsed.ast.get(def.rhs.unwrap()).kind else { unreachable!() };
let TreeKind::ValDef(result) = &parsed.ast.get(body.stats[1]).kind else { unreachable!() };
let initializer = result.rhs.ok_or("expected initializer")?;
let value_type = typer.inspect_method_expression(owner, initializer, |probe, ctx| {
    assert!(probe.is_member_accessible_at(owner, initializer, ctx)?);
    let candidates = probe.lookup_identifier_candidates(initializer, ctx)?;
    assert_eq!(candidates, [probe.local_symbol_at(source, body.stats[0]).unwrap()]);
    let result = probe.type_expression(initializer, ctx)?;
    probe.widen_expression_type(probe.typed_ast().get(result).ty)
})?.ok_or("unsupported expression path")??;
assert_eq!(value_type, definitions.int);
let typed = typer.type_method_definition(method)?;
assert!(matches!(typer.typed_ast().get(typed).kind, TreeKind::DefDef(_)));
# Ok::<(), Box<dyn std::error::Error>>(())
```

For a direct superclass application, [`SourceTyper::inspect_parent_arguments`]
provides the primary constructor's scope and guards the uninitialized child
receiver. Pass the exact parent tree and inspect only the already written operands.
The probe can run before the child header completes.

Unsupported or ambiguous cases return [`TyperError`], rather than choosing a
plausible declaration or manufacturing a type. A failed public typing
transaction restores its semantic and typed state; earlier successful calls
remain. Preserve the exact typed arena and source-to-typed bindings for later
backend or pickler planning. A same-slot foreign arena ID cannot be
authenticated by range checks.

For a rejected term application, match [`TyperError::ApplicationArityMismatch`]
to inspect the argument counts or [`TyperError::ApplicationArgumentTypeMismatch`]
to inspect the zero-based argument index. Both expose stable categories through
[`TyperError::call_error_code`]. [`TyperError::mismatched_types`] borrows the
owned [`TypeMismatchTypes`] captured before a supported mismatch rolls back.
This covers direct arguments, expected expressions, `if`/`while` conditions,
explicit returns (including bare `return`), and local `val`/`var` initializers.
Each side is a separate `Result<dotty_core::SourceType,
dotty_core::SourceTypeError>`: an unsupported projection or exhausted traversal
budget does not erase the other side or replace the original typing error.
Supported names, literal payloads and nested structures remain readable after
the semantic store is released. IDs retain their original session meaning only;
failed attempts can discard and reuse their slots. Never recapture an error's
types from a later store state. The existing argument description strings remain
available as an optional presentation fallback.

[`OverloadRejection::mismatched_types`] provides the comparison for each
`ArgumentNonConformance` candidate. The whole overload error has no unique
actual/expected pair, so its getter returns `None`. Candidate capture occurs
when rejection reasons are retained; an already captured generic-inference error
moves its evidence without rereading discarded IDs. Each type view uses the
existing 64-level/256-node limits independently. These allocations occur on the
error paths and perform no semantic allocation, normalization or resolution.
Condition and explicit-value return errors move the already captured comparison
from the expected-expression check. Bare returns capture canonical `Unit`, and
local initializers capture their adapted type and annotation before rollback.
An assignment's nonconforming RHS already uses `ExpectedExpressionTypeMismatch`;
assignment-target failures and branch joins have no pair. Indecisive relations
return `None` from `mismatched_types()` and retain their evidence through
[`TyperError::compared_types`] instead. A `None` getter differs from a
present pair with a typed projection failure. Clients choose wording and escaping.

The specialized errors expose stable codes through [`TyperError::diagnostic_code`]:

| Variant | Code |
| --- | --- |
| `IfConditionTypeMismatch` | `typer.if_condition_type_mismatch` |
| `WhileConditionTypeMismatch` | `typer.while_condition_type_mismatch` |
| `ReturnExpressionTypeMismatch` | `typer.return_expression_type_mismatch` |
| `LocalValueTypeMismatch` | `typer.local_value_type_mismatch` |

The variants retain their original source/tree IDs and actual/expected IDs.
Their new `types` field contains the owned evidence. A failed operation still
restores its semantic allocations, local state and typed mappings; previously
successful work remains available. Unsupported relations retain their original
typed causes and do not receive a mismatch code.

[`TypeComparisonTypes`] is an outcome-neutral alias for `TypeMismatchTypes`:
both names denote the same Rust type. `compared_types()` includes the proven
mismatches above and six indecisive relation variants. Inspect the error ADT
and its [`TypeRelationError`] cause to distinguish the outcomes; an available
type view is not proof of conformance or a mismatch. A per-side projection
error describes evidence quality, separately from that original relation cause.

| Indecisive variant | Stable code |
| --- | --- |
| `ApplicationArgumentConformanceUnsupported` | `typer.application_argument_conformance_unsupported` |
| `ExpectedExpressionConformanceUnsupported` | `typer.expected_expression_conformance_unsupported` |
| `IfConditionConformanceUnsupported` | `typer.if_condition_conformance_unsupported` |
| `WhileConditionConformanceUnsupported` | `typer.while_condition_conformance_unsupported` |
| `ReturnExpressionConformanceUnsupported` | `typer.return_expression_conformance_unsupported` |
| `LocalValueConformanceUnsupported` | `typer.local_value_conformance_unsupported` |

These variants require a `types` field when constructed manually. Capture it
before rollback with `Box::new(TypeComparisonTypes::capture(&store, actual,
expected))`; condition and explicit-return adapters move an already captured
pair. Bare returns capture `Unit`, while local initializers capture their adapted
type and annotation. No additional inference, normalization or conformance check
is performed. Failed attempts retain their existing transactional behavior.

The argument variant also carries `argument_tree: Option<TreeId<Untyped>>`.
For written arguments, `argument_index` is the index in the current source
argument list, even when named arguments reorder formals. `argument_tree` points
to that exact value tree, excluding a named-argument wrapper. An unsupported
extension receiver has `None` and retains its legacy ordinal zero; that zero
does not identify the first written argument. The facade validates the recorded
value before publishing an argument range and leaves receiver failures unlocated.
Use the original same-session AST: same-slot foreign arena IDs cannot be
authenticated. The stable code and retained types need no source tree.

[`TyperError::diagnostic_code`] also classifies missing type and term names
and an expression that does not conform to its expected type. Other variants
can return `None`. Match the error directly to inspect its payload.

Read committed warnings with [`SourceTyper::diagnostics`] or drain them with
[`SourceTyper::take_diagnostics`]. Match the [`TyperWarning`] payload to
classify a warning. Its range is measured in UTF-8 bytes in the typer’s source
file. Failed typing attempts discard their own warnings.

Use [`SourceTyper::with_resolver`] to supply external symbols through the core
resolver contract. Loading class files, discovering JDK modules, and decoding
TASTy remain adapter responsibilities. Signature completion, expression typing,
whole-class checking, and producer support have different supported subsets.

`SourceTyper::type_field_initializer` also checks generic class-body fields such
as `class Box[T](x: T) { val value: T = x; val inferred = x }`. The store's
registered primary-constructor parameter order connects executable parameter
copies to their class declarations. RHS trees retain the original constructor
formals; inferred field signatures use class-owned type parameters, including
inside supported applied types, so a later `Box[Int]` receiver specializes the
field to `Int`. This does not equate unrelated or shadowing parameters or add
general inference from parameter bounds. Failure preserves earlier committed
work and rolls back the failed initializer. These frontend contracts do not
establish generic JVM emission support.

Each [`TypedLocalBinding`] in [`TypedSourceOutput::local_bindings`] identifies
the original file and declaration tree, its typed declaration, its symbol and
its block scope. Resolve the written name against that file’s original parse.
Bindings from a failed typing transaction are absent from the output.

Pattern binders retain the same canonical tuple shape as ordinary locals through
`SourceTyper::typed_pattern_binding_at`. `TypedSourceOutput::pattern_bindings`
keeps their exact source roots, typed Bind declarations, symbols and case scopes
separately from ValDef locals, in typed declaration order. Preserve these tuples
with the original session arenas when planning code generation.

Completed ordinary source method type applications retain their exact
[`dotty_core::MethodInstantiation`] in [`SourceTyper::source_typed_index`], keyed
by the typed callee. Explicit type arguments and inferred arguments preserve
separate origins. Generic overload selection records only the chosen candidate's
final substitution. A failed enclosing operation restores this evidence along
with the source mappings; no extra type application is inserted into an inferred
positional call merely to retain its arguments.

Already-projected function and tuple arguments and explicit ordinary local
annotations retain one typed `TypeTree` at their exact original source root.
Reification requires the same source/tree/type entry in `SourceTypeIndex`;
it does not resolve a constructor again or accept a function literal as type
syntax. Function/tuple projection errors and existing bounds/conformance limits
remain observable. A failed enclosing operation restores these cache entries,
source mappings, local bindings and method instantiation evidence together.

An explicit argument whose already-checked type is a union or intersection can
be retained as one typed `TypeTree` at its original source root, including
parentheses. Reification checks the matching `|` or `&` syntax and uses the
existing type-normalization depth limit for parentheses. It does not infer a
new type or extend subtyping. In particular, an unsupported intersection bound
comparison remains `TyperError::ExplicitTypeArgumentBoundCheckUnsupported` or
`TyperError::ConstructorTypeArgumentBoundCheckUnsupported`, with distinct
`diagnostic_code()` values; it is not a bound violation. Failed enclosing
operations remove the new type-tree mappings and instantiation evidence.

For a recovered application, [`SourceTyper::type_application_function`] checks
its completed function prefix without typing the unfinished operands or applying
trailing contextual arguments as though the prefix were a standalone value.
Use it in a fresh [`SourceTyper::inspect_method_expression`] driver and capture
semantic data before that driver's typed arena is dropped. The outer application
gets no checked mapping. Errors retain their original ADT and expression
transactions restore failed attempts; successful semantic allocations remain in
the disposable inspection session.


A canonical method marked by `SourceSemanticIndex::mark_body_unavailable` can
complete an intact declared result but cannot infer a result from that body.
Completion returns the existing typed `MemberTypeUnavailable` cause, or
`SignatureCompletion::BlockedOn` for an eligible dependency, including one in
the same source. The facade classifies the unavailable provider as a terminal
availability cause rather than a recursive cycle. Failed attempts retain the
ordinary rollback guarantees. This contract does not parse recovery metadata or
introduce a parser dependency into the typer.

Receiver-adapted member types are retained when reference widening or overload
selection actually computes them. During typing, `source_type_index().member_type`
provides this evidence. It shares the type projection cache's checkpoints, so
failed overload probes and failed enclosing operations restore it. Extracting
`into_typed_ast_and_index` or `into_typed_output` transfers the committed records
to the shared `SourceTypedIndex`; no lookup or substitution is repeated during
extraction. Original declaration signatures are not rewritten.
Repeated widening of an exact reference reuses its projection while the
canonical declaration signature is unchanged. This preserves the identity of
receiver-adapted polymorphic binders already used by method instantiation.

## Generic primary allocations across source units

With canonical source constructor metadata and completed signatures, explicit
`new Box[Int](7)` and the existing operand-driven inference for `new Box(7)`
work when the provider is in another file. The driver uses its own source AST
and the shared class/constructor relation; it never indexes a foreign source
arena. `SourceTypedIndex::constructor_instantiation` retains the exact callee,
allocation, original Poly binder, ordered arguments, concrete callable and
explicit/inferred origin. Enclosing failures roll back that evidence.
The allocation type and the substituted result may be equivalent without
sharing a `TypeId`. Type-only discovery has no source site; at a written explicit
`New`, an arity mismatch retains its counts in the positioned
`ConstructorTypeArgumentArityMismatch` error instead.

`SourceTyper::type_application_function` also inspects a unique public primary
constructor with one required ordinary clause and already known owner arguments.
It ignores current operands and does not commit the current application. Generic
constructor evidence supplies the concrete callable; widening the constructor
TermRef alone is insufficient. Raw generic unfinished operands cannot establish
an instantiation. This remains a bounded frontend contract; it does not add
backend generic erasure or expected-type constructor inference.


## Inspect explicit method type applications

`SourceTyper::explicit_type_application_candidates` accepts the original
`TypeApply` and its same-session lexical context. It projects the written type
arguments once, then checks each accessible method's receiver-adapted leading
Poly binder. `ExplicitTypeApplicationCandidate` retains the canonical method,
receiver type, ordered argument IDs and either the substituted callable or a
typed `OverloadRejection`. Monomorphic candidates, type-arity mismatches and
bound violations are independently observable. Unsupported bound checks fail
conservatively instead of eliminating a possibly competing method.

This inspection does not check value operands, choose a winner or record a
checked callee/type-application mapping. Use a disposable method inspection
driver for recovered input and copy the returned types before releasing its
store. Successful inspection can retain semantic allocations and checked
receiver expressions; failures follow the ordinary expression rollback
contract. The supported reference shapes are bare names and stable selected
receivers, including generic source receivers. It does not perform eta expansion
of overloaded method values.


A complete positional value application uses the same prepared candidates and
the existing applicability/specificity ranking. The selected typed reference,
explicit `TypeApply` and `MethodInstantiation` retain the original method,
receiver-adapted binder, ordered arguments, concrete callable and `Explicit`
origin. Value operands are typed once for the overload set. Failure rolls back
all call mappings and instantiation evidence; retries use the same session.
Named explicit overloads support the first strict required ordinary clause. Standalone
overloaded type applications without value operands retain
`OverloadedTypeApplicationDeferred` rather than choosing an eta-expanded value.


Applicable overrides are filtered after explicit instantiation using the existing
owner/type checks. Rejected methods cannot hide applicable inherited methods:
a monomorphic child overload does not erase the generic base selected by `[Int]`.
The shared preparation also prevents a generic override from contributing a
second provisional row for its overridden base declaration. Written argument
IDs are shared between candidate records; checked evidence boxes only the
selected argument list.

A single explicit generic source method with one strict ordinary required value
clause accepts named arguments. The existing named binding retains written-to-formal
order and the original authenticated TypeApply instantiation. Argument labels
use declaration names after type substitution; invalid labels, duplicates and
value mismatches retain typed errors and follow expression rollback.

Single-method named calls can also infer the leading type arguments. Constraints
use formal slots while operand types remain in written order. The inferred
TypeApply and instantiation are retained alongside the same named permutation;
bounds and inference failures remain typed and roll back the expression.


Named generic overload calls bind labels against each candidate separately.
Inference uses that candidate's formal slots while operand types remain in
written order; explicit applications reuse the prepared concrete signatures.
Candidate-local name, value and bound failures remain typed rejections. Error
argument positions refer to written order and parameter positions to declaration
order. The supported ordinary clause requires all strict parameters; missing
ordinary operands are not supplied as contextual witnesses.

## Cooperative interruption

[`SourceTyper::controlled`] creates a [`ControlledSourceTyper`]. Its signature
and body operations distinguish `dotty_core::AnalysisError::Cancelled` from
`Failed(TyperError)`. It polls a shared `AnalysisControl` during recursive
completion, type syntax, expression traversal and transaction entry/commit.
Cancellation restores the existing store/resolver, local state, diagnostics,
typed-arena and binding checkpoints. Earlier committed operations remain valid.
Read them through `state()` or consume the retained output. To retry on the same
driver, call `into_uncontrolled()` and install a fresh control; the old token
remains cancelled. All IDs keep their original session/arena obligations.

The `AnalysisCancelled` variant of `TyperError` carries the signal through
internal helpers; controlled public methods return it in the outer operational
branch. It has no source site or diagnostic code and is never generated by the
ordinary uncontrolled API. Cancellation is separate from source errors and
`BlockedOn`. It does not interrupt blocking resolver/caller code and supplies no
wall-clock deadline or stable checkpoint count. Existing recursion/fuel limits
still apply. A cancelled `try_complete_signature_into` also restores the caller's
binding destination; its controlled path snapshots that index before publication.
