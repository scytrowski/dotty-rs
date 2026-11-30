#!/usr/bin/env python3
"""Pinned, offline Scala reference and independent field-initializer-reads consumers."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import runpy
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
ORACLE = runpy.run_path(str(ROOT / "tools/tasty-pickler-oracle/run.py"))
CLASS = "FieldInitializerReads"


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def reference_excerpt(printed):
    """Retain complete selected method definitions from semantic decompilation."""
    fields = [line for line in printed.splitlines()
              if re.match(r"    private\[this\] (val|var) (seed|current|snapshot|mirror|final)[IBLFD]:", line)]
    assert len(fields) == 25, "missing field-copy declaration"
    return ("Scala 3.9.0 / TASTy 28.9.0: constructor field-copy declarations\n"
            "Complete field definitions in source order; semantic decompilation.\n\n"
            + "\n".join(fields) + "\n")


def consume(toolchain, candidate, output):
    tasty = candidate / f"example/{CLASS}.tasty"
    originals = [tasty, candidate / f"example/{CLASS}.class"]
    before = {p: digest(p) for p in originals}
    printed = toolchain.compiler(["-decompile", tasty], decompile=True)
    for shape in ["getSeedI", "getSnapshotL", "setMirrorD"]:
        assert shape in printed, f"Scala semantic reader lost {shape}"
    rebuilt = output / "from-tasty"
    rebuilt.mkdir()
    toolchain.compiler(["-release", "21", "-from-tasty", "-d", rebuilt, tasty],
                       classpath=f"{candidate}:{toolchain.runtime_classpath}")
    java = output / "java"
    java.mkdir()
    execute = ORACLE["execute"]
    execute([toolchain.javac, "--release", "21", "-cp", candidate,
             "-d", java, HERE / "JavaConsumer.java"])
    results = {}
    for name, producer in [("original", candidate), ("from_tasty", rebuilt)]:
        cp = f"{producer}:{toolchain.runtime_classpath}"
        listing = execute([toolchain.javap, "-p", "-c", "-classpath", producer,
                           f"example.{CLASS}"])
        constructor_writes = []
        constructor_reads = []
        in_constructor = False
        for line in listing.splitlines():
            if re.match(r"^  .+\);$", line):
                in_constructor = f"example.{CLASS}(" in line
            read = re.search(r"getfield\s+.*// Field (\w+):([IZJFD])$", line)
            if read and in_constructor:
                constructor_reads.append((read[1], read[2]))
            store = re.search(r"putfield\s+.*// Field (\w+):([IZJFD])$", line)
            if store:
                if in_constructor:
                    constructor_writes.append((store[1], store[2]))
                else:
                    assert store[1].startswith(("current", "mirror")), line
        assert constructor_writes == [(stem + suffix, descriptor)
                                      for suffix, descriptor in zip("IBLFD", "IZJFD")
                                      for stem in ["seed", "current", "snapshot", "mirror", "final"]]
        assert constructor_reads == [(stem + suffix, descriptor)
                                     for suffix, descriptor in zip("IBLFD", "IZJFD")
                                     for stem in ["seed", "current", "current", "snapshot"]]
        result = execute([toolchain.java, "-Xverify:all", "-ea", "-cp",
                          f"{java}:{cp}", "JavaConsumer"])
        assert result.strip() == "OK 2151 checks", result
        results[f"java_{name}"] = result.strip()
        scala = output / f"scala-{name}"
        scala.mkdir()
        toolchain.compiler(["-release", "21", "-d", scala, HERE / "ScalaConsumer.scala"],
                           classpath=cp)
        result = execute([toolchain.java, "-Xverify:all", "-ea", "-cp",
                          f"{scala}:{cp}", "ScalaConsumer"])
        assert result.strip() == "OK 2151 checks", result
        results[f"scala_{name}"] = result.strip()
    assert all(digest(p) == sha for p, sha in before.items())
    results["original_sha256"] = {str(p.relative_to(candidate)): sha for p, sha in before.items()}
    print(json.dumps(results, sort_keys=True))
    return printed


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", nargs="?", type=Path)
    args = parser.parse_args()
    toolchain = ORACLE["Toolchain"]()
    with tempfile.TemporaryDirectory(prefix="field-initializer-reads-") as scratch:
        output = Path(scratch)
        if args.candidate:
            provenance = json.loads((HERE / "provenance.json").read_text())
            assert provenance["scala_source_revision"] == ORACLE["REVISION"]
            for name, key in [(f"{CLASS}.scala", "source_sha256"), ("oracle.txt", "oracle_sha256"),
                              ("JavaConsumer.java", "java_consumer_sha256"),
                              ("ScalaConsumer.scala", "scala_consumer_sha256")]:
                assert digest(HERE / name) == provenance[key]
            consume(toolchain, args.candidate, output)
            print("Original Rust field-initializer-reads artifacts accepted by pinned Scala 3.9")
            return
        candidate = output / "reference"
        candidate.mkdir()
        toolchain.compiler(["-release", "21", "-sourceroot", HERE, "-d", candidate,
                            HERE / f"{CLASS}.scala"])
        printed = consume(toolchain, candidate, output)
        (HERE / "oracle.txt").write_text(reference_excerpt(printed))
        receipt = {
            "scala_source_revision": ORACLE["REVISION"],
            "compiler_artifacts_sha256": toolchain.artifacts,
            "jdk_release": toolchain.jdk_release,
            "source_sha256": digest(HERE / f"{CLASS}.scala"),
            "tasty_sha256": digest(candidate / f"example/{CLASS}.tasty"),
            "oracle_sha256": digest(HERE / "oracle.txt"),
            "java_consumer_sha256": digest(HERE / "JavaConsumer.java"),
            "scala_consumer_sha256": digest(HERE / "ScalaConsumer.scala"),
        }
        (HERE / "provenance.json").write_text(json.dumps(receipt, indent=2, sort_keys=True) + "\n")
        print(json.dumps(receipt, sort_keys=True))


if __name__ == "__main__":
    main()
