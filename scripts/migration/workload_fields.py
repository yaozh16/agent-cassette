"""Rename workload fields in an offline operation directory."""
import argparse
import json
from pathlib import Path


def rename(row, old, new):
    if old in row:
        row[new] = row.pop(old)


def profile(data):
    rename(data, 'workload_id', 'name')
    for entry in data.get('entries', []):
        rename(entry, 'template', 'sandbox_template')


def dataset(data):
    rename(data, 'templates', 'sandbox_template_map')


def template(data):
    runtime = data.get('runtime', {})
    for key in ('type', 'slice_marker', 'cgroup_environment'):
        runtime.pop(key, None)


def job(data):
    rename(data, 'template', 'job_template')
    rename(data, 'workload', 'workload_profile')
    if isinstance(data.get('job_template'), dict):
        template(data['job_template'])
        dataset(data['dataset'])
        profile(data['workload_profile'])


def transform(path, convert, apply):
    multiple = path.suffix == '.jsonl'
    pending = path.with_suffix('.migrating')
    changed = False
    try:
        with path.open() as source:
            target = pending.open('x') if apply else None
            try:
                for line in source if multiple else [source.read()]:
                    row = json.loads(line)
                    before = json.dumps(row)
                    convert(row)
                    changed |= json.dumps(row) != before
                    if target:
                        target.write(json.dumps(row, ensure_ascii=False) + '\n')
            finally:
                if target:
                    target.close()
                    if not changed:
                        pending.unlink()
        if changed:
            print(path)
            if apply:
                pending.chmod(path.stat().st_mode)
                pending.replace(path)
    except (ValueError, KeyError, TypeError, AttributeError) as error:
        if apply:
            pending.unlink(missing_ok=True)
        print(f'Skipped {path}: {error}')


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument('root', type=Path, help='workloads directory')
    cli.add_argument('--apply', action='store_true')
    args = cli.parse_args()
    for pattern, convert in [('datasets/*.json', dataset), ('profiles/*.json', profile),
                             ('templates/*.json', template), ('jobs/*/job.json', job),
                             ('jobs/*/status.json', job), ('jobs/*/report.json', job),
                             ('jobs/*/tasks/results.jsonl', lambda row: rename(row, 'template', 'sandbox_template'))]:
        for path in args.root.glob(pattern):
            transform(path, convert, args.apply)


if __name__ == '__main__':
    main()
