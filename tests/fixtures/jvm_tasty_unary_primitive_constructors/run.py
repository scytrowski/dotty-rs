#!/usr/bin/env python3
"""Pinned offline unary primitive constructor reference and independent consumers."""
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
CLASSES = ["BoxI", "BoxB", "BoxL", "BoxF", "BoxD", "Factory"]


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def reference_excerpt(printed):
    lines = [line for line in printed.splitlines() if re.search(
        r"class Box[IBLFD]\(|private\[this\] (val initial|var current):|def make[IBLFD]\(", line)]
    assert len(lines) == 20, "missing complete unary reference definitions"
    return ("Scala 3.9.0 / TASTy 28.9.0: unary primitive constructor excerpts\n"
            "Selected class headers and complete field/factory definitions.\n\n"
            + "\n".join(lines) + "\n")


def inspect(toolchain, producer):
    execute = ORACLE["execute"]
    for suffix, descriptor, slots, load in [("I", "I", 2, "iload_1"), ("B", "Z", 2, "iload_1"),
                                           ("L", "J", 3, "lload_1"), ("F", "F", 2, "fload_1"),
                                           ("D", "D", 3, "dload_1")]:
        listing = execute([toolchain.javap, "-p", "-s", "-c", "-v", "-classpath", producer,
                           f"example.Box{suffix}"])
        constructor = listing[listing.index(f"public example.Box{suffix}("):]
        constructor = constructor[:constructor.index("\n  public", 1)]
        assert f"descriptor: ({descriptor})V" in constructor
        assert f"locals={slots}, args_size=2" in constructor
        assert constructor.count("putfield") == 4 and constructor.count("getfield") == 1
        assert constructor.count(load) == 3
        for method in listing.split("\n  public")[1:]:
            if f"example.Box{suffix}(" not in method:
                for field in re.findall(r"putfield\s+.*// Field (\w+):", method):
                    assert field in {"current", "mirror"}, field
    listing = execute([toolchain.javap, "-p", "-s", "-c", "-classpath", producer, "example.Factory"])
    for suffix, descriptor in zip("IBLFD", "IZJFD"):
        assert f"descriptor: ({descriptor})Lexample/Box{suffix};" in listing


def consume(toolchain, candidate, output):
    tasties = [candidate / f"example/{name}.tasty" for name in CLASSES]
    originals = tasties + [candidate / f"example/{name}.class" for name in CLASSES]
    before = {p: digest(p) for p in originals}
    printed = toolchain.compiler(["-decompile", *tasties], decompile=True)
    for name in CLASSES:
        assert f"class {name}" in printed, f"Scala reader lost {name}"
    rebuilt = output / "from-tasty"
    rebuilt.mkdir()
    toolchain.compiler(["-release", "21", "-from-tasty", "-d", rebuilt, *tasties],
                       classpath=f"{candidate}:{toolchain.runtime_classpath}")
    java = output / "java"
    java.mkdir()
    execute = ORACLE["execute"]
    execute([toolchain.javac, "--release", "21", "-cp", candidate,
             "-d", java, HERE / "JavaConsumer.java"])
    results = {}
    for name, producer in [("original", candidate), ("from_tasty", rebuilt)]:
        inspect(toolchain, producer)
        cp = f"{producer}:{toolchain.runtime_classpath}"
        result = execute([toolchain.java, "-Xverify:all", "-ea", "-cp", f"{java}:{cp}", "JavaConsumer"])
        assert result.strip() == "OK 930 checks", result
        results[f"java_{name}"] = result.strip()
        scala = output / f"scala-{name}"
        scala.mkdir()
        toolchain.compiler(["-release", "21", "-d", scala, HERE / "ScalaConsumer.scala"], classpath=cp)
        result = execute([toolchain.java, "-Xverify:all", "-ea", "-cp", f"{scala}:{cp}", "ScalaConsumer"])
        assert result.strip() == "OK 930 checks", result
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
    with tempfile.TemporaryDirectory(prefix="unary-primitive-constructors-") as scratch:
        output = Path(scratch)
        inputs = ["PrimitiveConstructors.scala", "JavaConsumer.java", "ScalaConsumer.scala", "oracle.txt"]
        if args.candidate:
            provenance = json.loads((HERE / "provenance.json").read_text())
            assert provenance["scala_source_revision"] == ORACLE["REVISION"]
            for name in inputs:
                assert digest(HERE / name) == provenance["input_sha256"][name]
            consume(toolchain, args.candidate, output)
            print("Original Rust unary primitive constructor artifacts accepted by pinned Scala 3.9")
            return
        candidate = output / "reference"
        candidate.mkdir()
        toolchain.compiler(["-release", "21", "-sourceroot", HERE, "-d", candidate,
                            HERE / "PrimitiveConstructors.scala"])
        printed = consume(toolchain, candidate, output)
        (HERE / "oracle.txt").write_text(reference_excerpt(printed))
        receipt = {
            "scala_source_revision": ORACLE["REVISION"],
            "compiler_artifacts_sha256": toolchain.artifacts,
            "jdk_release": toolchain.jdk_release,
            "input_sha256": {name: digest(HERE / name) for name in inputs},
            "tasty_sha256": {name: digest(candidate / f"example/{name}.tasty") for name in CLASSES},
        }
        (HERE / "provenance.json").write_text(json.dumps(receipt, indent=2, sort_keys=True) + "\n")
        print(json.dumps(receipt, sort_keys=True))


if __name__ == "__main__":
    main()
