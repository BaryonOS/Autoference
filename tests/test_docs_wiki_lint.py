import json
from pathlib import Path
import shlex
import shutil
import subprocess
import sys
import tempfile
import unittest


REPO = Path(__file__).resolve().parents[1]
LINTER = REPO / '.claude/scripts/docs-lint.py'


class WikiLintTests(unittest.TestCase):
    def test_source_change_on_other_side_of_merge_is_stale(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)

            def git(*args):
                return subprocess.check_output(
                    ['git', '-C', directory, *args], text=True, stderr=subprocess.PIPE,
                ).strip()

            git('init', '-b', 'main')
            git('config', 'user.name', 'Wiki fixture')
            git('config', 'user.email', 'wiki@example.invalid')
            git('config', 'commit.gpgsign', 'false')
            for name in ('source.py', 'unrelated.py'):
                (root / name).write_text('before\n', encoding='utf-8')
            git('add', 'source.py', 'unrelated.py')
            git('commit', '-m', 'Initial source')
            git('branch', 'verification')

            (root / 'source.py').write_text('after\n', encoding='utf-8')
            git('commit', '-am', 'Change documented source on main')
            git('switch', 'verification')
            git('commit', '--allow-empty', '-m', 'Verify sources on the other branch')
            verified = git('rev-parse', '--short', 'HEAD')
            git('switch', 'main')
            git('merge', '--no-ff', 'verification', '-m', 'Merge verification branch')

            docs = root / 'docs/wiki'
            docs.mkdir(parents=True)
            (docs / 'index.md').write_text('[[source]]\n[[unrelated]]\n', encoding='utf-8')
            for page in ('source', 'unrelated'):
                (docs / f'{page}.md').write_text(
                    f'---\ntitle: {page}\ntype: reference\nverified_at: {verified}\n'
                    f'sources:\n  - code: {page}.py\n---\n\n# {page}\n',
                    encoding='utf-8',
                )

            report = json.loads(subprocess.check_output(
                [sys.executable, str(LINTER), '--root', directory, '--docs-dir', 'docs/wiki', '--json'],
                text=True,
            ))
            self.assertEqual(report['stale_pages'], [{'page': 'source', 'commits': 1}])

            status_command = next(
                shlex.split(line)
                for line in (REPO / '.claude/commands/docs-status.md').read_text(encoding='utf-8').splitlines()
                if line.startswith('python3 .claude/scripts/docs-lint.py ')
            )
            fixture_linter = root / LINTER.relative_to(REPO)
            fixture_linter.parent.mkdir(parents=True)
            shutil.copyfile(LINTER, fixture_linter)
            status = subprocess.check_output(
                [sys.executable, *status_command[1:]], cwd=directory, text=True,
            )
            self.assertIn('1 stale', status)
            self.assertIn('source (1 commits)', status)
