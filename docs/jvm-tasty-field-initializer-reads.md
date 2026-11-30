# Earlier private primitive field initializers in JVM and TASTy

Reference: Scala 3.9.0 revision `777528f19a58e794c9954a42f433373472ec57f8`,
TASTy 28.9.0, JVM major 65. Base main: `893b588975`.

## Scope and increments

Private class-body fields with explicit canonical Int/Boolean/Long/Float/Double
types may copy an earlier initialized private field of the same type through
`field` or unqualified `this.field`. Source and destination each allow val/var.
Both single-class and whole-source paired output support chains, methods
interleaved with fields, fields-only classes and the existing Int constructor
parameter feeding the first field.

```scala
class Counter(seed: Int):
  private var current: Int = seed
  private val initial: Int = this.current
  def reset(): Unit = current = initial
```

Each copy takes a value snapshot during construction. Later mutation of either
field cannot change the other, and instances retain independent state. Canonical
source member order, rather than symbol allocation or output-label reservation,
establishes earlier initialization. The validator's visited set includes the
current declaration, so that identity is explicitly excluded from readable targets.

1. Pin the bounded contract, Scala reference and current rejection.
2. Validate exact prior-field identities, source/typed edges, receiver, scope,
   primitive type and source order without mutating the session.
3. Verify paired emission, exact field ABI, constructor instructions and SELECTs.
4. Cover snapshots, independent mutation, fresh-session determinism, corrupted
   identities/edges, limits and rejection of incomplete single/batch results.
5. Run pinned Scala readers, independent Java/Scala consumers, documentation and
   repository/JDK/strict TASTy gates, then publish the reviewable PR.

The production change extends the existing pickler validator. Earlier fields
have already passed canonical source identity, private metadata, type and
initializer validation. Reads require an exact TermRef target in that validated
prefix, a current-class ThisType prefix and the original source spelling resolved
to that target. Explicit `this` also requires its exact binding, source span,
unqualified syntax and typed receiver class. The existing JVM GetField/PutField
lowering, source coordinators, ABI proof and TASTy SELECT projection are reused.
No new semantic model, output tag or frontend dependency is introduced.

Self/forward/cyclic reads remain outside this bounded backend contract. Pinned
Scala without safe-initialization checking can accept these sources; rejection
here does not imply invalid Scala syntax. Other-instance, inherited, qualified-this,
public/reference fields, computed initializers (including blocks/ascriptions),
new constructor parameter types/accessors, arithmetic/conversions and the existing
batch primitive-local boundary remain separate work.

## Verification

The fixture has 25 fields and 35 methods, with all four val/var combinations for
each primitive. Small tests independently cover both receiver forms for all 40
mutability/type combinations, chains, interleaved methods and fields-only classes.
Decoded JVM output checks I/Z/J/F/D Fieldrefs, private/final flags, no synthesized
accessors, source-ordered 20 constructor reads and 25 writes, and stack/slot widths.
Decoded TASTy checks class-owned VALDEFs, PRIVATE/LOCAL, MUTABLE only for vars and
name-bearing SELECT with QUALTHIS or explicit THIS.

The lowest-layer validator tests retain exact typed rejection for self/forward,
forged targets/prefixes/names, missing bindings, altered receiver syntax/types/spans
and reordered members. Paired tests also reject mismatched JVM initializer roots,
read-only validation/projection limits and unsafe second-class initializers before
any complete result is returned. Fresh sessions produce identical bytes.

Independent Java/Scala clients perform 2151 checks each on actual Rust originals
and Scala's independently rebuilt from-TASTy classes, for both source coordinators.
They cover seven Int seeds, Long extremes, floating raw bits, mutation/instance
independence, all reflected field types and privacy/finality. All executions use
JDK 21 with `-Xverify:all -ea`; original artifact hashes remain unchanged. The
Scala-generated reference and its compact semantic excerpts have separate pinned
provenance and establish reference behavior, rather than Rust producer acceptance.
The existing strict expression target carries these tests without new targets or
shard assignments.

The 92-test expression target completed in 230.59 seconds with serial libtest
execution while the other Scala groups and repository checks ran concurrently.
The timing manifest records that conservative sample without changing inventory
or shard assignments; it is not a controlled performance comparison. Estimated
aggregate test time is 33.73 runner minutes; the existing maximum shard estimate
remains 10.44 minutes.

The later [unary constructor extension](jvm-tasty-unary-primitive-constructors.md)
adds one Boolean/Long/Float/Double input and exact parameter-to-field copies,
including direct-formal same-batch `new` calls; other constructor bounds remain.
