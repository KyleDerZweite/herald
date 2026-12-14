# Herald

Discord and the host CLI share one configuration path. State is scoped by
application and guild. Component permissions can change after a panel opens.
A second gateway can duplicate events. Command registration replaces the live
global set. `just dev` runs offline with synthetic IDs.
See [architecture](docs/internals/01_architecture.md).
