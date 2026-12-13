# Release and recovery

## Publish

Bump the Cargo version and lockfile, run `just check-all` and land the change
on main. Push a stable tag matching the package version, for example
`git push origin v0.1.0` after tagging that commit. The release workflow checks
the tag and ancestry, reruns the checks, builds the Containerfile and exercises
the image offline. It publishes the version and commit tags to GHCR before
creating the GitHub release and promoting the image to `release`.
Keep the package private. The workflow never needs a host SSH key.

## Install on a Linux host

Use a dedicated rootless Podman account with user systemd, lingering and
Python 3. Check the image namespace in [the Quadlet](../../deploy/herald.container)
when self-hosting. Configure a persistent registry login for private pulls.
Keep the credential in the host's protected auth file. Do not copy it into Git.

```sh
umask 077
mkdir -p ~/services/herald/{data,tokens,backups} ~/.config/{containers/systemd,systemd/user}
podman login --authfile ~/.config/containers/herald-auth.json ghcr.io
podman pull --authfile ~/.config/containers/herald-auth.json ghcr.io/kylederzweite/herald:release
install -m 600 deploy/backup.py ~/services/herald/backup.py
install -m 600 deploy/herald.container ~/.config/containers/systemd/herald.container
```

Provision one 0600 token file per app as described in [Discord setup](00_development.md).
Stop any other instance using the same token. Keep the data and token
directories private. Set the user manager's Podman registry credentials so
pulls still work after reboot. Verify both a normal pull and the timer's dry run.

```sh
systemctl --user daemon-reload
systemctl --user start herald.service
podman exec herald herald health
podman exec herald herald register APP_ID
podman auto-update --dry-run
systemctl --user enable --now podman-auto-update.timer
```

Register only dedicated apps. Repeat registration when the command schema or
installation modes change. The Quadlet starts with the user default target.
The host's existing timer controls rollout frequency. A service start succeeds
after the container reports healthy. Check the journal and the running digest
after every rollout. Host unit and backup script changes require separate installation.

## Operate

Set `HERALD_SSH` to an SSH alias or save it in the ignored `.herald/ssh-host`.
Use `just remote health` and `just remote welcome APP_ID GUILD_ID get` from
the checkout. Only trusted operators should have this SSH access.
On the host, use `journalctl --user -u herald.service` for lifecycle events.
A healthy service requires a readable SQLite schema and fresh gateway activity
for every configured application. A prolonged Discord outage or one bad token
can therefore restart the whole instance.

## Roll back

Before each restart the host backs up SQLite and checks the snapshot.
The last 14 snapshots stay on the same host. Include them in off-host backups.
Do not rely on an image rollback to undo schema changes.

1. Stop `herald.service`. Save the current database and its sidecars together.
2. Pin the Quadlet's Image to a known good version or digest and remove
   AutoUpdate while investigating. Pull that image explicitly.
3. For an incompatible migration, move the failed database and sidecars aside
   and restore a verified matching snapshot as `~/services/herald/data/state.sqlite`.
   Confirm the recovery point before discarding newer state.
4. Reload the user manager, start the unit and verify `herald health` in the
   container. Restore the release channel after a fixed tag has shipped.
