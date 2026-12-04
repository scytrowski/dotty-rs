# Guarded plain wildcard match argument interoperability

The producer in `tests/support/guarded_wildcard_match_arguments.rs` derives its
source from the frozen `jvm_tasty_guarded_typed_matches/GuardedTypedMatches.scala`:
replace exactly `case _:T if` with `case _ if` for the five canonical primitive
families. There are 27 replacements. Unguarded typed fallbacks and single typed
matches remain unchanged. No producer source or client is copied.

The shared runner authenticates the original source and all eight frozen clients
against their existing SHA-256 provenance, verifies actual Rust artifacts with
Java/Scala clients, reconstructs classes from isolated TASTy sidecars, repeats the
clients with `-Xverify:all`, and verifies unchanged original artifact hashes.
Client names retain their historical `GuardedTyped` spelling; their independent
expectations are also valid for plain wildcards. The distinct producer receipt
is `guarded_wildcard_matches`. Together, the two output paths perform 35,504 runtime checks.
