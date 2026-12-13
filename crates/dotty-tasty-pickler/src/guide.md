## Project canonical builtin references

Projection can be used separately from full class emission. This example
produces a structural type fragment for the current session's Int, Long, Float and Double types.

```rust
use dotty_core::{Definitions, SemanticStore, SourceId, SourceSemanticIndex};
use dotty_tasty_pickler::{EncodingContext, ProjectionLimits};

let mut store = SemanticStore::new();
let definitions = Definitions::bootstrap(&mut store);
let index = SourceSemanticIndex::new();
let mut context = EncodingContext::new(
    &store, &definitions, &index, SourceId::from_index(0), ProjectionLimits::default(),
)?;
let int = context.lower_type(definitions.int)?;
let long = context.lower_type(definitions.long)?;
let float = context.lower_type(definitions.float)?;
let double = context.lower_type(definitions.double)?;
let fragment = context.finish(&[int, long, float, double])?;
assert!(fragment.ast.address(float).is_some());
assert!(fragment.ast.address(double).is_some());
assert!(fragment.ast.address(long).is_some());
assert!(fragment.ast.address(int).is_some());
assert!(!fragment.ast.bytes().is_empty());
# Ok::<(), Box<dyn std::error::Error>>(())
```

All IDs, source indexes, definitions, and source-to-typed bindings must belong
to the same canonical session. A mutating projection failure poisons its
[`EncodingContext`]; discard it and start a fresh context. Validation borrows
semantic state and does not modify caller stores, arenas, or files. Work
limits reject the operation rather than truncating output.

For complete supported classes, validate a [`PicklePlan`] or
[`ClassStatePicklePlan`], then call the corresponding receipt's `pickle`
method. Preserve class-member and parameter order and exact typed RHS roots.
[`PickledTasty`] owns complete bytes for its supported subset.
[`DeclarationSkeleton`] and the mutable-local fragments intentionally omit
parts of bodies and must not be published as completed artifacts. Structural
validation and successful Rust decoding alone do not prove Scala ABI or
consumer compatibility; the pinned Scala oracle validates supported producer
shapes independently. This crate performs no filesystem publication.

## Bounded primitive expressions

Complete plans can preserve Int/Boolean/Unit/Long/Float/Double ascriptions as TYPED nodes and
Int/Boolean/Long/Float/Double-selector matches as MATCH with ordered CASEDEF nodes. Matches support
Int/Boolean/Unit/Long/Float/Double results and require a final unguarded irrefutable
case unless unguarded Boolean cases cover both values with an unguarded final case;
guards and canonical Int/Boolean/Long binders follow the contract below. Extractors remain
unsupported. Int `&` and equality/inequality between Int
operands use Scala 3.9 signed primitive selections. Source Any equality symbols
remain canonical; only their validated Int application is specialized to the
Scala Int wire signature. Boolean infix `&`, `|`, `^`, `==` and `!=` instead
use their own canonical Boolean member identities and `(Boolean): Boolean`
signatures. Both operands evaluate once in source order, preserving effects and
exceptions; `&&`/`||` retain short-circuit behavior. These expressions compose
with existing value blocks, locals, conditions, guards, matches and supported
Unit adaptations. Ordinary Int locals use exact source/typed/symbol/scope
bindings, including declarations whose Int type was inferred by the typer.

Guarded Int/Boolean/Long/Float/Double matches preserve optional guards as the final CASEDEF child, after
pattern and body. Pattern bindings arrive through
`SourceTypedBindings::pattern_value_bindings`, using the exact source/typed,
symbol and case-scope tuple from the frontend. The producer emits BIND labels
and direct symbol references, validates visibility independently per case, and
rejects missing, duplicate, stale or cross-case binding evidence without store
mutation. The subset includes variable roots and explicit bindings over Int/Boolean/Long
literals or wildcards, with a final unguarded irrefutable case or complete
unguarded Boolean coverage as described below.

