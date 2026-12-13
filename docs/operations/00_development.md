# Development

Run `just setup dev` from the checkout. Run `just check-all` for CI parity.
The shell may override paths listed in [.env.example](../../.env.example).
Each worktree defaults to its own state directory.

## Connect a dedicated Discord application

1. Enable Guild Install and optionally User Install in the Discord Developer Portal.
   Include applications.commands for both and bot for the guild install.
   Leave the Interactions Endpoint URL empty for Gateway delivery.
   Enable **Bot → Privileged Gateway Intents → Server Members Intent** for each
   application. Install on a test guild. Give the bot View Channel, Send
   Messages and Attach Files in the chosen text channel. For auto-roles, give
   it Manage Roles and place its role above the starter role. No bot
   Administrator permission is needed.
2. Mount a raw bot token at `$HERALD_TOKENS/<application-id>.token` for each
   app. The default directory is `.herald/tokens`. Restrict access to the
   service account. Never paste tokens into Discord or pass them as arguments.
3. Run `just build`. For each dedicated app run
   `target/debug/herald register APP_ID` with its numeric ID. This replaces
   **all global commands** on that application. Registration refuses to remove unrelated commands. Register again after adding User Install.
4. Start `target/debug/herald serve`. Check for a ready line per application.
   Restart after adding or rotating credentials. A failed tenant needs a restart.
5. Use `/config` with Manage Server. Test **Apps → Show user ID** before
   and after enabling it. Check `/about` from a personal install.

## Operator access

Run `herald config APP_ID GUILD_ID get` on the host with the same database
path as the service. Replace `get` with `on` or `off` to write. IDs are decimal
strings in JSON. For a container, use SSH and `podman exec herald herald config
APP_ID GUILD_ID get` with the actual container name and binary on PATH.

## Check onboarding

Open `/config` as a server administrator. Edit the greeting first and use
**Preview card** to see it privately. Messages accept up to 500 UTF-16 code
units of Discord Markdown. All pings are suppressed. Select a text channel
to enable delivery, or clear the selection to disable it.

Select a starter role independently. Use an unmanaged role without guild
permissions. Review channel overrides before enabling it because even a role
without guild permissions can grant private channel access. Clear the
selection to stop future assignments. Previously assigned roles stay in place.
Test with a consenting non-bot member joining the test guild.

The operator CLI accepts numeric IDs and prints JSON. Substitute the placeholders
in these commands. The CLI stores the selection locally. Discord validates
the destination and permissions when a member joins.

```sh
herald welcome APP_ID GUILD_ID get
herald welcome APP_ID GUILD_ID message 'Read the **rules** and introduce yourself.'
herald welcome APP_ID GUILD_ID channel CHANNEL_ID
herald welcome APP_ID GUILD_ID role ROLE_ID
herald welcome APP_ID GUILD_ID role off
herald welcome APP_ID GUILD_ID channel off
```

## Rootless Podman

Use Linux with Podman and a Compose provider supporting keep-id. Run
`just smoke` to build the release image and check SQLite with networking
disabled. Run `just compose-smoke` to check the read-only token mount and
state across two disposable containers. The build downloads toolchain and crate dependencies.

Run Compose as a dedicated service account. Set `HERALD_TOKENS` to an absolute
directory owned by that account (0700, token files 0600). The bind mount
uses a private SELinux label. Use a dedicated directory. SQLite lives on the
named state volume. The stack publishes no ports.

```sh
podman compose config
podman compose run --rm herald register APP_ID
podman compose up -d
podman compose logs --tail 30 herald
podman compose exec herald herald welcome APP_ID GUILD_ID get
```

Register once per dedicated application after checking the command replacement
warning above. Stop with `podman compose down` and preserve the state volume.
For a manual upgrade, back up SQLite while stopped, rebuild the image and
recreate the container. Keep the prior image digest and backup together.

## Local test with a single bot

On Linux with Bash, curl and jq, create a private `.env` with mode 0600.
Set only `HERALD_BOT_TOKEN` to the raw token. Run `just inspect` to check the
bot identity, visible guilds and existing global commands without writing to
Discord. Run `just register-local` only for a dedicated application to sync its global commands. Run `just local` to serve an already registered application. Stop
with Ctrl+C. Keep the token out of command arguments and shell history.
The local helper reads one literal assignment and removes its temporary
token file on normal exit. Production uses mounted files.

## Temporary voice rooms

Create a public voice lobby under a public category with no custom Connect
overrides. Give Herald View Channel, Connect, Move Members, Manage Channels
and Manage Roles for that category. Set the lobby using
`just remote voice APP_ID GUILD_ID CHANNEL_ID`. Substitute `get` to inspect
or `off` to disable new rooms. Register commands when upgrading from 0.1.

Joining the lobby moves a member into their own room. While connected,
the creator can run `/room name:Study limit:4 lock:True`. All fields are optional.
Use zero to clear the limit. Lock denies Connect to everyone except those
with overriding permissions. Existing participants stay connected. The
owner can return through the lobby. An empty room expires after about
30–40 seconds. Each server can have 20 temporary rooms per application.
Herald stores ownership in SQLite and rebuilds occupancy from the Gateway
on startup. Keep the database when upgrading.
