# Architecture and hosting

[Twilight](https://github.com/twilight-rs/twilight) lets Herald own each
gateway and HTTP client independently. [Poise](https://github.com/serenity-rs/poise)
provides richer command parsing, which matters less for this small command set.
[Bathbot](https://github.com/MaxOhn/Bathbot) is a useful reference for separating
gateway handling from command execution.

Only the interaction handler responds. An independent bounded observer receives
event categories and may skip events under load. It is unsuitable for durable
moderation records. Interaction work has a per-tenant concurrency cap. Excess
requests time out. Tenants share a process and SQLite, so isolation is logical.
Use separate deployments for mutually untrusted operators.

SQLite is authoritative on a single host. Both entry points use the same
application and guild key. Explicit on/off actions make retries safe.
The CLI trusts filesystem access. Reserve SSH access for operators.

## Deployment

A version tag promotes one tested image to the release channel. Rootless
Podman pulls it from GHCR and systemd waits for SQLite and Discord readiness.
Gateway acknowledgements refresh local markers. Old markers expire if the
event loop stalls. Keep the token mount read-only and the data directory
writable. Only outbound Discord access and SSH are required.
See [release and recovery](../operations/01_release.md).

## Onboarding

Join events use a bounded queue per application, separate from interaction
capacity. A burst beyond the queue limit is logged and skipped. Pending joins
are in memory and do not survive restart. Welcome delivery and role assignment
run concurrently so a missing channel cannot suppress role assignment.
Both actions are opt-in. The role is checked again on every join.

The card renderer caches a decoded background and draws the Discord username
locally. It uses a short fallback when the font cannot represent a name.
The adjacent Discord mention keeps the full identity accessible. The image
does not require public hosting or calls to an image generation service.
