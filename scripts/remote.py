"""Run the operator CLI on a configured SSH host."""
import os
import shlex
import sys
from pathlib import Path


def main(args: list[str]) -> None:
    if not args or args[0] not in ("health", "config", "welcome", "voice"):
        raise SystemExit("usage: just remote health | config ... | welcome ...")
    target = os.environ.get("HERALD_SSH")
    if not target:
        path = Path(".herald/ssh-host")
        if not path.is_file():
            raise SystemExit("Set HERALD_SSH or write the SSH alias to .herald/ssh-host")
        target = path.read_text().strip()
    if not target or target.startswith("-") or any(c.isspace() for c in target):
        raise SystemExit("Invalid SSH destination")
    command = shlex.join(["podman", "exec", "herald", "herald", *args])
    os.execlp("ssh", "ssh", "-oBatchMode=yes", "-oStrictHostKeyChecking=yes", "--", target, command)


if __name__ == "__main__":
    main(sys.argv[1:])
