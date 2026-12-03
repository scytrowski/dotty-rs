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
