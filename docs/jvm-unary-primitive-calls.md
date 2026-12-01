# One-primitive-argument sibling calls

The later [literal argument contract](jvm-literal-call-arguments.md) also permits
primitive literal operands while preserving this formal-only subset's bytes.

The later [binary call contract](jvm-binary-primitive-calls.md) extends this
subset to two direct primitive arguments while preserving unary artifact bytes.

Extend the existing paired noarg sibling call contract with one exact primitive
argument forwarded from the caller's own parameter. Inputs are Int, Boolean,
Long, Float and Double; results are those five types or Unit. The unique public
concrete source target has one plain parameter clause and no type parameters.

The receiver is a caller reference formal, with exactly one additional primitive
formal in either order, or an existing private immutable unary constructor-injected
field. Field callers retain support for unused primitive formals and mixed widths.
Transparent parentheses around the call retain the same typed method-body root.

Calls are direct method bodies. Literal/computed/local/ascribed/parenthesized
arguments, conversions, boxing, extra arguments, new receiver or construction
forms, nested sibling calls, result discard and adaptation remain excluded.
Existing noarg and specialized local-receiver (Int)Unit setter output must retain
its exact name order, bytes and UUIDs. Constructor and dual-reference receipts
retain their independent contracts.

Validation authenticates every original source/typed edge, caller and callee
formal identity, exact target signature, receiver/argument slots, load category,
Methodref/Fieldref, typed return and stack/local bounds. Failed validation is
read-only and returns no partial complete batch. Reuse the current session stores
and existing adapters; no frontend dependencies belong in dotty-jvm.

The regression matrix spans five inputs, six results and six existing receiver/
source forms. Release evidence must consume actual public Rust paired output on
JDK 21 and pinned Scala 3.9.0, including isolated from-TASTy reconstruction and
unchanged original hashes. Scala-produced reference fixtures alone are insufficient.

The implemented matrix covers 180 combinations. Another 120 encoded caller
checks each reject nine independent instruction, slot, target or bound mutations
(1,080 corruptions), including valid constant-pool entries naming wrong targets.
Missing source edges and callee-owned formals cannot impersonate caller formals.
Validation and projection limits fail without mutating the canonical session;
class reordering and renaming preserve identity, and repeated output is identical.
The existing noarg fingerprints and Int/Unit setter fixture remain unchanged.

The eleven-class fixture contains 115 ordinary methods and exercises all thirty
input/result signatures. Java and Scala clients each run 1,124 checks against
original public Rust paired output and separately rebuilt from-TASTy classes
(4,496 checks), including mixed-width caller slots, reversed formals, exact-once
effects, shared aliases, independent instances and null receivers. Long extrema
and equal low 32 bits, signed zeros, subnormals, infinities and NaNs retain their
expected semantics; non-NaN floating results use raw-bit comparisons. All 22
original class/TASTy hashes remain unchanged. Reconstruction receives isolated
sidecars and the Scala runtime, without original classfiles on its classpath.
The existing strict expression target carries this gate; no new CI target or
shard is introduced. Compatibility is semantic/executable, not scalac byte identity.