Same-type primitive patterns retain TYPED nodes, explicit unqualified Int/Boolean/Long/Float/Double
type syntax and any outer BIND. A source `n: Int` maps to a typed Bind around a
synthetic `Typed(_, Int)`; validation authenticates the identifier-to-Bind and
type-tree edges without inventing source mappings for synthetic nodes. Explicit
`n @ (_: Int)` has its own genuine inner mappings. Boolean, Long, Float and Double forms follow the same
rules. These patterns are irrefutable only without a guard and must then be the
final case. Typed alternatives, reference tests and selectors beyond
Int/Boolean/Long/Float/Double remain unsupported.

Local returns are supported in explicitly typed ordinary Int/Boolean/Unit/Long/Float/Double
methods. RETURN references the exact current method declaration. A bounded
read-only flow validator separates normal completion from a proven local exit;
it does not interpret arbitrary Nothing-typed expressions as supported returns.
Blocks, If, While and Int/Boolean/Long/Float/Double matches retain their source/typed bindings, including
the typer's checked Unit adaptation for an If without else. Bare return uses the
actual synthetic Unit value already supplied by the typer. Non-local targets,
returns in lambdas/local definitions and reference results remain
outside this producer subset.


## Bounded Long method values

Ordinary single-clause methods may use canonical Long parameters/results and
full signed 64-bit constants, including mixed Int/Boolean/Long formal order.
Long locals may be inferred or explicit, immutable or mutable. Supported If,
While, Int/Boolean/Long/Float/Double-selector Match and local Return paths preserve canonical source/typed
identity, exact values and case scope. A Long return targets the same current
DEFDEF as other local primitive returns. No scalar value is supplied for a
proven returning path. Long singleton case binders retain LONGCONST types and
registered direct references; reads authenticate ownership and case visibility.

Long constructor parameters, arithmetic and conversions remain outside
this producer slice. Private Long fields follow the field contract below. Same-class calls with Long arguments/results follow the
primitive call contract below. Interoperability requires consuming original Rust
artifacts with Scala 3.9 and executing both original JVM output and from-tasty output; the
Scala numeric raw printer is not used as the value oracle.

## Literal alternative patterns

Int/Boolean/Long/Float/Double matches also preserve literal alternatives as nested ALTERNATIVE nodes.
Validation checks every original source/typed child edge, literal payload,
constant type, source order and span, with the existing expression budgets.
Parentheses retain their real source bindings. Guards remain the final CASEDEF
child after its one pattern and body. Nested alternatives and duplicates are
supported; wildcards or bindings inside alternatives, bindings around them and
selectors other than Int/Boolean/Long/Float/Double are rejected. No semantic-store mutation or partial complete
artifact escapes validation failure.

## Bounded floating method values

Single-clause ordinary methods support canonical Float/Double formals/results,
mixed Int/Boolean/Long/Float/Double parameter order, explicit or inferred locals,
assignment and existing If/While/Int-match/local-return flow. Builtins are
validated on use without imposing unused floating identities on older plans.
FLOATconst/DOUBLEconst payloads use exact raw bits, including signed zero.
Unsuffixed decimal/exponent source nodes retain their original Number binding;
validation bounds the spelling before conversion and checks the same finite f64
bits produced by the typer. Suffixed literals retain their exact Constant bits.

Constructor parameters, arithmetic, comparison, widening and boxing
remain unsupported in this paired producer slice. Private mutable Float/Double
fields follow the field contract below. Same-type Long/Float/Double expression ascriptions
preserve the original TYPED nodes without runtime conversion. Independent JVM
support does not expand this contract. Runtime NaN checks establish classification;
raw codec bit preservation does not promise payload fidelity through arbitrary
JVM execution. Failed validation is read-only and emits no partial complete file.

Floating selectors preserve same-family FLOATCONST/DOUBLECONST patterns,
ordered ALTERNATIVE children and canonical typed wildcard/binder wrappers.
Literal singleton binders retain raw-bit constant types and registered direct
references. Validation distinguishes positive and negative zero even though
runtime matching treats them as equal. Every floating match requires a final
unguarded irrefutable case; no NaN/infinity stable patterns, widening or general
exhaustivity analysis is introduced. Source singleton zero cases rejected by the
frontend remain rejected. The pinned Scala oracle checks original Rust output
and separately rebuilt from-TASTy output; a Rust round trip alone is insufficient.

