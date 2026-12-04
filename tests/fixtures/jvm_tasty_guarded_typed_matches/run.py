#!/usr/bin/env python3
"""Verify real Rust guarded-typed match primitive argument call artifacts with the pinned Scala 3.9 compiler."""
import argparse
import hashlib
import json
from pathlib import Path
import runpy
import shutil
import tempfile

HERE = Path(__file__).resolve().parent
ORACLE = runpy.run_path(str(HERE.parents[2] / "tools/tasty-pickler-oracle/run.py"))


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main(*, feature="guarded_typed_matches", description="guarded-typed match"):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", type=Path)
    candidate = parser.parse_args().candidate
    toolchain = ORACLE["Toolchain"]()
    execute = ORACLE["execute"]
    provenance = json.loads((HERE / "provenance.json").read_text())
    assert provenance["scala_source_revision"] == ORACLE["REVISION"]
    for name, sha in provenance["files"].items():
        assert digest(HERE / name) == sha, name
    originals = sorted(candidate.glob("example/*"))
    assert len(originals) == 6
    before = {p: digest(p) for p in originals}
    with tempfile.TemporaryDirectory(prefix="guarded-typed-match-arguments-") as scratch:
        work = Path(scratch)
        sidecars = work / "sidecars/example"
        sidecars.mkdir(parents=True)
        for path in candidate.glob("example/*.tasty"):
            shutil.copyfile(path, sidecars / path.name)
        tasties = sorted(sidecars.glob("*.tasty"))
        rebuilt = work / "from-tasty"
        rebuilt.mkdir()
        # No original class files are on the reconstruction classpath.
        toolchain.compiler(["-release", "21", "-from-tasty", "-d", rebuilt, *tasties],
                           classpath=f"{sidecars.parent}:{toolchain.runtime_classpath}")
        assert sorted(p.relative_to(rebuilt) for p in rebuilt.rglob("*.class")) == sorted(
            p.relative_to(candidate) for p in originals if p.suffix == ".class")
        results = {"feature": feature}
        for label, producer in [("original", candidate), ("from_tasty", rebuilt)]:
            cp = f"{producer}:{toolchain.runtime_classpath}"
            out = work / label
            out.mkdir()
            execute([toolchain.javac, "--release", "21", "-cp", cp,
                     "-d", out, HERE.parent / "jvm_tasty_multi_int_match_arguments/JavaConsumer.java"])
            toolchain.compiler(["-release", "21", "-d", out, HERE.parent / "jvm_tasty_multi_int_match_arguments/ScalaConsumer.scala"],
                               classpath=cp)
            execute([toolchain.javac, "--release", "21", "-cp", cp,
                     "-d", out, HERE.parent / "jvm_tasty_floating_match_arguments/EdgeConsumer.java", HERE.parent / "jvm_tasty_typed_match_fallbacks/TypedFallbackConsumer.java", HERE / "GuardedTypedConsumer.java"])
            toolchain.compiler(["-release", "21", "-d", out, HERE.parent / "jvm_tasty_floating_match_arguments/ScalaEdgeConsumer.scala", HERE.parent / "jvm_tasty_typed_match_fallbacks/ScalaTypedFallbackConsumer.scala", HERE / "ScalaGuardedTypedConsumer.scala"],classpath=cp)
            for consumer in ["JavaConsumer", "ScalaConsumer", "EdgeConsumer", "ScalaEdgeConsumer", "TypedFallbackConsumer", "ScalaTypedFallbackConsumer", "GuardedTypedConsumer", "ScalaGuardedTypedConsumer"]:
                result = execute([toolchain.java, "-Xverify:all", "-ea", "-cp",
                                  f"{out}:{cp}", consumer]).strip()
                assert result == ("OK 2368 checks" if "GuardedTypedConsumer" in consumer else "OK 140 checks" if "TypedFallbackConsumer" in consumer else "OK 2240 checks" if "EdgeConsumer" in consumer else "OK 4128 checks"), result
                results[f"{label}_{consumer}"] = result
        assert all(digest(p) == sha for p, sha in before.items())
        results["original_sha256"] = {str(p.relative_to(candidate)): sha for p, sha in before.items()}
        print(json.dumps(results, sort_keys=True))
        print(f"Original Rust {description} primitive argument calls accepted by pinned Scala 3.9")


if __name__ == "__main__":
    main()
