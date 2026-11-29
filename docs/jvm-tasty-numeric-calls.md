# Same-class numeric calls in JVM and TASTy

Reference: Scala 3.9.0 revision `777528f19a58e794c9954a42f433373472ec57f8`,
TASTy 28.9.0 and JVM class-file major 65. Base main: `a33d44daa5`.

## Scope and increments

Extend the existing same-class Int/Boolean call path with canonical Long, Float
and Double parameters and results. Public methods have explicit monomorphic
results and one plain value-parameter clause, including `()`. Preserve mixed
parameter order and implicit current `this` or explicit unqualified `this`.

1. Pin a compact Scala reference and reproduce the missing producer shape.
2. Extend shared target/argument validation and numeric-value call routing.
3. Emit exact primitive signed names and existing SELECTin/APPLY trees.
4. Verify compositions, exact JVM kinds/slots, effects, identity and limits.
5. Consume actual Rust originals and independently rebuilt from-TASTy artifacts;
   update documentation and run existing repository/JDK/strict TASTy gates.

Supported calls compose with existing primitive locals, assignment, ascriptions,
If/Match values and selectors, guards, loops, ordinary local Return and primitive
discard/expected-Unit adaptation. Normally completing arguments evaluate once,
left to right. Preserve callee effects, exceptions and short-circuit behavior.
Long and Double each occupy two physical JVM slots but have distinct kinds;
Float is distinct from the one-slot Int/Boolean verifier family.

Validation borrows exact canonical stores/roots, checks every source/typed call
edge and preserves read-only failure, recursion/work limits and deterministic
output. No partial complete artifact pair escapes on failure. Existing Int
contextual calls and bounded source-reference factories retain their contracts.

New cross-class/inherited/super/private/getter/inferred-result/curried/contextual,
by-name/default/varargs/polymorphic calls, Unit/reference call signatures, numeric
arithmetic/comparison/conversion/widening/boxing and returns inside call arguments
are excluded. Existing independent JVM support is unchanged.

## Reference and acceptance

The fixture runner uses the pinned semantic reader rather than its broken raw
signed-numeric printer. It retains only five complete decompiled method excerpts.
Java/Scala clients loop over signed Long extremes and values beyond Int, floating
signed zeros, subnormals, greatest finite values, infinities and NaNs. Non-NaN
results are compared by exact bits; NaNs by classification, without promising
arbitrary runtime payload preservation.

Reference generation is Scala-produced evidence. Producer acceptance separately
consumes original Rust .class/.tasty files and runs Java/Scala clients on both
originals and Scala's from-TASTy classes, with Java 21 verification enabled.
Original hashes must remain unchanged. Reuse the strict `jvm_tasty_expressions`
target; do not add another shard or store full raw oracle dumps.
