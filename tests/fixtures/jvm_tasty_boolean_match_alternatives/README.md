# Boolean alternative argument interoperability

The producer in `tests/support/boolean_match_alternative_arguments.rs` derives
thirteen methods from the frozen guarded-typed source. Five `choose` methods use
Boolean selectors and guarded nested/repeated literal alternatives, with an
exhaustive alternative close. `mixed` uses repeated literal alternatives and a
residual exhaustive close. `soleBoolean` uses one exhaustive alternative. Five
injected-receiver methods wrap their numeric matches in Boolean alternative
matches, and `putInt` wraps its operand in a single Boolean alternative match.

All eight frozen Java/Scala clients and their expectations stay unchanged.
The shared runner authenticates the original source/client SHA-256 provenance,
checks real Rust artifacts and isolated `-from-tasty` reconstructions with
`-Xverify:all`, and verifies unchanged original artifact hashes. Both paths
together perform 35,504 runtime checks. The distinct receipt is
`boolean_match_alternatives`. Client names retain their historical spelling.
