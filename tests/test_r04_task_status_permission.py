"""R04.1: verify the read-only task status command has the intended ACL.
This checks checked-in declarations, not a running GUI or physical workload.
"""
import json
from pathlib import Path
import re
import unittest

ROOT = Path(__file__).resolve().parents[1] / "essential" / "src-tauri"


class TaskStatusPermissionTests(unittest.TestCase):
    def test_registered_read_only_command_is_granted_to_main(self):
        manifest = (ROOT / "build.rs").read_text(encoding="utf-8")
        commands = re.search(r"\.commands\(&\[(.*?)\]\)", manifest, re.S)
        self.assertIsNotNone(commands)
        self.assertEqual(re.findall(r'"local_task_status"', commands.group(1)), ['"local_task_status"'])
        capability = json.loads((ROOT / "capabilities" / "essential-status.json").read_text(encoding="utf-8"))
        self.assertEqual(capability["windows"], ["main"])
        self.assertEqual(capability["permissions"].count("allow-local-task-status"), 1)
        task_permissions = [p for p in capability["permissions"] if "local-task-" in p]
        self.assertEqual(task_permissions, ["allow-local-task-status"])
        source = (ROOT / "src" / "lib.rs").read_text(encoding="utf-8")
        handler = re.search(r"tauri::generate_handler!\[(.*?)\]", source, re.S)
        self.assertIsNotNone(handler)
        self.assertIn("local_task_status", re.findall(r"\b\w+\b", handler.group(1)))


if __name__ == "__main__":
    unittest.main()
