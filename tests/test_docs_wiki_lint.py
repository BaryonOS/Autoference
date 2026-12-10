import json
from pathlib import Path
import runpy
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
            verified_full = git('rev-parse', 'HEAD')
            git('switch', 'main')
            git('merge', '--no-ff', 'verification', '-m', 'Merge verification branch')
            git('switch', 'verification')
            git('commit', '--allow-empty', '-m', 'Verify off-branch source')
            off_branch = git('rev-parse', '--short', 'HEAD')
            git('switch', 'main')

            docs = root / 'docs/wiki'
            docs.mkdir(parents=True)
            (docs / 'index.md').write_text('[[source]]\n[[unrelated]]\n[[off-branch]]\n', encoding='utf-8')
            for page, title, source, stamp in (
                ('source', 'Source --- capability', 'source.py', verified),
                ('unrelated', 'Unrelated source', 'unrelated.py', verified_full),
                ('off-branch', 'Off-branch stamp', 'source.py', off_branch),
            ):
                (docs / f'{page}.md').write_text(
                    f'---\ntitle: {title}\ntype: reference\nverified_at: {stamp}\n'
                    f'sources:\n  - code: {source}\n---\n\n# {title}\n',
                    encoding='utf-8',
                )

            report = json.loads(subprocess.check_output(
                [sys.executable, str(LINTER), '--root', directory, '--docs-dir', 'docs/wiki', '--json'],
                text=True,
            ))
            self.assertEqual(report['stale_pages'], [{'page': 'source', 'commits': 1}])
            self.assertEqual(report['unverified'], 1)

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
            self.assertIn(f'off-branch -- verified_at {off_branch} is not an ancestor of HEAD', status)

            page = docs / 'source.md'
            git('add', str(page))
            git('commit', '-m', 'Record wiki source')
            page.write_text(page.read_text(encoding='utf-8') + '\n++ b/content\n', encoding='utf-8')
            git('commit', '-am', 'Add a line resembling a diff header')
            head = git('rev-parse', '--short', 'HEAD')
            changes = runpy.run_path(str(LINTER))['hunks'](root, {head}, docs)
            self.assertIn('+++ b/content', changes[(head, 'docs/wiki/source.md')])

    def test_duplicate_page_names_are_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            docs = root / 'docs/wiki'
            for category in ('reference', 'operations'):
                parent = docs / category
                parent.mkdir(parents=True)
                (parent / 'setup.md').write_text(
                    '---\ntitle: Setup\ntype: reference\nverified_at: unknown\n---\n', encoding='utf-8',
                )
            (docs / 'index.md').write_text('[[setup]]\n', encoding='utf-8')
            result = subprocess.run(
                [sys.executable, str(LINTER), '--root', directory, '--docs-dir', 'docs/wiki', '--json'],
                capture_output=True, text=True, check=False,
            )
            self.assertEqual(result.returncode, 1, result.stderr)
            self.assertEqual(json.loads(result.stdout)['problem_list'], [
                'duplicate page name: operations/setup.md and reference/setup.md',
            ])
