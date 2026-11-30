# Unary primitive constructors in JVM and TASTy

Reference: Scala 3.9.0 revision `777528f19a58e794c9954a42f433373472ec57f8`,
TASTy 28.9.0, JVM major 65. Base main: `a07e628e7d`.

## Scope and increments

Complete a single plain primary constructor input of canonical Boolean, Long,
Float or Double type alongside the existing Int path. Private primitive val/var
body fields may read the exact constructor-owned parameter, including repeated
reads and composition with existing earlier-field snapshots. Single-class and
whole-source paired output must agree. Same-package source-batch factories may
forward their one exact method parameter through `new Input(value)`.

1. Pin this bounded contract, compact Scala reference and current rejection.
2. Validate primitive constructor parameters and exact parameter-to-field reads,
   retaining distinct class-template and constructor-owned parameter identities.
3. Complete primitive PARAM/type syntax, unary signed constructor selections and
   direct-formal argument validation, including exact cross-producer ABI loads.
4. Verify canonical identity, constructor/field ABI, source order, snapshot and
   instance behavior, limits, failure without partial output and determinism.
5. Consume actual Rust originals and independently rebuilt from-TASTy artifacts
   with Java/Scala clients, update public docs and run repository/JDK/Scala gates.

Existing multi-Int declarations and bounded reference constructor paths retain
their contracts. New multiple/mixed/curried/contextual/default/by-name/varargs
parameter forms, val/var accessor parameters, Unit/new primitive families,
literal/computed/ascribed constructor arguments and primitive local operands,
nested/helper constructor extensions, arithmetic/conversions, reference fields
and new visibility/inheritance remain outside this increment. Existing batch
primitive-local restrictions remain in place.

## Evidence and acceptance

The source fixture has five primitive-input classes and a five-method factory.
Each input initializes immutable and mutable fields, including a prior-field
snapshot and a same-named method formal. Looped independent Java/Scala clients
perform 930 checks: 35 inputs, Long extremes, floating signed zeros/subnormals/
finite extremes/infinities and NaN classification, copied state, mutation and
instance independence, reflected field finality/types and constructor signatures.
Arbitrary NaN payload preservation is not promised.

Template PARAM and constructor PARAM retain distinct canonical identities. The
former uses primitive TYPEREF with PRIVATE/LOCAL; the latter uses IDENTtpt.
Factory APPLY/NEW/SELECTin carries the exact signed scala.Int/Boolean/Long/Float/
Double constructor parameter and source class result. JVM constructors return V
and retain I/Z/J/F/D descriptors, with category-two Long/Double loads and slots.
Scala-generated reference bytes characterize the wire and runtime behavior;
producer acceptance must separately use actual Rust .class/.tasty artifacts and
Scala from-TASTy classes, with unchanged original hashes and JDK 21 verification.
Reuse existing strict targets and compact source/semantic excerpts, without
binary fixtures or full compiler dumps.

## Implemented verification

Class-state and method-only tests cover all five primitive inputs, distinct
binder owners/addresses, primitive PARAM syntax and exact initializer references.
Corruption cases reject substituted parameter/signature/template types, prefixed
or foreign-owner initializer targets, wrong names/spans/bindings and expanded
non-Int arities, without mutating the session.

The paired expression target covers exact field flags/descriptors, constructor
stores, unary factory Methodrefs and typed loads, signed TASTy parameter names,
fields-only and unused inputs, repeated copies, same-named method formals,
renamed/reordered batches and fresh-session determinism. Missing Apply/Select/
New/type/argument edges and forged caller formals fail before complete output.
Post-encoding checks reject both wrong argument loads and wrong constructor
Methodref descriptors for every primitive. Ordinary JDK execution and the pinned
Scala gate use the same fixture: each independent client passes 930 checks on
actual Rust originals and on independently rebuilt from-TASTy classes, both for
one-session batches and for input classes compiled independently through the
single-class API and consumed by the checked factory. Original hashes remain unchanged. Existing strict target inventory and shard assignments
are retained; no new frontend or JVM lowering representation is introduced.


The final 103-test expression target, including both source paths in the new
Scala producer gate, passed serial libtest execution in 246.45 seconds while
other release checks ran concurrently. The timing manifest records this sample
without changing the 38-target inventory or four shard assignments. Estimated
aggregate test time is 33.99 runner minutes and the maximum shard estimate
is 10.64 minutes; this is not a controlled performance comparison.