## Boolean-selector matches

Boolean selectors reuse the existing MATCH/CASEDEF structure with literal
TRUEconst/FALSEconst patterns, BIND declarations and nested ALTERNATIVE nodes.
Selectors may be literals, formals, visible canonical pattern bindings or the
already supported Boolean condition expressions. Case bindings are visible only
within their guard/body, including inner matches; repeated spelling never merges
symbols or scopes. Constant-selector binder types retain their exact Boolean
singleton payload. A final unguarded irrefutable case may be omitted when validated
unguarded cases cover both Boolean values and the last case has no guard. Coverage
is collected during the same bounded source/typed pattern validation; guard-bearing
cases contribute no guaranteed values. Original cases, alternatives and BIND targets
are retained in TASTy, with no synthetic fallback. Partial matches, singleton-only
coverage, cross-class Boolean-returning calls and typed/extractor patterns remain
unsupported. Complete paired output checks declaration/symbol/case/scope agreement
with the JVM local plan.

## Ordinary Boolean locals and values

Initialized method-local `val`/`var Boolean` use exact source-typer declaration,
symbol and scope proofs with explicit or inferred canonical type syntax. Visible
reads use TERMREFdirect targets; mutable declarations carry MUTABLE and their
assignments retain ASSIGN with the exact local target. Boolean If/Block values,
Int comparisons, negation, short-circuit effects and existing Int/Boolean matches
compose with ordinary locals, loop conditions, guards and primitive method
results. Lexical visibility is restored after blocks and branches. Repeated names
in sibling scopes and parameter shadowing preserve distinct declaration identity;
general nested same-name ordinary-local shadowing remains excluded.

Local returns retain their existing supported statement/result positions.
Proven all-returning Boolean matches can retain the typer's singleton type for an
unreachable binder tail. Returns inside initializer/assignment operands,
conditions, guards and short-circuit operands remain unsupported. Complete output
requires read-only body validation and exact ordinary-local agreement with the
JVM plan; failure exposes no partial artifact. The pinned Scala gate consumes
original Rust TASTy and executes independently rebuilt from-TASTy classes.

## Primitive statements and Unit adaptation

Already supported Int/Boolean/Long/Float/Double expressions can appear as
non-final block statements and While bodies. Canonical expected-Unit adaptations
retain their BLOCK with one original statement and synthetic UNITCONST tail.
Validation authenticates the complete wrapper, exact source mapping, types and
spans before temporarily allowing its original-child edge. Descendant bindings,
local/case scope and traversal budgets remain checked; validation is read-only.
Primitive-valued While bodies retain their actual typed tree and wire shape.

This includes Unit method bodies, supported If/Match branches, ascriptions and
local returns while preserving evaluation order, exceptions and existing operand
restrictions. Reference discard, boxing, new arithmetic and new call/field
signatures remain unsupported. Scala 3.9 consumes original Rust artifacts and
executes both original and independently rebuilt from-TASTy output.

## Boolean operator output

The five eager/equality operators above reuse APPLY and signed SELECTin nodes
with the original receiver/RHS and scala.Boolean owner. They do not use the
Any-to-Int equality specialization. Validation checks canonical metadata and
signatures, exact source/typed edges, prefix/type agreement and local/case scope
before complete output. Mutated selections, exhausted limits and missing proofs
reject read-only without a partial artifact. Deterministic output is checked for
single-class and batch plans; pinned Scala 3.9 consumes original Rust artifacts
and separately rebuilds their TASTy with independent Java/Scala execution.

This remains the existing infix subset: explicit operator application syntax,
universal/reference equality, boxing and cross-class Boolean calls are unsupported.
Singleton case binders may supply RHS values; using such a binder as an operator
receiver remains a source-typer limitation. Unit-valued If expressions, including
literal-only branches and an omitted else, use the existing Unit flow validator.

