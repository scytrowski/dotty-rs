# Guarded typed primitive cases in call arguments

Base main: `7d9a6bd56709f040e9bf45e0a15a62a3022ce1d8`. Reference Scala 3.9.0
revision `777528f19a58e794c9954a42f433373472ec57f8`, TASTy 28.9.0, JVM major 65.

## Increments

1. Reproduce the gap between a standalone match and the identical call argument.
2. Admit guarded `_: Int`, `_: Boolean`, `_: Long`, `_: Float` and `_: Double`
   prefixes for the selector's exact canonical family, mixing existing literals/
   alternatives and a final unguarded plain/typed wildcard. Reuse canonical
   pattern validation, lowering and TASTy encoding.
3. Authenticate original pattern/type-tree/wildcard/guard bindings, exact branches,
   instructions, frames, stack/local bounds, limits and read-only rejection.
4. Execute actual Rust pairs and isolated from-TASTy output with independent
   Java/pinned Scala clients; run repository and mandatory interoperability gates.

Evaluate the selector once and each reached guard once. A false guard continues
at the next case; a selected body skips all remaining cases and guards. A proved
typed wildcard requires no runtime type test, cast, boxing or conversion. For a
guard-only prefix there is no literal comparison or selector reload. Its stack
peak accounts for the real selector/guards/bodies. TASTy retains original patterns,
TYPED children, guards, order and genuine source bindings.

Ordered Boolean literal/typed-guard prefixes use the same bounded continuation
path. Existing exhaustive opposite unguarded Boolean literals retain their closing
edge behavior; a guarded literal contributes no coverage. Every other match needs
a final unguarded plain/typed wildcard. A lone typed fallback remains supported.

Preserve canonical IDs, one/two-slot selectors, nested temporary high-water marks,
read-only validation, existing limits, deterministic output and no partial artifacts.
Binders, plain guarded wildcard prefixes, Boolean/typed/wildcard alternatives,
guarded final cases, widening/subtype/reference tests, qualified/aliased types,
a lone plain wildcard and general argument blocks/locals/returns/calls remain excluded.

## Regression and interoperability evidence

Six expression regressions cover 1,200 composition/result/receiver/layout forms,
25 Unit callee forms, deterministic class/TASTy bytes and decoded pattern TYPED,
wildcard/type-tree leaves, guards and order for all five primitive selectors.
Old guarded-type and ordered Boolean negatives explicitly move to positive coverage.

In 150 layouts, independently specified instructions, descriptors, selector stores,
every false-guard continuation and result join, exact bounds and entire
StackMapTable payloads are authenticated. Frames preserve carried receivers/arguments
and one/two-slot selectors without extra Top continuations. 8,915 independent
code/bound/frame corruptions reject read-only. Forty missing selector/pattern/
type-tree/wildcard/guard bindings, ninety malformed typed plans, limits and excluded
patterns retain focused rejection coverage. A contract-unit test verifies all five
guard-only selector families, compact stores, actual stack peaks and temporary-slot
reuse across consecutive operands without a literal comparison or selector reload.

The fixture reuses six frozen Java/Scala clients and adds independent 2,368-check
guard clients. Actual Rust pairs and isolated from-TASTy output each pass all eight
clients: 35,504 checks total with -Xverify:all, original hashes unchanged. The producer
receipt is `guarded_typed_matches`. Independent pinned Scala source compilation
separately confirms all eight clients' expectations. Coverage includes primitive/
Unit results, both receiver forms and argument positions, wide formals, signed zeros,
non-finite selectors, state and exception order. A selected body skips a later
dividing guard; when reached, its exception precedes a null-receiver invocation.
Mixed Boolean literal/typed guards retain exact final exhaustive-literal behavior.
Selector NaN edge checks use classification; no general payload guarantee is added.
This is semantic/runtime interoperability, not byte equality with Scala's lowering.

```sh
DOTTY_CLASSFILE_REQUIRE_JDK=1 DOTTY_REQUIRE_SCALA_TASTY_CONSUMER=1 cargo test --test jvm_tasty_expressions guarded_typed_match_arguments --locked -- --nocapture --test-threads=1
```

The existing expression target remains mandatory in the JDK job and strict shard 3.
Retain all 38 strict targets, four assignments, historical baseline and unrelated
estimates. Remeasure only the complete serial expression target and derived totals.

All general repository checks pass locally with Rust 1.98.1 and JDK 21:
9,196 workspace tests (57 existing ignored), 75 all-feature doctests, the
standalone compiler client (154 passing across 22 targets, 12 existing ignored),
formatting, frontend boundaries, Clippy/rustdoc with warnings denied, workflow/
strict-inventory/timing checks and git diff --check. The mandatory JDK gate runs
1,159 tests across six targets with no ignored tests and required external checks.

The full strict expression target passed 293 tests in 568.57 seconds locally
with pinned Scala/JDK and serial libtest execution under concurrent full-gate load.
Only its measured estimate and derived totals change. Local tests use
opt-level=1/debug=0; this is a validation timing, not a performance comparison.

All 38 strict targets passed across the four unchanged assignments: 552 tests,
no ignored tests. The three focused follow-ups, the expanded 1,671-test JVM
gate (20 targets, no ignored tests) and the aggregate all pass. All eighteen
producer receipts and original artifact hashes match their recorded expectations.

The later [guarded plain wildcard increment](jvm-guarded-wildcard-match-arguments.md)
adds `case _ if condition` prefixes to the same argument path; the plain-prefix
exclusion above records this document's original sprint scope.
