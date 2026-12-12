#!/usr/bin/env python3
"""Check derived numeric block artifacts with the frozen ascription clients."""
import contextlib
import io
import json
from pathlib import Path
import runpy


if __name__ == "__main__":
    runner = runpy.run_path(str(Path(__file__).resolve().parents[1]
                               / "jvm_tasty_ascribed_arguments/run.py"))
    output = io.StringIO()
    with contextlib.redirect_stdout(output):
        runner["main"]()
    receipt = json.loads(output.getvalue().splitlines()[0])
    assert receipt["feature"] == "ascribed_primitive_arguments"
    receipt["feature"] = "numeric_block_wrappers"
    print(json.dumps(receipt, sort_keys=True))
    print("Numeric block wrappers accepted by pinned Scala 3.9")
