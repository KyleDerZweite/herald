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

## Deployment direction

Publish tested OCI images with a version tag and a moving stable tag.
Run one rootless Podman Quadlet with a persistent state volume and read-only
secret mounts. Use the [auto-update timer](https://docs.podman.io/en/latest/markdown/podman-auto-update.1.html)
with registry updates after adding service readiness and a rollback test.
Keep the previous digest and a compatible database backup. This pipeline is
not installed. Outbound Gateway connections and SSH suffice without a public API.
