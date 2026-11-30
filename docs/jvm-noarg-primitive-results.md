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
