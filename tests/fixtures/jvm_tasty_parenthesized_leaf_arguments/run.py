#!/usr/bin/env python3
"""Reuse frozen literal/field clients for parenthesized primitive call leaves."""
import contextlib
import io
import json
from pathlib import Path
import runpy
import sys

if __name__ == "__main__":
    candidate = Path(sys.argv[1])
    results = {"feature": "parenthesized_leaf_arguments"}
    for kind in ["literal", "field"]:
        runner = runpy.run_path(str(Path(__file__).resolve().parent.parent /
                                   f"jvm_tasty_{kind}_arguments/run.py"))
        sys.argv = ["run.py", str(candidate / kind)]
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            runner["main"]()
        results[kind] = json.loads(output.getvalue().splitlines()[0])
    print(json.dumps(results, sort_keys=True))
    print("Parenthesized primitive leaves accepted by pinned Scala 3.9")
