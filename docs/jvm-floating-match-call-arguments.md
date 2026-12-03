# Floating-selector matches in primitive call arguments

Base main: `c446bb42bc0876d54f32a57938571d7707843a37`. Reference Scala 3.9.0
revision `777528f19a58e794c9954a42f433373472ec57f8`, TASTy 28.9.0, JVM major 65.

Standalone Float/Double selector matches already work in both outputs. Extend
the existing primitive sibling-call argument preflight and bytecode audit to
accept them, reusing canonical match validation, lowering and TASTy encoding.

## Increments

1. Reproduce the gap with a standalone control and the identical call argument.
2. Admit same-family finite floating literal/alternative prefixes, optional
   Boolean guards and a final unguarded plain wildcard. Authenticate fstore/fload
   or dstore/dload, exact literal bits/indexes, fcmpl/dcmpl and ifeq/ifne tests.
3. Cover all five primitive argument results, Unit callees, receiver and argument
   layouts, nested values, exact frames/bounds, malformed plans and limits.
4. Execute real Rust pairs and isolated from-TASTy output with independent Java
   and pinned Scala clients, then run repository and mandatory interoperability gates.

Evaluate the selector once. All hits in an alternative share one guard/body;
a false guard skips the entire case, even when both signed zeros match.
Runtime equality treats signed zeros equally and NaN never matches a literal;
the final wildcard accepts NaN and infinities. Source/type/TASTy validation
preserves exact raw floating bits independently of runtime equality. Float
temporaries occupy one local slot, Double two; comparisons consume two/four
stack slots. Sibling operands reuse temporaries; nested paths retain their
high-water mark. Preserve canonical IDs, source bindings, order, deterministic
bytes, read-only validation, existing limits and no partial artifacts.

Existing Int/Long/Boolean argument forms retain their scope. No floating
arithmetic, numeric conversions, mixed-family patterns, NaN/infinity patterns,
binders, typed/wildcard alternatives, guarded final wildcards, parenthesized
standalone literal patterns or general argument blocks/locals/returns/calls
are added. No frontend or type-model changes are required.

## Regression and interoperability evidence

Seven expression regressions cover 720 result/receiver/layout/composition forms,
ten Unit callee forms, 32-literal alternatives, deterministic class/TASTy bytes,
exact FLOATCONST/DOUBLECONST zero sign bits, original alternatives and guards.
Three previously rejected floating-selector examples move to positive coverage.
A focused contract unit test verifies compact one/two-slot temporary reuse.

In 120 layouts, descriptors, selector stores/loads, every comparison and hit/miss/
guard destination, shared result joins, stack/local bounds and entire independently
specified StackMapTable payloads are authenticated. 13,050 independent instruction,
bound, pool-value and frame corruptions reject read-only. Padding forces floating
constant indexes above 255 for early-hit and final-miss tests. Another focused
corruption changes only a constant's zero sign bit, preserving numeric equality
and JVM verification category. Missing source bindings, malformed typed plans,
limits and exclusions retain focused rejection coverage.

The fixture reuses frozen 4,128-check Java/Scala clients and adds independent
2,240-check edge clients. Coverage includes both receiver forms, both argument
positions, all five primitive values, Unit callees, wide formals, signed zeros,
NaNs, infinities, finite extrema, subnormals, adjacent values, guard/case order,
state, preserved fallback values and null/exception precedence. NaN checks use
classification rather than imposing payload preservation. Actual Rust pairs and
isolated from-TASTy output each pass all four clients: 25,472 checks total with
-Xverify:all, original hashes unchanged. The producer receipt is
`floating_match_arguments`. Independently compiling the source with pinned Scala
confirms all four clients' expectations. This is semantic/runtime compatibility,
not byte equality with Scala's lowering.

```sh
DOTTY_CLASSFILE_REQUIRE_JDK=1 DOTTY_REQUIRE_SCALA_TASTY_CONSUMER=1 cargo test --test jvm_tasty_expressions floating_match_call_arguments --locked -- --nocapture --test-threads=1
```

The existing expression target remains mandatory in the JDK job and strict shard 3.
Retain all 38 strict targets, four assignments, historical baseline and unrelated
estimates. Remeasure only the complete serial expression target and derived totals.

All general repository checks pass locally with Rust 1.98.1 and JDK 21:
9,163 workspace tests (57 existing ignored), 71 all-feature doctests, the
standalone compiler client (149 passing across 20 targets, 12 existing ignored),
formatting, frontend boundaries, Clippy/rustdoc with warnings denied, workflow/
strict-inventory/timing checks and git diff --check. The mandatory JDK gate runs
1,147 tests across six targets with no ignored tests and required external checks.

The full strict expression target passed 281 tests in 694.13 seconds locally
with pinned Scala/JDK and serial libtest execution under concurrent full-gate load.
Only its measured estimate and derived totals change. Local tests use
opt-level=1/debug=0; this is a validation timing, not a performance comparison.

All 38 strict targets passed across the four unchanged assignments: 540 tests,
no ignored tests. The three focused follow-ups, the expanded 1,647-test JVM
gate (20 targets, no ignored tests) and the aggregate all pass. All sixteen
producer receipts and original artifact hashes match their recorded expectations.

Final same-family typed wildcards were subsequently added by the
[typed match fallback contract](jvm-typed-match-fallbacks.md).
