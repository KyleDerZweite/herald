.PHONY: setup dev check-changed check-all test lint fmt build clean
setup:
	cargo fetch --locked
dev:
	cargo run --locked -- config 1 2 get
check-changed: lint test
check-all: check-changed build
test:
	cargo test --locked --all-targets
lint:
	cargo fmt --check
	cargo clippy --locked --all-targets -- -D warnings
fmt:
	cargo fmt
build:
	cargo build --locked
clean:
	cargo clean
