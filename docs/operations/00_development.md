# Development

Run `make setup dev` from the checkout. Run `make check-all` for CI parity.
The shell may override paths listed in [.env.example](../../.env.example).
Each worktree defaults to its own state directory.

## Connect a dedicated Discord application

1. Enable Guild Install and User Install in the Discord Developer Portal.
   Include applications.commands for both and bot for the guild install.
   Leave the Interactions Endpoint URL empty for Gateway delivery.
   Install the application on a test server.
2. Mount a raw bot token at `$HERALD_TOKENS/<application-id>.token` for each
   app. The default directory is `.herald/tokens`. Restrict access to the
   service account. Never paste tokens into Discord or pass them as arguments.
3. Run `make build`. For each dedicated app run
   `target/debug/herald register APP_ID` with its numeric ID. This replaces
   **all global commands** on that application. Skip registration on ordinary restarts.
4. Start `target/debug/herald serve`. Check for a ready line per application.
   Restart after adding or rotating credentials. A failed tenant needs a restart.
5. Use `/config` with Manage Server. Test **Apps → Show user ID** before
   and after enabling it. Check `/about` from a personal install.

## Operator access

Run `herald config APP_ID GUILD_ID get` on the host with the same database
path as the service. Replace `get` with `on` or `off` to write. IDs are decimal
strings in JSON. For a container, use SSH and `podman exec herald herald config
APP_ID GUILD_ID get` with the actual container name and binary on PATH.
