#!/usr/bin/env python3
"""Measure ordinary/controlled parsing against an unchanged archived revision.

Builds finish before timing; the baseline is sampled before and after the current
binary. Only a temporary benchmark harness is changed in the archived checkout.
No production sources, frozen compatibility baselines or Git refs are rewritten.
"""
import argparse
import csv
import json
import os
from pathlib import Path
import re
import statistics
import subprocess
import tarfile
import tempfile

ROOT = Path(__file__).resolve().parents[1]
MANIFEST = Path('tests/fixtures/compiler-client/Cargo.toml')
HARNESS = Path('tests/fixtures/compiler-client/tests/source_parse_control_evidence.rs')
TEST = 'measure_source_parse_control_overhead'


def run(command, **kwargs):
    return subprocess.run(command, cwd=ROOT, check=True, text=True, **kwargs)


def build(manifest, env):
    result = run(['cargo', 'test', '--release', '--locked', '--no-run',
                  '--message-format=json', '--manifest-path', str(manifest),
                  '--test', HARNESS.stem], env=env, stdout=subprocess.PIPE)
    return next(row['executable'] for row in map(json.loads, result.stdout.splitlines())
                if row.get('executable'))


def baseline_harness():
    source = (ROOT / HARNESS).read_text()
    source = source[source.index('fn inputs('):]
    source = source.replace('let token = Arc::new(CancellationToken::new());',
                            'assert!(!controlled, "baseline uses the ordinary API only");', 1)
    start = source.index('        let result = if controlled {')
    end = source.index('        results.push(result);', start)
    source = source[:start] + ('        let result = parse_source(id, text, '
                              'Default::default()).unwrap();\n') + source[end:]
    return ('// Temporary benchmark harness; production baseline is unchanged.\n'
            'use dotty::core::{NameInterner, SourceId};\n'
            'use dotty::parse_source;\nuse std::time::Instant;\n' + source)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--baseline', default='799d127b3f')
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--rounds', type=int, default=3)
    parser.add_argument('--cpu', type=int, help='optional Linux CPU affinity for timing only')
    args = parser.parse_args()
    baseline_sha = run(['git', 'rev-parse', args.baseline], stdout=subprocess.PIPE).stdout.strip()
    source_sha = run(['git', 'rev-parse', 'HEAD'], stdout=subprocess.PIPE).stdout.strip()
    env = os.environ.copy()
    env.setdefault('CARGO_TARGET_DIR', str(ROOT / 'target/source-parsing-control'))
    env['CARGO_INCREMENTAL'] = '0'
    with tempfile.TemporaryDirectory(prefix='dotty-parse-baseline-') as scratch:
        scratch = Path(scratch)
        archive = scratch / 'baseline.tar'
        run(['git', 'archive', '--format=tar', f'--output={archive}', baseline_sha])
        checkout = scratch / 'source'
        checkout.mkdir()
        with tarfile.open(archive) as stream:
            stream.extractall(checkout, filter='data')
        (checkout / HARNESS).write_text(baseline_harness())
        baseline = build(checkout / MANIFEST, env)
        current = build(ROOT / MANIFEST, env)
        if args.cpu is not None:
            if args.cpu not in os.sched_getaffinity(0):
                raise ValueError('requested CPU is outside the allowed affinity')
            os.sched_setaffinity(0, {args.cpu})
        if args.rounds < 1:
            raise ValueError('rounds must be positive')
        rows = []
        for trial in range(args.rounds):
            for phase, binary, is_baseline in [('before', baseline, True),
                                               ('current', current, False),
                                               ('after', baseline, True)]:
                mode_env = env.copy()
                if is_baseline:
                    mode_env['DOTTY_PARSE_BENCH_BASELINE'] = '1'
                else:
                    mode_env.pop('DOTTY_PARSE_BENCH_BASELINE', None)
                result = run([binary, TEST, '--exact', '--ignored', '--nocapture'],
                             env=mode_env, capture_output=True)
                samples = re.findall(r'^parse-control-sample,([^,]+),(\d+),([^,]+),(\d+)$',
                                     result.stderr, re.MULTILINE)
                for case, pair, mode, micros in samples:
                    rows.append(dict(round=trial, run=phase, case=case, pair=int(pair),
                                     mode='baseline' if is_baseline else mode, micros=int(micros)))
            assert len(rows) == 72 * (trial + 1), 'unexpected benchmark sample coverage'
    with args.output.open('w') as stream:
        writer = csv.DictWriter(stream, fieldnames=['round', 'run', 'case', 'pair', 'mode', 'micros'],
                                lineterminator='\n')
        writer.writeheader()
        writer.writerows(rows)
    summary = dict(baseline=baseline_sha, source=source_sha, cpu=args.cpu, rounds=args.rounds, cases={})
    for case in sorted({row['case'] for row in rows}):
        summary['cases'][case] = {}
        for mode in ['baseline', 'ordinary', 'controlled']:
            values = [row['micros'] for row in rows if row['case'] == case and row['mode'] == mode]
            summary['cases'][case][mode] = dict(median=statistics.median(values),
                                                minimum=min(values), maximum=max(values), n=len(values))
    print(json.dumps(summary, indent=2))


if __name__ == '__main__':
    main()
