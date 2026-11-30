# Private immutable primitive fields in JVM and TASTy

Reference: Scala 3.9.0 revision `777528f19a58e794c9954a42f433373472ec57f8`,
TASTy 28.9.0, JVM major version 65. Base main: `5362dc4746`.

## Scope and increments

Complete ordinary unqualified `private val` class-body fields with explicit
canonical Int, Boolean, Long, Float and Double types. Initializers are directly
matching literals, or the existing exact Int constructor parameter for an Int
field. Both single-class and whole-source paired output must support this slice.
Preserve the existing mutable primitive and immutable same-batch reference paths.

1. Pin this contract, a compact Scala reference and current paired rejections.
2. Extend numeric field validation to immutable fields with exact literal values.
3. Admit primitive vals in both source coordinators and the paired ABI validator.
4. Verify exact descriptors/private-final flags, source-ordered constructor-only
   immutable stores, canonical read targets, mixed val/var, rejection, limits and
   fresh-session single/batch determinism using the existing expression harness.
5. Consume actual Rust originals and independently rebuilt from-TASTy output
   with Java/Scala clients, update docs and run repository/JDK/strict TASTy gates.

Existing expression contexts may read these fields through implicit current
`this` or explicit unqualified `this`: locals, calls, If/Match, returns, primitive
discard, conditions and mutable-field RHS expressions. Same-spelled parameters
and locals retain separate canonical identities. Assignments to vals remain
rejected; no public getters or setters are synthesized by the paired producer.

JVM fields retain I/Z/J/F/D descriptors and PRIVATE | FINAL; initialization writes
occur only in the constructor. TASTy retains source-ordered class-owned VALDEF,
PRIVATE and LOCAL without MUTABLE. JVM FINAL does not imply a TASTy FINAL marker.
Reads use existing name-bearing SELECT and canonical source/typed field proofs.

New constructor parameter types/accessors, computed or field-dependent
initializers, new visibility/modifiers, lazy/volatile/static fields, new reference
field shapes, arithmetic, conversions and boxing remain outside this increment.
Retain exact session identities, root bindings, member order, read-only plan
validation, limits and typed rejection without partial paired artifacts.

## Reference and acceptance

The Scala-produced reference has seven vals and two vars. Independent looped
Java/Scala clients perform 327 checks each: Int constructor seeds, exact Long
extremes and floating bits, implicit/explicit reads, value/control contexts,
shadowing, independent instances, mixed mutable state and reflected field flags.
Reference generation proves Scala's own original and rebuilt behavior. Producer
acceptance must separately run the same clients on actual Rust originals and
Scala's from-TASTy output, under JDK 21 verification, with unchanged original
hashes. Keep five field declarations and five complete method excerpts, rather
than full raw dumps or generated binaries. Reuse the existing strict expression
target and the existing 38-target/four-shard gate.
