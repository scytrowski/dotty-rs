#!/usr/bin/env python3
"""Consume one Rust batch using three existing pinned primitive-pattern fixtures."""
import argparse
import hashlib
import json
from pathlib import Path
import runpy
import shutil
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
ORACLE = runpy.run_path(str(ROOT / "tools/tasty-pickler-oracle/run.py"))
FIXTURES = [("typed_primitive_patterns", "TypedPrimitivePatterns", 576),
            ("long_selector_matches", "LongSelectorMatches", 1122),
            ("floating_selector_matches", "FloatingSelectorMatches", 3502)]


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", type=Path)
    candidate = parser.parse_args().candidate
    toolchain = ORACLE["Toolchain"]()
    execute = ORACLE["execute"]
    for fixture, name, _ in FIXTURES:
        source = HERE.parent / f"jvm_tasty_{fixture}"
        provenance = json.loads((source / "provenance.json").read_text())
        assert provenance["scala_source_revision"] == ORACLE["REVISION"]
        for file, key in [(f"{name}.scala", "source_sha256"), ("oracle.txt", "oracle_sha256"),
                          ("JavaConsumer.java", "java_consumer_sha256"),
                          ("ScalaConsumer.scala", "scala_consumer_sha256")]:
            assert digest(source / file) == provenance[key], file
    originals = [candidate / f"example/{name}.{ext}" for _, name, _ in FIXTURES
                 for ext in ["class", "tasty"]]
    before = {p: digest(p) for p in originals}
    with tempfile.TemporaryDirectory(prefix="batch-primitive-patterns-") as scratch:
        work = Path(scratch)
        sidecars = work / "sidecars/example"
        sidecars.mkdir(parents=True)
        for _, name, _ in FIXTURES:
            shutil.copyfile(candidate / f"example/{name}.tasty", sidecars / f"{name}.tasty")
        tasties = sorted(sidecars.glob("*.tasty"))
        printed = toolchain.compiler(["-decompile", *tasties], decompile=True)
        for shape in ["case n: scala.Int", "case n: scala.Long", "case n: scala.Float",
                      "case n: scala.Double", "selector_effect", "while_selector"]:
            assert shape in printed, shape
        rebuilt = work / "from-tasty"
        rebuilt.mkdir()
        toolchain.compiler(["-release", "21", "-from-tasty", "-d", rebuilt, *tasties],
                           classpath=f"{sidecars.parent}:{toolchain.runtime_classpath}")
        assert sorted(p.relative_to(rebuilt).as_posix() for p in rebuilt.rglob("*.class")) == sorted(
            f"example/{name}.class" for _, name, _ in FIXTURES)
        results = {}
        for fixture, _, checks in FIXTURES:
            source = HERE.parent / f"jvm_tasty_{fixture}"
            java = work / f"java-{fixture}"
            java.mkdir()
            execute([toolchain.javac, "--release", "21", "-cp", candidate,
                     "-d", java, source / "JavaConsumer.java"])
            results[fixture] = {}
            for label, producer in [("original", candidate), ("from_tasty", rebuilt)]:
                cp = f"{producer}:{toolchain.runtime_classpath}"
                result = execute([toolchain.java, "-Xverify:all", "-ea", "-cp",
                                  f"{java}:{cp}", "JavaConsumer"]).strip()
                assert result == f"OK {checks} checks", result
                results[fixture][f"java_{label}"] = result
                scala = work / f"scala-{fixture}-{label}"
                scala.mkdir()
                toolchain.compiler(["-release", "21", "-d", scala, source / "ScalaConsumer.scala"],
                                   classpath=cp)
                result = execute([toolchain.java, "-Xverify:all", "-ea", "-cp",
                                  f"{scala}:{cp}", "ScalaConsumer"]).strip()
                assert result == f"OK {checks} checks", result
                results[fixture][f"scala_{label}"] = result
        assert all(digest(p) == sha for p, sha in before.items())
        results["original_sha256"] = {str(p.relative_to(candidate)): sha for p, sha in before.items()}
        print(json.dumps(results, sort_keys=True))
        print("Original Rust batch primitive patterns accepted by pinned Scala 3.9")


if __name__ == "__main__":
    main()