## Same-class primitive calls

Ordinary public source methods may call planned methods of the same class with
one plain parameter list, including `()`, canonical Int/Boolean/Long/Float/Double
parameters and a result from that set or Unit. Implicit current `this` and explicit
unqualified `this` retain QUALTHIS and THIS respectively under signed SELECTin/APPLY. Parameter signatures
keep their original order; arguments retain their exact source/typed bindings.
Canonical method/class/formal identity is checked before encoding.

Calls compose with supported operators, locals, assignments, ascriptions, If/Match
values, guards, selectors, loops, Unit discard and ordinary local returns. Arguments
evaluate once in source order; callee effects and exceptions remain observable,
including around eager and short-circuit operators. Validation borrows the original
session and retains scope, work/depth limits and failure without partial output.

Existing Int contextual calls and bounded reference factories keep their contracts.
New cross-class, inherited/super, private, inferred-result, parameterless-getter,
curried/contextual, by-name/default/varargs and polymorphic shapes are excluded.
Unit results retain scala.Unit signed names and ordinary APPLY trees, compose with
Unit-valued branches, blocks, loops, ascriptions and local returns, and produce
no operand value on the JVM. Unit parameters/locals and boxing remain unsupported.
This does not add new reference call signatures, numeric arithmetic or conversions.
Long/Double calls retain distinct two-slot kinds; Float retains its one-slot kind.
Pinned Scala 3.9 checks actual Rust originals and separately rebuilt from-TASTy classes with
independent looped Java/Scala consumers.

## Private numeric fields

Class-state plans support ordinary private Long/Float/Double val/var fields
with explicit types and directly matching numeric literal initializers, or direct
reads of earlier initialized private fields of the same primitive type. Both
`field` and unqualified `this.field` are supported for Int/Boolean/Long/Float/Double
val/var sources and destinations. The copy is a constructor-time snapshot, checked
in canonical source member order. Preserve
exact constant values and floating bits, including signed zero and subnormals;
unsuffixed decimal/exponent Double literals retain their bounded source spelling.
Immutable fields omit MUTABLE in TASTy and cannot be assignment targets.
A single plain Boolean/Long/Float/Double constructor input may initialize fields
of its exact primitive type; existing Int constructor clauses retain their bounds.
Template and constructor parameter identities remain separate. Unary same-batch
factories may pass their exact method formal to `new Input(value)`; signed
constructor selections retain that primitive type. New arities, accessor/default/
contextual parameters and computed constructor arguments remain unsupported.
Existing Int/Boolean fields retain their initializer contracts.

Numeric reads and writes use exact planned field symbols through implicit current
`this` or explicit unqualified `this`. Assignment results are Unit. A same-named
method formal remains distinct from the field in `this.value = value`; visible
locals and parameters cannot be retargeted to fields by spelling. Read-only
validation authenticates every source/typed edge, metadata, owner, receiver,
literal and member order before existing VALDEF/SELECT/ASSIGN projection.

Fields compose with supported locals, ascriptions, If/Match values, loops,
ordinary returns, primitive discard, numeric arguments and Unit setter calls.
The producer retains limits, determinism and rejection without partial output.
Computed and self/forward initializers, new visibility/modifier forms,
cross-instance fields and numeric conversion/arithmetic remain unsupported.
Pinned Scala 3.9 consumes actual Rust originals and independently rebuilds their
TASTy, with Java/Scala execution and unchanged original bytes.

Direct same-source sibling calls with one empty plain parameter clause support
canonical Int/Boolean/Long/Float/Double/Unit results. Receivers retain the existing
sole reference formal or private immutable unary constructor-injected field
shape. Transparent parentheses and unused primitive formals on field callers
remain supported; nested sibling calls, argument extensions and value discard
remain outside this contract. Signed TASTy selections retain the exact result
and target owner. The paired artifact audit checks the exact Methodref, Fieldref,
typed return, result stack width, and caller parameter local layout. The separate
Int-specific dual-reference and constructor receipts are unchanged.

