# Primitive locals in multi-class JVM/TASTy output

Reference: Scala 3.9.0 revision `777528f19a58e794c9954a42f433373472ec57f8`,
TASTy 28.9.0, class-file major 65. Base main: `0e1d46504187772adbdf08a9858db594aa9c551a`.

## Scope and increments

1. Reproduce the public batch boundary and pin this contract.
2. Register ordinary Int/Boolean/Long/Float/Double locals in both batch plans
   using the original typer bindings, preserving symbols, declarations and scopes.
3. Distinguish primitive Blocks from reference-local factory receipts during
   encoded-artifact validation without weakening recursive sibling-call checks.
4. Cover existing assignments, control flow, local returns, expected-Unit
   adaptation, mixed-width slots/frames, shadowing and existing constructor batches.
5. Require Java/Scala consumers of original Rust artifacts and isolated Scala
   `-from-tasty` output, deterministic output, malformed-plan rejection and CI.

The increment makes the existing single-class primitive-local subset available
through `with_paired_jvm_tasty_batch_plan` and `emit_paired_jvm_tasty_batch`.
It adds no frontend semantics or JVM instructions. Local declaration/reference
identity comes from the same source session, never from spelling or allocation
order. Existing bounded reference-local proofs remain mandatory for references.

New pattern binders, primitive locals as constructor operands, arbitrary
reference-local flows and new initializer/return forms are excluded. The existing
single-class rejection of an Int-valued If whose two branches return their own
Int local is also unchanged; supported control flow remains covered independently.

Research on the base tested 110 ordinary-local variants: all passed standalone
JVM emission, 109 passed single-class paired emission, and none passed public
batch paired emission. Canonical manual plan assembly passed 49 complete pairs;
60 more reached the reference-factory classifier, and one hit the existing Int
branch join boundary. These are bounded regression observations, not general
Scala support claims. Pinned Scala and JDK 21 consumers independently verified
the feasibility of existing local wire/code generation.

## Implemented producer and acceptance

The batch coordinator collects ordinary primitive bindings from
`SourceTyper::typed_local_binding_at`, filtered by canonical method owner and
primitive or primitive-constant type. JVM locals retain their typed declaration
order; TASTy receives the same source declaration, symbol, typed declaration and
lexical scope. Existing reference receipts remain a separate source of evidence.
No symbol or type store is reconstructed or mutated during validation.

The encoded reference-factory classifier excludes canonically validated primitive
locals before comparing its reference-specific Block shape. This also handles
expected-Unit wrappers. The caller still recursively audits sibling invocations;
the exclusion does not authorize calls or bypass artifact/link/ABI/frame checks.

Fourteen focused tests in the existing `jvm_tasty_expressions` target cover
explicit/inferred immutable and mutable locals, fields, assignments, same-class
calls, nested/sibling scopes, parameter/field shadowing, loops, literal/wildcard
matches, returns, expected-Unit adaptation and existing unary forwarding factories.
Assertions include exact I/Z/J/F/D descriptors, load/store/return instructions,
mixed-width local slots, full loop frame offsets and verifier types, local TASTy
VALDEF/MUTABLE/direct targets, fresh-session determinism, reordered/renamed classes,
forged JVM/TASTy bindings, limits and read-only failure. Unsupported constructor,
reference-local and sibling-initializer shapes remain explicit failures.

The seven-class fixture has independent 212-check Java and Scala clients. They
execute original Rust bytes and separately rebuilt `-from-tasty` classes with
`-Xverify:all -ea`. The Scala reader receives only copied sidecars when rebuilding;
original class files are absent from that classpath. Original artifact hashes
must remain unchanged. Signed zero, NaN, infinity, subnormals and large Long values
are compared by raw bits where appropriate. The checked-in oracle is a compact
Scala-produced reference excerpt and provenance receipt, not a binary baseline.

```sh
python3 tests/fixtures/jvm_tasty_batch_primitive_locals/run.py
DOTTY_CLASSFILE_REQUIRE_JDK=1 DOTTY_REQUIRE_SCALA_TASTY_CONSUMER=1 cargo test --test jvm_tasty_expressions batch_primitive_locals --locked -- --nocapture --test-threads=1
```

Use the pinned offline oracle's `SCALA39_ROOT`, `JAVA_HOME` and
`COURSIER_MAVEN_ROOT`; put the JDK 21 executables on PATH. The existing mandatory
JDK and strict Scala jobs already include this target; no new target or shard is
introduced.

All local workspace checks passed: 8,821 tests (57 existing ignored) and 46
all-feature doctests, with Clippy/rustdoc warnings denied, frontend boundary
checks and the mandatory JDK 21 verifier gate. The serial strict expression
target passed 117 tests in 294.42 seconds under concurrent full-gate load. Its
timing is updated without changing the 38-target inventory or shard assignment.
