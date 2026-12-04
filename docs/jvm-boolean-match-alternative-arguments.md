# Boolean literal alternatives in primitive call arguments

Base main: `09aa68ee95deb88eca51867f8adfabb372b5b2f5`. Reference Scala 3.9.0
revision `777528f19a58e794c9954a42f433373472ec57f8`, TASTy 28.9.0, JVM major 65.

## Increments and scope

1. Reproduce the gap: a standalone Boolean alternative match works, while the
   identical sibling-call argument is rejected.
2. Admit Boolean literal alternatives through existing canonical pattern validation
   and match lowering; prove coverage before accepting final/sole alternatives.
3. Authenticate original children/bindings, order, exact hit/miss/guard/join edges,
   instructions, full frames, bounds, budgets and read-only rejection.
4. Execute JDK and pinned Scala original/from-TASTy clients; document and run the
   complete repository and interoperability gates.

```scala
target.accept(flag match {
  case (true | false) | true if ready => first
  case false | true => fallback
})
```

Support nested and parenthesized groups, repeated true/false literals and optional
Boolean guards in non-final cases. They may mix with existing Boolean literal,
typed/plain guarded wildcard and final fallback cases. Preserve original source
and typed ALTERNATIVE structure, children, spans and bindings in TASTy. The audit
flattens authenticated literal values only for ordered comparison checks; it does
not normalize the semantic tree or reconstruct identity from spelling.

Evaluate/store the selector once. Test alternative literals in source order.
Every hit enters one shared guard/body. A false guard skips the entire case,
including later equal alternatives; a selected body skips all remaining cases.
The canonical Boolean singleton value/type must agree with the source literal.
All alternative roots must have the exact Boolean type.

Only unguarded true/false literals contribute to coverage. Duplicates add no new
value, and even a constant-true guard promises no coverage. A final unguarded
literal alternative may close proved complete Boolean coverage. A sole alternative
containing both values is also exhaustive. After proving coverage, the existing
lowering treats the last pattern as the residual default, with no final pattern comparison.
A sole exhaustive alternative stores its selector before its body, emits no
pattern comparisons or match branches, adds no branch frames of its own, and uses
the actual stack peak. Child expressions retain their own control flow and frames.
The original final/sole ALTERNATIVE remains in TASTy.

Primitive result categories, Unit callees, receiver forms, argument layouts and
existing bounded nested/ascribed/conditional composition retain their contracts.
Validation is read-only and failures publish no partial artifacts. Existing depth,
node and output budgets include all alternative children, even in a closing case
that needs no runtime test. Preserve deterministic output and temporary-slot reuse.

Typed/wildcard/binder alternatives, guarded final cases, incomplete coverage without
a fallback, numeric final alternatives, reference selectors and unsupported general
argument blocks/locals/calls remain excluded. Numeric alternatives keep their
existing final-fallback rule.

## Focused evidence

Six expression tests cover original nested ALTERNATIVE order/duplicates/guards,
420 composition/result/receiver/layout forms, five Unit callees, a 32-literal
alternative, nested selector/guard matches and deterministic output. Four historical
negative expressions explicitly move verbatim to positive coverage.

Sixty layouts independently specify descriptors, selector loads/stores, every
hit/miss/false-guard destination, shared joins, stack/local bounds and complete
StackMapTable payloads. Both guarded prefixes and sole exhaustive alternatives are
covered, including carried receivers/earlier operands and wide primitive results.
3,940 independent code/bound/frame corruptions reject read-only. Eight missing
source bindings, fourteen malformed typed plans, item/depth budgets and excluded
patterns have focused regression coverage. A contract-unit test verifies ordered
Boolean literal collection, duplicates, exact child charging and depth/item bounds.

The producer derives thirteen methods from the frozen guarded-typed source and
reuses all eight independent Java/Scala clients unchanged. Five value methods use
Boolean alternative selectors/guards/closing cases; an Int method uses repeated
prefixes and a residual close; one Boolean method uses a sole alternative; injected
receiver methods wrap their numeric matches, and a Unit callee gets a sole
alternative operand. Existing source/client SHA-256 provenance is authenticated.

Actual Rust class/TASTy pairs and classes rebuilt from isolated sidecars pass
35,504 Java/Scala runtime checks with `-Xverify:all`, original hashes unchanged.
The distinct receipt is `boolean_match_alternatives`. Independent pinned Scala
source compilation separately confirms client expectations. Coverage includes
state/counts, both receiver forms/argument positions, primitive/Unit results,
skipped throwing guards, false-guard continuations, null/exception precedence,
extrema, signed zeros and non-finite primitive results. NaN checks classify values;
this adds no payload guarantee or byte equality with Scala's lowering. Pinned
`PatternMatcher.scala` composes alternative tests into a shared success plan and
wraps that plan in the original guard/body (`patternPlan` and `caseDefPlan`).

```sh
DOTTY_CLASSFILE_REQUIRE_JDK=1 DOTTY_REQUIRE_SCALA_TASTY_CONSUMER=1 cargo test --test jvm_tasty_expressions boolean_match_alternative_arguments --locked -- --nocapture --test-threads=1
```

The existing expression target remains mandatory in the JDK job and strict shard 3.
Retain all 38 strict targets, four assignments, historical baseline and unrelated
estimates. Remeasure only the complete serial expression target and derived totals.

All general repository checks pass locally with Rust 1.98.1 and JDK 21:
9,218 workspace tests (57 existing ignored), 75 all-feature doctests, the
standalone compiler client (156 passing across 22 targets, 12 existing ignored),
formatting, frontend boundaries, Clippy/rustdoc with warnings denied, workflow/
strict-inventory/timing checks and git diff --check. The mandatory JDK gate runs
1,160 tests across six targets with no ignored tests and required external checks.

The full strict expression target passed 305 tests in 778.06 seconds locally
with pinned Scala/JDK and serial libtest execution under concurrent full-gate load.
Only its measured estimate and derived totals change. Local tests use
opt-level=1/debug=0; this is a validation timing, not a performance comparison.

All 38 strict targets passed across the four unchanged assignments: 564 tests,
no ignored tests. The three focused follow-ups, the expanded 1,684-test JVM
gate (20 targets, no ignored tests) and the aggregate all pass. All twenty
producer receipts and original artifact hashes match their recorded expectations.
