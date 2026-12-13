<p align="center"><a href="https://kylehub.dev"><img src=".github/readme/icon.png" width="80" height="80" alt="Herald"></a></p>
<h1 align="center">Herald</h1>
<p align="center">Run several Discord community bots on one host and manage each server from Discord or the CLI.</p>
<p align="center"><a href="docs/operations/00_development.md"><strong>Get started</strong></a> · <a href="docs/README.md">Docs</a> · <a href="https://kylehub.dev">Kyle Studios</a> · <a href="https://discord.gg/hAU3UdtyWr">Discord</a></p>

## What you get

- Server managers open a private `/config` panel to enable **Show user ID**.
- Members can then right-click a user and choose **Apps → Show user ID**.
  The result is private. The menu remains visible when disabled.
- A personal or server install supports `/about` to identify the application.
- Operators can read and change the same setting over SSH. Changes apply
  on the next interaction. Reopen an existing panel to refresh its display.

## Quickstart

With Rustup, Make, CMake and a C compiler, try an offline example.

```sh
make setup
make dev
```

The example reads a disabled setting for synthetic IDs. Try a change.

```console
$ target/debug/herald config 1 2 on
{"application":"1","guild":"2","lookup":true}
```

See [Discord setup](docs/operations/00_development.md) before registering commands.
This first slice supports one shard per application and reads token files at startup.

## Contributing

Run `make check-all` and follow the [contribution guide](CONTRIBUTING.md).
Report vulnerabilities [privately](SECURITY.md).

## License

[MIT](LICENSE)
