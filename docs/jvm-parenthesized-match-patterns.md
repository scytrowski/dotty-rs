# Parenthesized primitive patterns in call arguments

Base main: `585c6eedd6f93da7c4259aad6e8604a8f194e631`. Reference Scala 3.9.0
revision `777528f19a58e794c9954a42f433373472ec57f8`, TASTy 28.9.0, JVM major 65.

## Increments and scope

1. Reproduce the standalone/call-argument gap for `case (0)` and `case (_)`.
2. Admit transparent source parentheses through bounded argument preflight,
   authenticating every wrapper's original source/typed edge.
3. Check wire patterns, complete code/frames/bounds, source bindings, cycles,
   limits and unchanged rejection of unsupported patterns.
4. Execute JDK and pinned Scala original/from-TASTy clients; run all gates and
   record the complete strict expression-target timing.

```scala
target.accept(x match { case ((0)) if flag => seed; case ((_)) => value })
```

Parentheses are transparent around supported Int, Boolean, Long, Float and Double
literal and plain wildcard patterns, including guard-bearing prefixes, final
fallbacks and a sole unguarded wildcard. Existing parenthesized typed wildcards
and literal alternatives retain their rules. Numeric matches still require an
unguarded fallback; Boolean literal coverage still counts only unguarded cases.
Guards retain source order and a false guard skips the entire case.

Each source wrapper must retain its genuine binding to the same canonical typed
pattern. Preflight charges every wrapper and checks depth before following its
child. Ordinary pattern validation authenticates the complete source edge, spans,
canonical selector type, singleton literal identity and wildcard spelling. Cyclic
or malformed source/typed plans must reject read-only, without partial artifacts.

Use the existing typed nodes and both producers: source parentheses introduce no
new typed node, declaration, JVM instruction, conversion, temporary or frame.
Literal patterns retain their exact bits in TASTy; plain wildcards remain IDENT,
with no manufactured TYPED wrapper. Preserve selector evaluation/store, exceptions,
receiver/argument order, branch targets, joins, actual stack/local bounds and slot
reuse. Runtime floating equality retains signed-zero equality and NaN fallback;
this adds no NaN payload guarantee.

Binders, wildcard/typed alternatives, unguarded wildcard prefixes, guarded
sole/final cases (including `if true`), non-finite floating patterns, reference
selectors and unsupported general argument blocks/locals/calls remain excluded.
This does not admit new leaf-expression parentheses or broaden the call layout.

## Compatibility evidence

Pinned Scala `Typer.scala:3920` desugars a `Parens` tree and
`ast/Desugar.scala:2396` returns its existing child while retaining its position.
The repository typer and semantic pattern validator already preserve this
relationship. The gap was the earlier source-shape preflight for call arguments;
the JVM audit consumes the unchanged typed pattern, so needs no new lowering.

An independent pinned Scala compilation of the derived producer source confirms
all eight frozen Java/Scala client expectations. The runtime producer wraps every
case pattern of the single-wildcard fixture twice, reusing its thirteen-method
transformation of the frozen guarded-typed source. No producer/client source copy
or expected runtime value is introduced.

Seven focused expression tests pass. They cover exact literal bits and original
IDENT wildcard shapes for all five selectors; 1,200 result/receiver/layout and
nested-composition forms with complete code, descriptor, stack/local bounds and
child-frame equality against unparenthesized controls; 25 Unit callees; existing
typed/alternative wrappers and exhaustive Boolean closing cases; and deterministic
output. Five historical negative examples move verbatim to positive coverage.

Shared independent expectations authenticate 50 sole-wildcard layouts, including
selector evaluation/store and absence of pattern tests, plus 785 code/bound
corruptions rejected read-only. Sixty missing/wrong source bindings across every
wrapper and leaf, ten cyclic source plans, ten wrong canonical pattern types,
projection budgets and wrapped excluded patterns have focused rejection coverage.
The canonical semantic-store checkpoint remains unchanged after each failure.

The runtime producer has exactly 133 twice-parenthesized case patterns, including
thirteen plain wildcards. Actual Rust class/TASTy pairs and classes rebuilt from
isolated sidecars pass 35,504 Java/Scala runtime checks with `-Xverify:all` and
unchanged original artifact hashes. The distinct receipt is
`parenthesized_match_patterns`. Coverage includes both receiver forms, argument
positions, state/counts, primitive and Unit callees, nested control flow, a throwing
unused selector before null invocation, extrema, signed zeros and non-finite
selector/results. NaN assertions classify values; this is semantic/runtime
interoperability, not byte equality with Scala's lowering.

The existing expression target remains mandatory in the Java 21 job and strict
shard 3. Preserve all 38 strict targets, four assignments, historical baseline
and unrelated timing estimates. Only the complete serial expression timing and
derived totals are remeasured.

```sh
DOTTY_CLASSFILE_REQUIRE_JDK=1 DOTTY_REQUIRE_SCALA_TASTY_CONSUMER=1 cargo test --test jvm_tasty_expressions parenthesized_match_patterns --locked -- --nocapture --test-threads=1
```

All general repository checks pass locally with Rust 1.98.1 and JDK 21:
9,247 workspace tests (57 existing ignored), 80 all-feature doctests, the
standalone compiler client (159 passing across 23 targets, 13 existing ignored),
formatting, frontend boundaries, Clippy/rustdoc with warnings denied, workflow/
strict-inventory/timing checks and git diff --check. The mandatory JDK gate runs
1,166 tests across six targets with no ignored tests and required external checks.

The full strict expression target passed 318 tests in 545.83 seconds locally
with pinned Scala/JDK and serial libtest execution under concurrent validation load.
Only its measured estimate and derived totals change. Local tests use
opt-level=1/debug=0; this is a validation timing, not a performance comparison.

All 38 strict targets passed across the four unchanged assignments: 577 tests,
no ignored tests. The three focused follow-ups, the expanded 1,703-test JVM gate
(20 targets, no ignored tests) and the aggregate all pass. All twenty-two producer
receipts and original artifact hashes match their recorded expectations.
