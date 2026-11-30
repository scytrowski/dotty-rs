#!/usr/bin/env python3
"""Pinned Scala reference and consumers for ordinary primitive locals in a batch."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import runpy
import shutil
import tempfile

HERE = Path(__file__).resolve().parent
ORACLE = runpy.run_path(str(HERE.parents[2] / "tools/tasty-pickler-oracle/run.py"))
CLASSES = ["LocalI", "LocalB", "LocalL", "LocalF", "LocalD", "Factory", "Mixed"]
INPUTS = ["BatchLocals.scala", "JavaConsumer.java", "ScalaConsumer.scala", "oracle.txt"]


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def consume(toolchain, candidate, output):
    execute = ORACLE["execute"]
    originals = [candidate / f"example/{name}.{ext}" for name in CLASSES
                 for ext in ["class", "tasty"]]
    before = {p: digest(p) for p in originals}
    sidecars = output / "sidecars/example"
    sidecars.mkdir(parents=True)
    for name in CLASSES:
        shutil.copyfile(candidate / f"example/{name}.tasty", sidecars / f"{name}.tasty")
    tasties = sorted(sidecars.glob("*.tasty"))
    printed = toolchain.compiler(["-decompile", *tasties], decompile=True)
    for name in CLASSES:
        assert f"class {name}" in printed, f"Scala reader lost {name}"
    assert "var result:" in printed and "while" in printed, printed
    rebuilt = output / "from-tasty"
    rebuilt.mkdir()
    toolchain.compiler(["-release", "21", "-from-tasty", "-d", rebuilt, *tasties],
                       classpath=f"{sidecars.parent}:{toolchain.runtime_classpath}")
    assert sorted(p.relative_to(rebuilt).as_posix() for p in rebuilt.rglob("*.class")) == sorted(
        f"example/{name}.class" for name in CLASSES)
    java = output / "java"
    java.mkdir()
    execute([toolchain.javac, "--release", "21", "-cp", candidate,
             "-d", java, HERE / "JavaConsumer.java"])
    results = {}
    for label, producer in [("original", candidate), ("from_tasty", rebuilt)]:
        cp = f"{producer}:{toolchain.runtime_classpath}"
        result = execute([toolchain.java, "-Xverify:all", "-ea", "-cp", f"{java}:{cp}", "JavaConsumer"])
        assert result.strip() == "OK 212 checks", result
        results[f"java_{label}"] = result.strip()
        scala = output / f"scala-{label}"
        scala.mkdir()
        toolchain.compiler(["-release", "21", "-d", scala, HERE / "ScalaConsumer.scala"], classpath=cp)
        result = execute([toolchain.java, "-Xverify:all", "-ea", "-cp", f"{scala}:{cp}", "ScalaConsumer"])
        assert result.strip() == "OK 212 checks", result
        results[f"scala_{label}"] = result.strip()
    assert all(digest(p) == sha for p, sha in before.items())
    results["original_sha256"] = {str(p.relative_to(candidate)): sha for p, sha in before.items()}
    print(json.dumps(results, sort_keys=True))
    return printed


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", nargs="?", type=Path)
    args = parser.parse_args()
    toolchain = ORACLE["Toolchain"]()
    with tempfile.TemporaryDirectory(prefix="batch-primitive-locals-") as scratch:
        output = Path(scratch)
        if args.candidate:
            provenance = json.loads((HERE / "provenance.json").read_text())
            assert provenance["scala_source_revision"] == ORACLE["REVISION"]
            for name in INPUTS:
                assert digest(HERE / name) == provenance["input_sha256"][name]
            consume(toolchain, args.candidate, output)
            print("Original Rust batch primitive locals accepted by pinned Scala 3.9")
            return
        candidate = output / "reference"
        candidate.mkdir()
        toolchain.compiler(["-release", "21", "-sourceroot", HERE, "-d", candidate,
                            HERE / "BatchLocals.scala"])
        printed = consume(toolchain, candidate, output)
        lines = [line for line in printed.splitlines() if re.search(
            r"class (Local[IBLFD]|Mixed|Factory)[( :]|def (value|make[IBLFD])\(", line)]
        assert len(lines) == 17, lines
        (HERE / "oracle.txt").write_text("Scala 3.9.0 / TASTy 28.9.0: batch primitive local excerpts\n"
                                         + "\n".join(lines) + "\n")
        provenance = {"scala_source_revision": ORACLE["REVISION"],
                      "compiler_artifacts_sha256": toolchain.artifacts,
                      "jdk_release": toolchain.jdk_release,
                      "input_sha256": {name: digest(HERE / name) for name in INPUTS},
                      "tasty_sha256": {name: digest(candidate / f"example/{name}.tasty") for name in CLASSES}}
        (HERE / "provenance.json").write_text(json.dumps(provenance, indent=2, sort_keys=True) + "\n")
        print(json.dumps(provenance, sort_keys=True))


if __name__ == "__main__":
    main()
