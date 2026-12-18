<p align="center"><img src=".github/readme/icon.png" width="80" height="80" alt="Herald"></p>
<h1 align="center">Herald</h1>
<p align="center">Run several Discord community bots on one host and manage each server from Discord or the CLI.</p>
<p align="center"><a href="docs/operations/00_development.md"><strong>Get started</strong></a> · <a href="docs/README.md">Docs</a> · <a href="https://discord.gg/hAU3UdtyWr">Discord</a></p>

![Welcome, Kyle. A personalized card rendered by Herald.](.github/readme/welcome.png)

**Herald** is an open-source (MIT) self-hosted Rust Discord community bot
(`twilight-gateway`, `twilight-http`, bundled SQLite) for communities and
operators running multiple bot applications on one host via rootless Podman
Quadlet. It manages temporary voice rooms, onboarding welcome cards, starter
roles, and per-server settings from Discord or the host CLI.

## What you get

- Join a voice lobby to create a temporary room. Use `/room` to rename, limit or lock it.

- Administrators choose a welcome channel and starter role with native Discord
  selectors. Edit the greeting in a modal and preview it privately before enabling delivery.
- New members receive a personalized card and a Markdown greeting. Both
  onboarding features start disabled and can run independently.
- Server managers open a private `/config` panel to enable **Show user ID**.
- Members can then right-click a user and choose **Apps → Show user ID**.
  The result is private. The menu remains visible when disabled.
- A personal or server install supports `/about` to identify the application.
- Operators can read and change the same settings over SSH. Changes apply
  on the next interaction. Reopen an existing panel to refresh its display.

## Quickstart

With Rustup, just, Python 3, CMake and a C compiler, try an offline example.

```sh
just setup
just dev
just preview Kyle
```

The example reads a setting for synthetic IDs and writes a card to
`.herald/welcome.png`. Try a change.

```console
$ target/debug/herald config 1 2 on
{"application":"1","guild":"2","lookup":true}
```

See [Discord setup](docs/operations/00_development.md) before registering commands.
This first slice supports one shard per application and reads token files at startup.

## Contributing

Run `just check-all` and follow the [contribution guide](CONTRIBUTING.md).
Report vulnerabilities [privately](SECURITY.md).

## License

[MIT](LICENSE). The bundled Liberation Sans font is distributed under the
[SIL Open Font License](assets/OFL.txt).

## Production

See [release and recovery](docs/operations/01_release.md) for rootless Quadlet
installation, automatic updates, backups and SSH administration.
