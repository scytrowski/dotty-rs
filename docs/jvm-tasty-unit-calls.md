# Same-class Unit calls in JVM and TASTy

Reference: Scala 3.9.0 revision `777528f19a58e794c9954a42f433373472ec57f8`,
TASTy 28.9.0 and JVM class-file major 65. Base main: `d4db5fa18b`.

## Scope and increments

Accept public monomorphic methods with explicit Unit results and one plain
value-parameter clause, including `()`. Arguments retain the existing Int,
Boolean, Long, Float and Double subset and source parameter order. Calls use
implicit current `this` or explicit unqualified `this`.

1. Freeze a compact pinned Scala reference and reproduce current rejection.
2. Validate Unit results, ordinary applications and Unit If composition.
3. Emit exact scala.Unit signed result names and existing SELECTin/APPLY trees.
4. Verify source-to-paired output, descriptors, frames, effects, identity and limits.
5. Consume actual Rust originals and independently rebuilt from-TASTy artifacts;
   update documentation and run existing repository/JDK/strict TASTy gates.

Calls compose with block statements/tails, primitive-valued enclosing methods,
If with and without else, Int matches, loops, ordinary local returns, Unit
ascriptions and terminating recursion. Existing normally completing primitive
argument expressions retain their supported forms. Unit If dispatch uses the
existing flow validator instead of the legacy Int-only branch join.

Unit results have descriptor V, leave no operand value, and require neither
POP/POP2 nor boxing. Mixed `(IJZFD)V` calls retain physical argument widths;
Unit branch joins have empty operand stacks. Arguments evaluate once from left
to right; an exception prevents later arguments and callee effects.

Validation borrows canonical stores and exact typed roots; every source/typed
edge, receiver, target and parameter order remains authenticated. Preserve
read-only failure, deterministic output, recursion/work limits and failure
without a partial complete artifact pair. Existing bounded reference factories,
local-receiver Unit calls and Int contextual calls retain their contracts.

New Unit parameters/locals, boxing, cross-class/inherited/super/private/getter/
inferred-result/curried/contextual/by-name/default/varargs/polymorphic calls,
returns inside arguments and numeric field/arithmetic/conversion extensions are
excluded. Scala's Unit formal uses scala.runtime.BoxedUnit, distinct from a V
result. No production JVM or frontend extension is anticipated.

## Reference and acceptance

The small fixture and looped independent Java/Scala clients exercise five
primitive argument kinds, no-argument calls, control flow, effects, exceptions,
virtual dispatch and floating signed zeros/subnormals/extremes/infinities/NaNs.
Reference generation is Scala-produced evidence. Producer acceptance separately
consumes actual Rust .class/.tasty files and runs Java/Scala clients on originals
and Scala's from-TASTy classes under Java 21 verification. Original hashes must
remain unchanged. Keep only five complete semantic oracle excerpts and reuse
the existing strict `jvm_tasty_expressions` target.
