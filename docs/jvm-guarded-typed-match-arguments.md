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
