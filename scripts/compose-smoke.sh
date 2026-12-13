#!/bin/sh
set -eu

# Use a unique project so cleanup can only touch this run's test volume.
export HERALD_TOKENS
HERALD_TOKENS=$(mktemp -d "$PWD/.herald/smoke.XXXXXXXX")
project="herald-smoke-$$"
compose() {
    podman compose -p "$project" -f compose.yaml "$@"
}
cleanup() {
    compose down -v
    rm -f "$HERALD_TOKENS/1.token"
    rmdir "$HERALD_TOKENS"
}
trap cleanup EXIT
umask 077
printf 'invalid fixture\n' > "$HERALD_TOKENS/1.token"
compose run --rm herald welcome 1 2 channel 42
compose run --rm herald welcome 1 2 get | grep -F '"channel":"42"'
compose run --rm --entrypoint /bin/sh herald -ec 'test -r /run/herald/1.token && test ! -w /run/herald/1.token && test -w /data && test ! -w /'
