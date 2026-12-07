#!/usr/bin/env python3
"""Verify import hashes, local links, catalog, prospective schema and minimal citation metadata."""
import hashlib
import json
import pathlib
import re
import subprocess

ROOT = pathlib.Path(__file__).resolve().parents[1]
IMPORT_COMMIT = 'b5e4a47a32e5219bf5c3a366d2e852a167cccaf9'


def require(condition, message):
    if not condition:
        raise AssertionError(message)


def main():
    inventory = json.loads((ROOT / 'research/provenance/release-archives.json').read_text())
    imported = next(a for a in inventory['archives'] if a['version'] == '0.1.1')
    for f in imported['members']:
        if f['import_path'] is not None:
            # Check the immutable import commit in Git checkouts; an extracted initial
            # distribution without Git history can verify the current source snapshot.
            if (ROOT / '.git').exists():
                data = subprocess.check_output(['git', 'show', IMPORT_COMMIT + ':' + f['import_path']], cwd=ROOT)
            else:
                data = (ROOT / f['import_path']).read_bytes()
            require(hashlib.sha256(data).hexdigest() == f['sha256'],
                    'Initial import hash mismatch: ' + f['import_path'])
    catalog_obj = json.loads((ROOT / 'catalog-template.json').read_text())
    catalog = catalog_obj['parameters']
    require(isinstance(catalog, list) and bool(catalog), 'Catalog must contain entries')
    require(len({x['name'] for x in catalog}) == len(catalog), 'Duplicate catalog names')
    import yaml  # Verification dependency; not required for inference.
    citation = yaml.safe_load((ROOT / 'CITATION.cff').read_text(encoding='utf-8'))
    require(citation['cff-version'] == '1.2.0' and citation['title'] == 'Autoference', 'Citation identity')
    require(bool(citation['version']) and bool(citation['authors']), 'Citation version/author')
    require(re.fullmatch(r'[0-9a-f]{40}', citation['commit']), 'Citation commit')
    schema = json.loads((ROOT / 'datasets/schemas/experiment-v1.schema.json').read_text())
    fixture = json.loads((ROOT / 'datasets/examples/synthetic-experiment.json').read_text())
    require(fixture['synthetic'] is True, 'Fixture must be labelled synthetic')
    try:
        from jsonschema import Draft202012Validator, FormatChecker
    except ImportError:
        print('SKIP full JSON Schema validation: optional jsonschema not installed')
    else:
        Draft202012Validator.check_schema(schema)
        validator = Draft202012Validator(schema, format_checker=FormatChecker())
        validator.validate(fixture)
        require(not validator.is_valid(dict(fixture, context_capacity=262144)), 'Reduced context accepted')
        require(not validator.is_valid(dict(fixture, synthetic=False)), 'Unverified real result accepted')
    from summarize_dataset import summarize
    require(not summarize([fixture])['groups'], 'Synthetic fixture leaked into summary')
    require(summarize([fixture], True)['groups'][0]['n'] == 1, 'Explicit synthetic summary failed')
    paths = [p for p in ROOT.rglob('*.md') if not any(x.startswith('.') or x in ('build','dist') for x in p.relative_to(ROOT).parts)]
    count = 0
    for p in paths:
        for target in re.findall(r'(?<!!)\[[^\]\n]+\]\(([^)\n]+)\)', p.read_text(encoding='utf-8')):
            if target.startswith(('https://','http://','mailto:','#')):
                continue
            dest = target.split('#', 1)[0]
            require((p.parent / dest).exists(), f'Broken local link: {p.relative_to(ROOT)} -> {target}')
            count += 1
    print(f'Verified {sum(f["import_path"] is not None for f in imported["members"])} imported files, {len(catalog)} catalog entries, {count} local links, citation metadata, schema fixture and synthetic exclusion.')
    print('CFF full schema validation is a separate CI check. External URL availability is not checked.')


if __name__ == '__main__':
    main()