Direct sibling calls may take one or two exact Int/Boolean/Long/Float/Double
arguments, each a primitive literal, a direct caller formal, a private current-this
primitive field read, or canonical Int arithmetic/bitwise conjunction over Int
literal/formal/field leaves. The binary operators +, -, *, /, % and & may nest,
with transparent parentheses inside a computed argument.
Boolean prefix ! and infix &, |, ^, && and || trees over Boolean literal/formal/field
leaves are supported too. Int <, <=, >, >=, ==, != and Boolean ==, != may
compose with these trees; comparison inputs retain their exact primitive category
and the callee receives Boolean. Short-circuit RHS evaluation is preserved; its
relative stack peak is max(left peak, right peak, 1), with the receiver and earlier
arguments included by the call audit. Both conditional targets and the join are
authenticated, alongside the canonical StackMapTable payloads. Parentheses around
computed trees and within them
are transparent; primitive leaf parentheses follow the contract below.
The unique public source callee has one plain clause of the same primitive types and a primitive
or Unit result. The receiver is an existing immutable injected field or one
reference caller formal. A unary caller may have zero or one primitive formal;
a binary caller may have zero through two, with the reference in any position.
Field callers retain unused primitive formals. Ordered operands retain distinct
source/typed leaves, including repeated symbols or literal values. Whole-call
parentheses are transparent; local operands, other computed expressions, conversions and
new nested calls remain excluded.

Nested parentheses around primitive literal, caller-formal and current-this field
arguments are also transparent for Int, Boolean, Long, Float and Double. Each
source wrapper keeps its exact typed binding and source identity, consumes source
depth/items and descends to the genuine leaf before that typed root is visited.
Retain its original literal bits, symbol, category and paired leaf span checks.
No wrapper is manufactured in the typed tree or TASTy; code, stack/local bounds,
frames and evaluation order equal the unwrapped operand. Computed operands retain
their existing paths and exclusions. See the parenthesized leaf argument contract.

If arguments produce exact Int/Boolean/Long/Float/Double values; their conditions
and branches recursively use the bounded operand subset, including nested If.
Both branches retain the callee's exact category; widening, boxing, local returns
and general Block/local/nested-call arguments and other Match shapes are excluded. Existing IF
projection is reused, with canonical callee parameter types even for singleton
results. The conditional audit checks both targets and uses max(condition peak,
then peak, else peak), including the receiver and earlier arguments at each join.

Explicit unqualified Int/Boolean/Long/Float/Double argument ascriptions compose
with those bounded operand trees, including nested wrappers and If conditions/
branches. Source/typed wrappers, TypeTrees, exact primitive categories and callee
signatures remain canonical. Each original wrapper is retained as TYPED in TASTy;
the JVM audit checks the wrapper and TypeTree, then audits the operand without
extra instructions, conversion or stack growth. Depth/item budgets still apply.
Qualified/aliased/generic/singleton type syntax and Unit/reference arguments are
outside this extension.

Int masks use the canonical scala.Int.& identity and iand, separately from
Boolean eager conjunction despite the shared opcode. Both operands run in source
order exactly once; Int & never short-circuits, including a zero left operand.
Masks compose with arithmetic, ascriptions, comparisons, Boolean logic and If
conditions/branches, including conditions of all five primitive call categories.
The relative stack peak is max(left peak, 1 + right peak), with receiver/earlier
arguments accounted for by the enclosing call. Other Int bitwise/shift operators,
Long operators, conversions and new call/receiver shapes remain excluded.

