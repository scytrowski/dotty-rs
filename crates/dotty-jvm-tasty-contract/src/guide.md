## Check an emitted class-file link against a TASTy header

This example constructs a synthetic pair with the same UUID and checks the
byte-level link. The empty ASTs section is only a structural container; the
pair does not establish Scala interoperability or semantic ABI agreement.

```rust
use dotty_classfile::classfile::{ClassFile, ClassFileBuilder, ClassFileVersion, Reader, TastyLinkId};
use dotty_tasty::tasty::{
    EncodedSection, Header, NameTableBuilder, RawName, TastyFileBuilder,
};
use dotty_jvm_tasty_contract::validate_classfile_tasty_link;

let uuid = [7; 16];
let mut names = NameTableBuilder::new();
let asts = names.intern(RawName::Utf8("ASTs".into()))?;
let tasty = TastyFileBuilder::new(Header {
    major_version: 28, minor_version: 9, experimental_version: 0,
    tooling_version: "contract example".into(), uuid,
}, names.finish()?)
.with_section(EncodedSection::raw(asts, Vec::new()))
.encode_validated()?;
let mut builder = ClassFileBuilder::new(
    "example/Answer", ClassFileVersion { major: 65, minor: 0 },
)?;
builder.tasty_link(TastyLinkId::from_bytes(uuid))?;
let bytes = builder.encode()?;
let class = ClassFile::decode(&mut Reader::new(&bytes))?;
validate_classfile_tasty_link(&class, &tasty)?;
# Ok::<(), Box<dyn std::error::Error>>(())
```

For semantic agreement, use [`validate_jvm_tasty_class`] and the whole-batch
validators with plans borrowing the same store, source roots, and typed arena.
A UUID match alone says nothing about owners, descriptors, parameter order,
member completeness, or body identity. Plan receipts retain input borrows;
owned artifact checks operate on the actual emitted bytes and exact paths.

Private primitive Int/Boolean/Long/Float/Double fields may be val or var. The
semantic declaration, planned JVM field and metadata must agree on owner,
ordered identity, exact initializer root, descriptor and mutability. Immutable
fields require JVM PRIVATE | FINAL; mutable fields require PRIVATE without FINAL.
Neither shape permits STATIC or synthesized property accessors. Immutable
same-batch reference fields still require their separate canonical class proof.
Primitive initializer copies retain the exact typed root of a direct earlier
private field read; initialization order and current-this receiver evidence are
validated by the producer plans before the shared ABI proof.

Failures are [`JvmTastyContractError`] values. The checks do not mutate plans,
encode missing artifacts, write files, or broaden the audited overlap between
JVM and semantic TASTy producers. Same-slot IDs from another compilation
session cannot be authenticated, so the single-session requirement remains a
caller obligation.

Ordinary Int/Boolean/Long/Float/Double locals and pattern bindings retain exact declaration and
symbol identities across both plans. Ordinary bindings must also agree on
mutability; pattern proofs include their original case and scope. A shared
Integer verifier category does not make an Int local a valid Boolean binding.
The multi-class artifact audit distinguishes these primitive locals, including
expected-Unit wrappers, from reference-local factory Blocks. Primitive Blocks
still undergo the recursive sibling-call audit and canonical stack-map checks;
reference locals continue to require their dedicated receipts.

Exhaustive Boolean matches retain their original typed cases in both plans.
Both producers authenticate full unguarded Boolean coverage before accepting a
missing final fallback; the JVM may close the residual failure edge without
changing the TASTy patterns. Guards alone and Int verification tags do not prove
Boolean coverage. Supported results and canonical case binding proofs are unchanged.

Unary primitive constructors use exact I/Z/J/F/D descriptors and distinct
constructor-owned formals. A same-batch factory forwarding its one canonical
method formal must invoke the matching constructor with iload/lload/fload/dload
as appropriate. The post-encoding checker authenticates NEW, DUP, the typed
argument load, INVOKESPECIAL owner/name/descriptor and ARETURN. Int/Boolean share
a verifier family but retain different descriptors; Long/Double share width but
retain different kinds. Existing reference constructor paths remain separate.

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
