# Two-primitive-argument sibling calls

The later [literal argument contract](jvm-literal-call-arguments.md) also permits
primitive literal operands while preserving this formal-only subset's bytes.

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
three classes and 136 ordinary methods. Scala-produced TASTy and standalone Rust
JVM success alone do not establish Rust TASTy interoperability.

The generated matrix covers 25 ordered input pairs, six results and six receiver/
source forms (900 cases). Each encoded caller rejects eleven independent byte,
slot, constant-pool target or bound mutations (9,900 corruptions). Separate tests
cover swapped and repeated actual occurrences, missing edges for either argument,
foreign callee formals, a reused typed leaf, deterministic output, reordered
classes and read-only limit failures. Existing noarg/setter and newly frozen unary
fingerprints remain unchanged.

Java and Scala clients use shared test harnesses and statically typed call sites
for all 25 input pairs. Each runs 11,032 checks against original public Rust paired
artifacts and independently reconstructed classes (44,128 checks total). They
check ordered stored operands, exactly-once effects, aliases, independent state,
null receivers, reference position, mixed-width unused formals, repeated/swapped
actuals and Unit. Values cover Int/Long extrema and equal low 32 bits, signed
zeros, subnormals, maximum finite values, infinities and NaNs. Boxed equality
preserves signed zeros and treats NaNs as equal. Client generics/boxing belong
only to the external test harness, not the supported source argument semantics.
All six original class/TASTy hashes stay unchanged. Reconstruction has only
isolated sidecars and the pinned Scala runtime on its classpath. This is semantic
and executable interoperability, not byte identity with scalac. The existing
strict expression target carries the gate, preserving all 38 targets and shards.