Boolean match arguments retain opposite unguarded literals,
or a Boolean literal with an optional guard followed by an unguarded plain wildcard.
Int/Long/Float/Double selectors admit ordered cases of exact same-family numeric literals or nested literal
alternatives, each with an optional Boolean guard, followed by one unguarded plain
wildcard. Repeated literals
retain their order: a false guard continues at the next case, which may test the
same literal. Alternative hits share one guard/body; a false guard skips the
entire case. A selected body skips all later cases and joins the result.
Selectors, guards and primitive bodies compose with existing bounded operands,
including nested supported primitive-selector matches. Original patterns/order/guards remain in
MATCH/CASEDEF/ALTERNATIVE. Parentheses within alternative patterns preserve original
source bindings. The JVM audit checks every early-hit/final-miss edge, signed
pattern constants and push widths
(including ldc_w), one selector store, every next-case/guard edge, the shared result
join, stack peaks and local-slot high-water marks. Long selectors preserve all
64 bits with lconst/ldc2_w and lcmp/ifeq/ifne, reserving two temporary local slots.
Each Long verification entry occupies two slots and serializes without an extra
Top continuation. Nested guards/bodies reserve
distinct slots; sequential arguments and case arms reuse them. Case counts remain
bounded by the existing expression/node and output limits; allocation is checked
before following case IDs. Numeric matches without a wildcard, guarded final wildcards,
wildcard prefixes, binders, other typed patterns, other selector
families and general blocks/locals/returns/nested calls in arguments remain excluded.
The empty-statements case-body wrapper retains its bounded handling. Float/Double
selectors use fstore/fload or dstore/dload and fcmpl/dcmpl with ifeq/ifne, reserving
one/two local slots and two/four comparison stack slots. Finite literal patterns
preserve raw bits in validation and TASTy; runtime equality equates signed zeros
and never matches NaN to a literal. The final wildcard accepts NaN and infinities.
Floating operators, conversions and non-finite patterns remain excluded. See the
floating match argument contract in the repository docs.

A final unguarded typed wildcard may replace the plain fallback: `_: Int`,
`_: Boolean`, `_: Long`, `_: Float` or `_: Double`, matching the selector's exact
canonical family. A single such case is also exhaustive. Its selector is still
evaluated and stored once before the body, even if unused; no runtime type test,
cast, boxing or conversion is added. TASTy preserves the original pattern TYPED,
type tree and wildcard with their genuine source bindings. Existing literal/
alternative prefixes and guards retain their limits. Guarded same-family typed
wildcards may also precede the final case. False guards continue at the next case;
selected bodies skip every remaining guard/case. Guard-only prefixes emit no
literal comparison or selector reload. Their stack peaks reflect actual selector,
guard and body evaluation. Ordered Boolean prefixes share this bounded path;
only unguarded literals contribute to exhaustive coverage. Original pattern TYPED
children, guards and bindings remain authenticated. Plain wildcard prefixes
`case _ if condition => body` also use this path for all five primitive selectors.
The wildcard must carry the selector's canonical primitive type, with its original
source binding; it adds no literal comparison or selector reload. Its guard
contributes no exhaustiveness coverage. It may mix with existing literal/typed
prefixes and end in a plain/typed fallback or proved exhaustive Boolean literals.
Boolean `true`/`false` literal alternatives also work in argument matches,
including nested/parenthesized groups, duplicates and optional guards. Preserve
original ALTERNATIVE structure and bindings; test literals in source order and
enter the shared guard/body once per case. False guards skip the whole case.
Only unguarded literals contribute to Boolean coverage. A final unguarded
alternative may close proved coverage; a single alternative covering both values
is also supported. The selector still evaluates/stores once. A proved closing
alternative adds no pattern comparison, and a sole exhaustive alternative needs
no branch frames of its own; the audit uses its actual stack peak. Numeric alternatives keep
their final-fallback requirement. See the Boolean alternative argument contract.

A single unguarded plain wildcard also works: `selector match { case _ => value }`.
Authenticate its exact canonical Int/Boolean/Long/Float/Double pattern type and
original source/typed bindings. Evaluate and store the selector once even when
unused, preserving exceptions and argument order before the callee invocation.
It adds no pattern test, conversion or match-branch frame; composed selectors and
bodies keep their own control flow/frames. The actual stack peak, one/two-slot
temporary and sibling-slot reuse match the existing same-family typed case. TASTy
keeps the original IDENT wildcard, with no manufactured TYPED wrapper or binder.
Guarded sole/final cases remain excluded. See
the single wildcard argument contract in the repository docs.

