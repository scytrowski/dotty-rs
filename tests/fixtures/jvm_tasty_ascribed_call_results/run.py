#!/usr/bin/env python3
"""Verify ascribed results using both existing frozen producer/client contracts."""
import contextlib
import io
import json
from pathlib import Path
import runpy
import sys


if __name__ == "__main__":
    root = Path(sys.argv[1])
    here = Path(__file__).resolve().parents[1]
    result = {"feature": "ascribed_call_results", "producers": {}}
    for kind, fixture in [("noarg", "noarg_results"), ("arguments", "ascribed_arguments")]:
        runner = runpy.run_path(str(here / f"jvm_tasty_{fixture}/run.py"))
        sys.argv = [str(here / f"jvm_tasty_{fixture}/run.py"), str(root / kind)]
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            runner["main"]()
        receipt = json.loads(output.getvalue().splitlines()[0])
        result["producers"][kind] = {
            "original": {client: receipt[f"original_{client}"]
                         for client in ["JavaConsumer", "ScalaConsumer"]},
            "from_tasty": {client: receipt[f"from_tasty_{client}"]
                           for client in ["JavaConsumer", "ScalaConsumer"]},
            "original_sha256": receipt["original_sha256"],
        }
    print(json.dumps(result, sort_keys=True))
    print("Ascribed primitive call results accepted by pinned Scala 3.9")
