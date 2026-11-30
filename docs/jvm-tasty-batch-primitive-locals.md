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
