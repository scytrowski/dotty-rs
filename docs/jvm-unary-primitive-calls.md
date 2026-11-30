# One-primitive-argument sibling calls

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
