#!/usr/bin/env python3
"""Verify guarded plain wildcard producer artifacts using the frozen guard clients."""
from pathlib import Path
import runpy

if __name__ == "__main__":
    runner = runpy.run_path(str(Path(__file__).resolve().parent.parent /
                              "jvm_tasty_guarded_typed_matches/run.py"))
    runner["main"](feature="guarded_wildcard_matches", description="guarded-wildcard match")
