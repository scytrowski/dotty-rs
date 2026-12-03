# Typed primitive fallbacks in call-argument matches

Reference Scala 3.9.0 revision `777528f19a58e794c9954a42f433373472ec57f8`,
TASTy 28.9.0, JVM major 65. The recorded base is the latest main at sprint start.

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
