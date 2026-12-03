# Long-selector matches in primitive call arguments

Base main: `97242c9a459ad866a6d8c46fb5251dc58f8e50b5`. Reference Scala 3.9.0
revision `777528f19a58e794c9954a42f433373472ec57f8`, TASTy 28.9.0, JVM major 65.

At the recorded base, standalone JVM/TASTy matches already supported Long
selectors and literal alternatives, while the primitive sibling-call argument
preflight and bytecode audit admitted only Int/Boolean selectors. This increment
extended that path for Long, reusing canonical match validation, JVM lowering
and TASTy encoding.

## Increments

1. Reproduce the gap with a standalone control and an argument containing exact
   Long patterns, alternatives, optional Boolean guards and a final wildcard.
2. Admit bounded Long selectors and ordered Long literal/alternative cases. Audit
   two-slot selector temporaries, lstore/lload, exact long constants, lcmp and
   ifeq/ifne hit/miss tests before the existing shared guard/body and result join.
3. Cover all five primitive results, receivers, argument positions, nested values,
   exact slots/frames/bounds, malformed plans, budgets, determinism and all 64 bits.
4. Execute actual Rust pairs using independent Java/pinned Scala clients before
   and after isolated from-TASTy rebuilding; document and run the complete gates.

Evaluate the selector once. Alternative hits share one guard/body; a false guard
skips the entire case. Preserve literal bits, original case/alternative order and
source/typed bindings in TASTy. Selector temporaries occupy two local slots and
retain a high-water mark across nested paths; sibling paths may reuse slots.

The final case remains an unguarded plain wildcard. Existing Int and Boolean
argument forms retain their scope. No numeric conversion or Long operator trees are
added. Reference selectors, binders, typed/wildcard alternatives,
guarded final wildcards, parenthesized standalone literal patterns and general
argument blocks/locals/returns/calls remain
excluded. Existing arity, operand, depth, node and output limits remain mandatory;
validation is read-only and publishes no partial artifacts.

## Regression and interoperability evidence

Seven expression regressions cover 360 category/receiver/layout/composition forms,
five Unit callee forms, a 32-literal alternative, nested selectors/guards/bodies,
exact Long TASTy constants/alternatives/guards and deterministic class/TASTy bytes.
The newly valid old Long-selector negative moves explicitly to positive coverage.
A focused contract-unit test verifies compact lstore/lload, a relative stack peak
of four and two-slot temporary reuse between consecutive operands.

In 60 layouts, assertions authenticate descriptors, selector stores/loads, lcmp,
every hit/miss/false-guard destination, shared result joins and stack/local bounds.
The entire StackMapTable payload is compared with independently specified full
frames, including carried receivers/arguments, Long/Double formals and a single
Long entry for each two-slot temporary. 6,735 independent byte/bound/Long-pool/frame
corruptions reject. A 140-method padding example forces constant indexes above 255;
17 further instruction/index/target/upper-word corruptions reject, including a
changed Long value with the same verification category and unchanged low 32 bits.
Four missing selector/pattern/leaf/guard bindings, twelve malformed typed plans
and item/depth-budget failures reject read-only. Exclusions retain negative tests.

The fixture reuses frozen independent Java/Scala clients. It covers both receivers,
compact and ordinary Long temporary stores, wide formals, both argument positions,
all five primitive categories, Unit results, alternatives, guard/case fall-through,
defaults, signed extrema, raw floating bits, state and null/exception precedence.
Selectors 4294967296L and 4294967297L must not alias 0L and 1L; the latter has a
mismatching dividing guard that must remain skipped. Pinned Scala source compilation
independently confirms client expectations. Actual Rust pairs and isolated
from-TASTy output each pass both clients: 4,128 checks per run, 16,512 total with
-Xverify:all, original hashes unchanged. The receipt is `long_match_arguments`.
Compatibility is semantic/runtime rather than byte equality with Scala's lowering.

```sh
DOTTY_CLASSFILE_REQUIRE_JDK=1 DOTTY_REQUIRE_SCALA_TASTY_CONSUMER=1 cargo test --test jvm_tasty_expressions long_match_call_arguments --locked -- --nocapture --test-threads=1
```

The existing expression target remains mandatory in the JDK job and strict shard 3.
Retain all 38 strict targets, four assignments, historical baseline and unrelated
estimates. Remeasure only the complete serial expression target and derived totals.

All general repository checks pass locally with Rust 1.98.1 and JDK 21:
9,142 workspace tests (57 existing ignored), 70 all-feature doctests, the
standalone compiler client (147 passing, 12 existing ignored), formatting,
frontend dependency boundaries, Clippy/rustdoc with warnings denied, workflow/
strict-inventory/timing checks and git diff --check. The mandatory JDK gate runs
1,135 tests across six targets with no ignored tests and required external checks.

The full strict expression target passed 274 tests in 675.62 seconds locally
with pinned Scala/JDK and serial libtest execution under concurrent full-gate load.
Only its measured estimate and derived totals change. Local tests use
opt-level=1/debug=0; this is a validation timing, not a performance comparison.

All 38 strict targets passed across the four unchanged assignments: 533 tests,
no ignored tests. The three focused follow-ups, the expanded 1,628-test JVM
gate (20 targets, no ignored tests) and the aggregate all pass. All fifteen
producer receipts and original artifact hashes match their recorded expectations.

Float/Double selectors were subsequently added by the
[floating match argument contract](jvm-floating-match-call-arguments.md).
