# Short-circuit call arguments

Research on main `5953f08a6b` found 192 ordinary and 96 exception-focused source
programs accepted by standalone JVM emission and rejected by paired JVM/TASTy
validation. JDK 21 executed 6,240 checks on those classes; separately compiled
pinned Scala 3.9.0 sources passed the same expectations. The 180 previous
comparison argument controls and 16 standalone short-circuit expression controls
already passed paired emission. These are baseline observations, not new paired
or from-TASTy acceptance evidence.

Admit canonical Boolean && and || within the existing direct one/two-argument
same-source sibling calls. Compose with supported Boolean !, &, |, ^, ==, != and
Int arithmetic/comparisons over exact literal, caller-formal and private
current-this field leaves. Retain the existing receiver forms, caller arities,
exact signatures and primitive/Unit results. General If/Block/Match/local/nested-
call arguments, widening and general by-name parameters remain excluded.

1. Pin the source regression and scope.
2. Reuse semantic validation and TASTy projection; extend the bounded shape
   preflight and canonical short-circuit bytecode audit.
3. Test operator/binding identity, both conditional targets, branch polarity,
   exact stack/local/frame bounds, limits and read-only artifact rejection.
4. Execute independent Java/Scala consumers on actual Rust pairs and isolated
   from-TASTy output, preserving original hashes.
5. Update public documentation and run repository/JDK/pinned Scala gates.

The audit must consume the left Boolean before auditing RHS code. Both ifeq
(for &&) or ifne (for ||) targets reach the same skip block; goto reaches the
exact join. Normal and skipped paths materialize the appropriate 0/1 values.
The relative stack peak is max(left peak, right peak, 1); the enclosing call adds
its receiver and earlier arguments, including category-two values. Audit RHS
bytes structurally even when execution would skip them. Reuse the canonical CFG
StackMapTable audit and existing depth/node budgets. No new frontend semantics,
standalone JVM lowering or TASTy wire representation is needed.

Reference: Scala revision `777528f19a58e794c9954a42f433373472ec57f8`, TASTy 28.9.0,
class-file major 65 and [JVMS 21 conditional instructions](https://docs.oracle.com/javase/specs/jvms/se21/html/jvms-6.html#jvms-6.5.if_cond).