Parentheses around supported primitive patterns are transparent, including nested
literal and plain wildcard wrappers. Every source wrapper retains its genuine
binding to the canonical typed pattern and is charged against depth/item limits.
No wrapper node is manufactured in TASTy and no extra JVM instruction, temporary
or frame is introduced. Existing typed wildcard/alternative wrappers keep their
rules; guards and exhaustiveness are unchanged. See the parenthesized match
pattern contract in the repository docs.

Empty-statements block values also work in primitive call arguments, including
nested genuine blocks around existing operands. Preserve each original BLOCK and
result edge, source/typed bindings and canonical result type. A block adds no JVM
instruction, temporary or frame; its child retains its evaluation, exceptions,
stack peak, local high-water mark and control flow. Every wrapper consumes node
and depth budgets, including during TASTy projection. Statements, declarations,
assignments, local returns and new nested calls remain excluded. See the empty
block argument contract.

Empty source blocks elided by expected-Boolean completion also work in supported
conditions, guards and Boolean operands. Each wrapper keeps its exact source
binding/span and consumes source depth/items before following its result to the
same canonical typed root. Preserve genuine typed BLOCKs, including retained
guard roots around elided inner wrappers; manufacture no additional typed/TASTy
block. Code, bounds and frames equal the corresponding unwrapped condition.
Nonempty source wrappers and new operand/call families retain their restrictions.
See the Boolean block wrapper contract in the repository docs.

Canonical unqualified Int/Boolean/Long/Float/Double/Unit ascriptions also work
around the whole result of an existing zero/one/two-argument sibling call.
Preserve every original TYPED/TypeTree and the same Apply/receiver/argument IDs.
Only the method's genuine TYPED result edges are followed; a Block, branch,
local initializer, return or argument does not gain a new call position.
Signature admission and body validation use the same canonical result root;
the artifact audit charges wrappers/TypeTrees and validates the exact call
beneath them with unchanged code, bounds and frames. Unit requires a void
callee and adds no result adaptation. Other type syntax and receiver/operand
families retain their restrictions. See the ascribed call result contract in
the repository docs.

Empty numeric source blocks elided by expected-value completion also work around
existing Int/Long/Float/Double leaves, including nested primitive ascriptions in
bounded sibling-call arguments. Authenticate every wrapper/result binding and
source identity, and charge source depth/items before validating the canonical
expression once. Preserve genuine typed BLOCKs; aliases add no typed/TASTy node
or JVM instruction, local or frame. Statements and new computed-operand shapes
retain their restrictions. See the numeric block wrapper contract in the
repository docs.

Binders, unguarded wildcard prefixes, typed/wildcard alternatives, guarded
final cases and qualified/aliased types remain excluded.
See the guarded typed/wildcard match argument contracts in the repository docs.

Literal values and singleton types are authenticated against the original source,
including raw numeric spellings and floating bits. Existing numeric validators
and constant projection are reused. The encoded audit checks each actual local
load, exact current-this field owner/name/descriptor, constant push or Int arithmetic
or Boolean opcode, recursive stack peaks, pool
tag/value/index width, receiver, Methodref/Fieldref, typed return and exact stack/local bounds. Legacy constructor and local
receiver receipts retain their separate scopes; failures remain read-only.

Injected reference receivers may coexist with private primitive fields initialized
by exact literals. Their constructor audit preserves source field order, the
original template/derived alias identity, literal bits and category-two stack
widths. Other companion initializer shapes remain unsupported for that receiver.

Boolean call operands reuse canonical operator IDs and existing expression
validation/projection. Their audit requires iand/ior/ixor and, for !, the exact
iconst_1/ixor suffix. Negation needs a relative stack peak of at least two;
previous arguments, including Long/Double values, remain on the stack. Equality,
comparisons, short-circuit logic and other operand control flow remain excluded
from this direct-call slice.
