"""Keep a verified SQLite snapshot before each systemd start."""
import os
import sqlite3
from contextlib import closing
from datetime import datetime, timezone
from pathlib import Path


def snapshot(root: Path) -> None:
    db = root / "data/state.sqlite"
    if not db.exists():
        return
    backups = root / "backups"
    backups.mkdir(mode=0o700, exist_ok=True)
    name = datetime.now(timezone.utc).strftime("herald-%Y%m%dT%H%M%S%fZ.sqlite")
    partial = backups / (name + ".partial")
    with closing(sqlite3.connect(db.as_uri() + "?mode=ro", uri=True)) as source:
        with closing(sqlite3.connect(partial)) as target:
            source.backup(target)
            if target.execute("PRAGMA quick_check").fetchall() != [("ok",)]:
                raise RuntimeError("SQLite snapshot failed validation")
    partial.replace(backups / name)
    for old in sorted(backups.glob("herald-*.sqlite"))[:-14]:
        old.unlink()


if __name__ == "__main__":
    os.umask(0o077)
    snapshot(Path(__file__).resolve().parent)
