# Herald

Herald is a self-hosted Discord community bot. Keep one Rust binary and one
configuration path for both Discord and trusted host operators.

- Read the [glossary](docs/internals/00_glossary.md) and
  [architecture](docs/internals/01_architecture.md) before changing scope.
- Scope all guild state by application and guild. Recheck permissions on every
  component action. Never log Discord payloads or credentials.
- Use isolated worktree defaults and synthetic IDs. Registration replaces the
  global command set. Never register against a live app during tests.
- Run `just setup`, then `just dev` for the offline example. Run
  `just check-changed` locally and `just check-all` before handoff.
- Cover both entry points and isolation in tests. Update the
  [runbook](docs/operations/00_development.md) when behavior changes.
