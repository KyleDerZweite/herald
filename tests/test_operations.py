import shlex
import sqlite3
import tempfile
import unittest
from contextlib import closing
from pathlib import Path
from unittest.mock import patch

from deploy.backup import snapshot
from scripts.remote import COMMANDS, USAGE, main


class Operations(unittest.TestCase):
    def test_snapshot_retains_only_recent_consistent_copies(self):
        with tempfile.TemporaryDirectory(dir=".") as name:
            root = Path(name).resolve()
            snapshot(root)
            self.assertFalse((root / "backups").exists())
            (root / "data").mkdir()
            db = root / "data/state.sqlite"
            with closing(sqlite3.connect(db)) as conn:
                conn.execute("PRAGMA journal_mode=WAL")
                conn.execute("CREATE TABLE state (n INTEGER)")
                for i in range(16):
                    conn.execute("INSERT INTO state VALUES (?)", (i,))
                    conn.commit()
                    snapshot(root)
            files = sorted((root / "backups").glob("*.sqlite"))
            self.assertEqual(len(files), 14)
            with closing(sqlite3.connect(files[-1])) as saved:
                self.assertEqual(saved.execute("SELECT max(n) FROM state").fetchone(), (15,))

    @patch.dict("os.environ", {"HERALD_SSH": "example"})
    @patch("os.execlp")
    def test_remote_preserves_literal_message(self, execute):
        args = ["welcome", "1", "2", "message", "Welcome, 'friend'! $(whoami)"]
        main(args)
        self.assertEqual(shlex.split(execute.call_args.args[-1]),
                         ["podman", "exec", "herald", "herald", *args])
        with self.assertRaises(SystemExit) as rejected:
            main(["register", "1"])
        self.assertIn("voice", str(rejected.exception))

    def test_usage_lists_every_allowed_command(self):
        for command in COMMANDS:
            self.assertIn(command, USAGE)

    @patch.dict("os.environ", {"HERALD_SSH": "example"})
    @patch("os.execlp")
    def test_remote_allows_voice(self, execute):
        args = ["voice", "1", "2", "42"]
        main(args)
        self.assertEqual(shlex.split(execute.call_args.args[-1]),
                         ["podman", "exec", "herald", "herald", *args])

    @patch.dict("os.environ", {"HERALD_SSH": "example"})
    @patch("os.execlp")
    def test_remote_rejects_unknown_command_without_exec(self, execute):
        with self.assertRaises(SystemExit):
            main(["frobnicate"])
        execute.assert_not_called()
