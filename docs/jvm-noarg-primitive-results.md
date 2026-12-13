# Same-source no-argument primitive results

This increment extends the existing paired JVM/TASTy `()Int` call contract to
`()Boolean`, `()Long`, `()Float`, `()Double`, and `()Unit`.

The receiver is either the sole reference formal of the caller, or an existing
private immutable reference field injected through a unary constructor. The
field form retains support for unused primitive caller formals, including wide
and mixed signatures. Transparent source parentheses retain the same meaning.
The target is a unique public concrete source method with one plain empty
parameter clause and its canonical result type.

No additional receiver syntax, arguments, overloads, inheritance, type
parameters, contextual clauses, reference results, value discards, nested
cross-class calls, or construction shapes are included. The separate historical
Int-specific constructor and dual-reference contracts remain bounded as before.

The TASTy signed selection must describe the exact result and no parameters;
its owner is the target class. JVM calls must retain the canonical owner, name,
and descriptor, the precise receiver load and typed return, and exact stack and
caller local bounds. Failed validation publishes no paired artifacts. Existing
Int and one-Int-argument Unit setter name interning must remain unchanged.

Validation uses the real public batch producer, a six-result/seven-form matrix,
malformed encoded artifacts, JDK 21 verification, and the pinned Scala 3.9.0
consumer, including isolated `-from-tasty` reconstruction. A structural Rust
round trip alone does not establish interoperability.

The regression matrix covers 42 accepted source shapes. The encoded audit
checks I/Z/J/F/D/V descriptors, ireturn/lreturn/freturn/dreturn/return, stack
bounds of one or two slots, and local layouts including unused Long and mixed
I/Z/J/F/D formals. Forged result/receiver identities and 216 encoded mutations
are rejected without modifying the canonical session. Renaming/reordering
classes preserves binding identity; repeated emission is deterministic.

The compact `jvm_tasty_noarg_results` fixture emits eleven real Rust class/TASTy
pairs. Its Java consumer performs 428 checks with mandatory JDK verification.
The pinned Scala gate executes both Java and Scala clients against original
Rust classes and separately reconstructed classes, for 1,712 checks per run.
Reconstruction receives only isolated TASTy sidecars and the Scala runtime;
SHA-256 receipts confirm that all 22 original artifacts remain unchanged.
The clients cover exact-once state changes, aliases and independent instances,
Unit effects, null receiver exceptions, Long extrema and equal low 32 bits,
Boolean values, signed zero, subnormals, infinities and NaNs. Floating comparisons
use raw bits except that NaNs are checked by classification.

Existing frozen Int and `(Int)Unit` setter fixtures remain the byte-identity
regression gate. The new result families do not extend the separate frozen
constructor/dual-reference contracts. Compatibility here is semantic and
executable; Rust output is not claimed to be byte-identical to scalac output.

One-primitive-argument forwarding is subsequently covered by
[the unary sibling call contract](jvm-unary-primitive-calls.md); its argument
and caller-signature extensions are separate from this noarg contract.

Canonical primitive/Unit ascriptions around a whole sibling-call result are
subsequently covered by [the result ascription extension](jvm-ascribed-call-results.md).
