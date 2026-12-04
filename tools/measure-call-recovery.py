#!/usr/bin/env python3
"""Compare recovery-only timings with an archived, unchanged library revision.

Builds complete before timing. Each round samples the baseline before and after
the current binary on identical generated inputs. An optional prebuilt baseline
must be supplied by a caller who built it from the specified baseline revision.
Only the ordinary admission API is timed; cancellation overhead is not measured.
"""
import argparse
import csv
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import statistics
import subprocess
import tarfile
import tempfile

ROOT = Path(__file__).resolve().parents[1]
MANIFEST = Path('tests/fixtures/compiler-client/Cargo.toml')
HARNESS = Path('tests/fixtures/compiler-client/tests/call_recovery_cost.rs')
TEST = 'measure_call_recovery_classifier'


def run(command, **kwargs):
    return subprocess.run(command, cwd=ROOT, check=True, text=True, **kwargs)


def build(manifest, env):
    result = run(['cargo', 'test', '--release', '--locked', '--no-run',
                  '--message-format=json', '--manifest-path', str(manifest),
                  '--test', HARNESS.stem], env=env, stdout=subprocess.PIPE)
    return Path(next(row['executable'] for row in map(json.loads, result.stdout.splitlines())
                     if row.get('executable')))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--baseline', default='34c081c201')
    parser.add_argument('--baseline-exe', type=Path, help='optional caller-built baseline test binary')
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--rounds', type=int, default=3)
    parser.add_argument('--samples', type=int, default=9)
    parser.add_argument('--cpu', type=int, help='optional Linux CPU affinity for timing only')
    args = parser.parse_args()
    if args.rounds < 1 or args.samples < 1:
        raise ValueError('rounds and samples must be positive')
    if args.cpu is not None and args.cpu not in os.sched_getaffinity(0):
        raise ValueError('requested CPU is outside allowed affinity')
    baseline_sha = run(['git', 'rev-parse', args.baseline], stdout=subprocess.PIPE).stdout.strip()
    source_sha = run(['git', 'rev-parse', 'HEAD'], stdout=subprocess.PIPE).stdout.strip()
    env = os.environ.copy()
    env.setdefault('CARGO_TARGET_DIR', str(ROOT / 'target/call-recovery-cost'))
    env['CARGO_INCREMENTAL'] = '0'
    env['DOTTY_RECOVERY_COST_SAMPLES'] = str(args.samples)
    with tempfile.TemporaryDirectory(prefix='dotty-recovery-cost-') as scratch:
        scratch = Path(scratch)
        if args.baseline_exe:
            built_baseline = args.baseline_exe.resolve()
        else:
            archive = scratch / 'baseline.tar'
            run(['git', 'archive', '--format=tar', f'--output={archive}', baseline_sha])
            checkout = scratch / 'source'
            checkout.mkdir()
            with tarfile.open(archive) as stream:
                stream.extractall(checkout, filter='data')
            shutil.copyfile(ROOT / HARNESS, checkout / HARNESS)
            built_baseline = build(checkout / MANIFEST, env)
        # Cargo can replace target executables during subsequent builds.
        baseline = scratch / 'baseline-test'
        shutil.copy2(built_baseline, baseline)
        current = scratch / 'current-test'
        shutil.copy2(build(ROOT / MANIFEST, env), current)
        hashes = {mode: hashlib.sha256(path.read_bytes()).hexdigest()
                  for mode, path in [('baseline', baseline), ('current', current)]}
        if args.cpu is not None:
            os.sched_setaffinity(0, {args.cpu})
        rows = []
        for trial in range(args.rounds):
            for mode, binary in [('before', baseline), ('current', current), ('after', baseline)]:
                result = run([str(binary), TEST, '--exact', '--ignored', '--nocapture'],
                             env=env, capture_output=True)
                samples = re.findall(r'recovery_cost files=(\d+) methods_per_file=(\d+) '
                                     r'diagnostics=(\d+) sample=(\d+) ns=(\d+)$',
                                     result.stdout, re.MULTILINE)
                expected = {(64, methods, 192 * methods, sample)
                            for methods in (1, 16, 64) for sample in range(args.samples)}
                actual = {tuple(map(int, sample[:4])) for sample in samples}
                if actual != expected or len(samples) != len(expected):
                    raise ValueError(f'incomplete or changed benchmark inputs: {trial}/{mode}')
                for files, methods, diagnostics, sample, ns in samples:
                    rows.append(dict(round=trial, mode=mode, files=int(files),
                                     methods_per_file=int(methods), diagnostics=int(diagnostics),
                                     sample=int(sample), ns=int(ns)))
        args.output.parent.mkdir(parents=True, exist_ok=True)
        with args.output.open('w', newline='') as stream:
            writer = csv.DictWriter(stream, fieldnames=rows[0].keys())
            writer.writeheader()
            writer.writerows(rows)
        summary = {}
        for methods in (1, 16, 64):
            summary[methods] = {}
            for mode in ('before', 'current', 'after'):
                values = [row['ns'] for row in rows
                          if row['methods_per_file'] == methods and row['mode'] == mode]
                summary[methods][mode] = dict(samples=len(values), median_ns=statistics.median(values),
                                              min_ns=min(values), max_ns=max(values))
        metadata = dict(baseline=baseline_sha, source=source_sha,
                        recovery_source_sha256=hashlib.sha256((ROOT / 'src/call_recovery.rs').read_bytes()).hexdigest(),
                        rustc=run(['rustc', '--version'], stdout=subprocess.PIPE).stdout.strip(),
                        cpu=args.cpu, rounds=args.rounds, samples=args.samples,
                        baseline_supplied=bool(args.baseline_exe), binaries=hashes, summary=summary)
        args.output.with_suffix('.json').write_text(json.dumps(metadata, indent=2) + '\n')
        print(json.dumps(metadata, indent=2))


if __name__ == '__main__':
    main()
