# Typed primitive fallbacks in call-argument matches

Reference Scala 3.9.0 revision `777528f19a58e794c9954a42f433373472ec57f8`,
TASTy 28.9.0, JVM major 65. Base main: `b90ac82d955a50747fc8c4ffdf50a523649099b6`.

## Increments

1. Reproduce the gap between a standalone match and the identical call argument.
2. Admit final unguarded `_: Int`, `_: Boolean`, `_: Long`, `_: Float` and
   `_: Double` patterns for the selector's exact canonical family, including a
   single typed-fallback case. Reuse pattern validation, lowering and encoding.
3. Authenticate genuine pattern/source/type-tree edges, exact code and frames,
   selector slots, limits, deterministic output and read-only rejection.
4. Execute actual Rust pairs and isolated from-TASTy output with independent
   Java/pinned Scala clients; run repository and mandatory interoperability gates.

Only same-family unqualified primitive typed wildcards are added. The fallback
must be the last unguarded case. Existing literal/alternative prefixes and guards
keep their bounds, including the two-case Boolean contract. A lone typed fallback
is also exhaustive. Evaluate its selector once, preserving exceptions and argument
order, even when its value is unused. It requires a selector store and no runtime
type test, cast, boxing or conversion. TASTy retains the original pattern TYPED,
canonical type tree and wildcard with their genuine source/typed bindings.

Preserve one/two-slot selectors, nested temporary high-water marks, canonical IDs,
read-only validation, limits, determinism and rejection without partial artifacts.
Binders, guarded typed cases, typed alternatives, widening/subtype/reference tests,
qualified or aliased pattern types, general blocks/locals/returns/calls in arguments
and a lone plain wildcard remain excluded. Other existing argument shapes retain
their scope.

## Regression and interoperability evidence

Six expression regressions cover 1,200 composition/result/receiver/layout forms,
25 Unit callee forms and deterministic class/TASTy bytes. In 300 guarded-prefix
layouts, the complete code, bounds and StackMapTable payloads equal the existing
plain-wildcard control. In 50 single-case layouts, independently specified full
instruction sequences authenticate exact descriptors, selector evaluation/store,
primitive loads, return instructions, physical slots, stack/local bounds and the
absence of runtime type tests or StackMapTable frames. 785 independent code/bound
corruptions reject read-only.

The TASTy regression decodes the final pattern TYPED, wildcard and primitive type.
Fifteen missing pattern/type-tree/wildcard bindings, sixty malformed typed plans,
projection limits and excluded patterns reject read-only. A focused contract-unit
test authenticates all five typed families and charges both children against
node/depth limits before following stale IDs. Two old typed-fallback negatives
explicitly move to positive coverage.

The fixture reuses frozen 4,128-check and 2,240-check independent Java/Scala clients
and adds 140-check clients for single-case selectors in all five families. Actual
Rust pairs and isolated from-TASTy output each pass all six clients: 26,032 checks
total with -Xverify:all, original hashes unchanged. The producer receipt is
`typed_match_fallbacks`. Independent pinned Scala source compilation separately
confirms the expectations. Coverage includes primitive/Unit results, both receiver
forms and argument positions, wide formals, signed zeros, non-finite selectors,
state and exception order. A dividing selector still throws before a null receiver
is invoked even though the typed fallback body does not use its value. Selector
NaN edge checks use classification; no general payload guarantee is introduced.
This is semantic/runtime interoperability, not byte equality with Scala's lowering.

```sh
DOTTY_CLASSFILE_REQUIRE_JDK=1 DOTTY_REQUIRE_SCALA_TASTY_CONSUMER=1 cargo test --test jvm_tasty_expressions typed_match_fallbacks --locked -- --nocapture --test-threads=1
```

The existing expression target remains mandatory in the JDK job and strict shard 3.
Retain all 38 strict targets, four assignments, historical baseline and unrelated
estimates. Remeasure only the complete serial expression target and derived totals.

All general repository checks pass locally with Rust 1.98.1 and JDK 21:
9,183 workspace tests (57 existing ignored), 73 all-feature doctests, the
standalone compiler client (151 passing across 21 targets, 12 existing ignored),
formatting, frontend boundaries, Clippy/rustdoc with warnings denied, workflow/
strict-inventory/timing checks and git diff --check. The mandatory JDK gate runs
1,157 tests across six targets with no ignored tests and required external checks.

The full strict expression target passed 287 tests in 729.26 seconds locally
with pinned Scala/JDK and serial libtest execution under concurrent full-gate load.
Only its measured estimate and derived totals change. Local tests use
opt-level=1/debug=0; this is a validation timing, not a performance comparison.

All 38 strict targets passed across the four unchanged assignments: 546 tests,
no ignored tests. The three focused follow-ups, the expanded 1,663-test JVM
gate (20 targets, no ignored tests) and the aggregate all pass. All seventeen
producer receipts and original artifact hashes match their recorded expectations.

Guarded same-family typed prefixes and ordered Boolean case composition were
subsequently added by the [guarded typed match contract](jvm-guarded-typed-match-arguments.md).

The later [single plain wildcard increment](jvm-single-wildcard-call-arguments.md)
adds a sole `case _ => body` in primitive argument matches; earlier lone-wildcard
exclusions above record this document's original sprint scope.
