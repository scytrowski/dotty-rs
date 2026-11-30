# Private mutable numeric fields in JVM and TASTy

Reference: Scala 3.9.0 revision `777528f19a58e794c9954a42f433373472ec57f8`,
TASTy 28.9.0 and JVM class-file major 65. Base main: `b7274b1caf`.

## Scope and increments

Extend initialized private mutable class-body fields with canonical Long, Float
and Double types. Require an explicit primitive type and a directly matching
numeric literal initializer. Preserve existing Int/Boolean field contracts.
Reads and assignments use implicit current `this` or explicit unqualified `this`;
explicit-this writes also complete the existing Int/Boolean assignment path.

1. Freeze this contract, a compact Scala reference and first paired rejections.
2. Validate numeric field kinds and literal initializer identity, type and value.
3. Complete numeric field reads/writes and explicit-this SELECT/ASSIGN projection.
4. Verify real source-to-paired output, exact descriptors, frames, identities,
   effects, limits and deterministic single/batch output.
5. Require actual Rust originals and independently rebuilt from-TASTy Java/Scala
   consumers; update docs and run repository/JDK/existing strict TASTy gates.

Numeric fields compose with existing locals, assignments, ascriptions, If/Match
values, loops, ordinary returns, primitive discard, numeric call arguments and
Unit-returning setter calls. Same-spelled fields, parameters and locals retain
separate canonical identities. Preserve exact Long values and floating bits,
including signed zero; arguments and RHS effects evaluate once in source order.
An exception preserves preceding writes and prevents the failing and later writes.

TASTy retains class-owned VALDEF with PRIVATE/LOCAL/MUTABLE, existing numeric type
syntax and literal forms, and name-bearing SELECT reads/writes under ASSIGN.
Implicit and explicit receivers retain QUALTHIS and THIS respectively. JVM
lowering already supplies exact J/F/D fields, getfield/putfield and category-two
Long/Double stack/local widths; no frontend or JVM production extension is needed.

The later [primitive-val increment](jvm-tasty-primitive-vals.md) completes numeric
val fields. Constructor parameter types/accessors, computed or
field-dependent initializers, public/protected/private[this]/lazy/volatile fields,
cross-instance/inherited/super/static fields, reference fields, numeric arithmetic,
comparison, conversion, widening and boxing remain outside this increment.
Keep canonical source/typed identity, exact member order, read-only validation,
work/depth limits and typed rejection without a partial complete artifact pair.

## Reference and acceptance

The looped independent Java/Scala clients run 310 checks per execution, covering
constructor literals and independent instances, raw primitive values, field/formal/
local shadowing, If/Match assignments, loops, calls, returns/discard, RHS effects
and partial state before an exception. The reference is Scala-produced evidence.
Producer acceptance separately consumes actual Rust artifacts, runs clients on
originals and Scala's from-TASTy classes under Java 21 verification, and requires
unchanged original hashes. Retain only four field declarations and five complete
semantic method excerpts, not full raw dumps or generated binaries. Reuse the
existing strict `jvm_tasty_expressions` target and all 38 strict targets/four shards.

## Implemented verification

The 34-method fixture and looped independent Java/Scala clients pass 310 checks
on each producer. Actual Rust originals and independently rebuilt from-TASTy
classes pass all four consumer executions, including exact primitive values,
constructor state, independent instances, name shadowing, conditional/loop writes,
ordered RHS effects and partial state before an exception. Original hashes remain
unchanged. The reference retains four field declarations and five method excerpts.

Ten regressions reuse the existing strict expression target. They assert exact
field flags and J/F/D descriptors, getfield/putfield targets and complete accessor
instructions, source-ordered constructor stores and raw literal bits, exact
category-two temporary/stack-map entries, compositions, deterministic single/batch
output, missing source edges, read-only limits and unsupported boundaries.
Five focused class-state regressions additionally cover 15 literal forms and
values, six initializer/metadata corruptions per type, val/constructor/unsafe
initializer boundaries, exact SELECT/ASSIGN receiver and formal references, and
locals/formals retargeted to fields. No production frontend or JVM changes were
needed; generic class-state type/literal projection also remained sufficient.

The complete strict expression target has 75 tests. A local serial run with
pinned Scala 3.9/JDK 21 passed in 54.96 seconds. The measured estimate changes
without adding targets, rebalancing shards or regenerating historical baselines.

The later [field initializer increment](jvm-tasty-field-initializer-reads.md) adds
direct copies of earlier initialized private primitive fields for val/var.

The later [unary constructor extension](jvm-tasty-unary-primitive-constructors.md)
adds one Boolean/Long/Float/Double input and exact parameter-to-field copies,
including direct-formal same-batch `new` calls; other constructor bounds remain.
