
setup:
    cargo fetch --locked

dev:
    cargo run --locked -- config 1 2 get

check-changed: lint test

check-all: check-changed build

test:
    cargo test --locked --all-targets
    python3 -m unittest discover -s tests

lint: check-scripts
    cargo fmt --check
    cargo clippy --locked --all-targets -- -D warnings

check-scripts:
    python3 -m py_compile deploy/backup.py scripts/remote.py
    bash -n scripts/local.sh
    sh -n scripts/compose-smoke.sh

fmt:
    cargo fmt

build:
    cargo build --locked

clean:
    cargo clean

preview name="Kyle":
    mkdir -p .herald
    cargo run --locked -- card {{quote(name)}} .herald/welcome.png

image:
    podman build -t localhost/herald:local .

smoke: image
    podman run --rm --network none localhost/herald:local config 1 2 get

compose-smoke: image
    mkdir -p .herald
    sh scripts/compose-smoke.sh

inspect:
    bash scripts/local.sh inspect

local: build
    bash scripts/local.sh serve

register-local: build
    bash scripts/local.sh register

[positional-arguments]
remote +args:
    @python3 scripts/remote.py "$@"
