#!/usr/bin/env bash
set +x
set -euo pipefail
umask 077
if [[ ! -f .env || -L .env || ! -O .env || $(stat -c %a .env) != 600 ]]; then
    echo 'Expected a private .env owned by this user (chmod 600 .env).' >&2
    exit 1
fi
# Read one literal assignment. Never execute .env as shell code.
token=''
while IFS= read -r line || [[ -n $line ]]; do
    case "$line" in
        HERALD_BOT_TOKEN=*) token=${line#*=} ;;
    esac
done < .env
unset line
if [[ ! $token =~ ^[A-Za-z0-9._-]+$ ]]; then
    echo 'Set HERALD_BOT_TOKEN in .env to a raw bot token.' >&2
    exit 1
fi
version=$(awk -F'"' '/^\[package\]/{in_package=1} in_package && /^version = /{print $2; exit}' Cargo.toml 2>/dev/null || true)
user_agent="DiscordBot (https://github.com/KyleDerZweite/herald, ${version:-dev})"
api() {
    printf 'Authorization: Bot %s\n' "$token" |
        curl -q --fail --silent --show-error --max-time 12 --header @- \
        --user-agent "$user_agent" \
        "https://discord.com/api/v10/$1"
}
app=$(api oauth2/applications/@me | jq -er '.id | select(test("^[0-9]+$"))')
case "${1:-inspect}" in
    inspect)
        api users/@me | jq -c '{id,username,bot}'
        api users/@me/guilds | jq -c '[.[] | {id,name}]'
        api "applications/$app/commands" | jq -c '[.[] | {name,type}]'
        ;;
    serve|register)
        mkdir -p .herald
        dir=$(mktemp -d .herald/local.XXXXXXXX)
        trap 'rm -f "$dir/$app.token"; rmdir "$dir"' EXIT
        printf '%s' "$token" > "$dir/$app.token"
        unset token
        if [[ $1 == register ]]; then
            HERALD_TOKENS="$dir" target/debug/herald register "$app"
        else
            HERALD_TOKENS="$dir" target/debug/herald serve
        fi
        ;;
    *) echo 'Expected inspect, register or serve.' >&2; exit 1 ;;
esac
