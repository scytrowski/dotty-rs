# Two-primitive-argument sibling calls

Extend direct same-source sibling forwarding to exactly two arguments, each a
caller primitive formal (Int, Boolean, Long, Float or Double). The public concrete
monomorphic target has one plain parameter clause; its result is one of those
five types or Unit. Preserve actual argument order, including swapped operands
and repeated uses of one formal, while authenticating each source/typed leaf.

The receiver is an existing private immutable unary constructor-injected field,
or exactly one reference caller formal alongside one or two primitive caller
formals, in any position. Field callers retain unused primitive formals. Whole-call
parentheses retain the original typed method-body root.

Literal, computed, local, ascribed and parenthesized arguments, nested calls,
conversions, boxing, result adaptation, additional receivers and construction
forms remain outside this increment. Existing noarg, unary and local-receiver
setter artifacts retain their bytes and UUIDs. Constructor receipts remain
independent, including existing two-argument constructors.

Validation must prove ordered source/typed bindings, caller/callee ownership and
canonical signature identity. The encoded audit must match each primitive load
and receiver slot, field/method reference, return, exact local bounds and maximum
stack of 1 + width(first) + width(second). Failure is read-only and publishes no
partial batch. No frontend or JVM lowering redesign is needed.

Release evidence must use actual public Rust paired output, JDK 21, pinned Scala
3.9.0 and reconstruction from isolated sidecars. The research reference contains
three classes and 126 ordinary methods. Scala-produced TASTy and standalone Rust
JVM success alone do not establish Rust TASTy interoperability.
