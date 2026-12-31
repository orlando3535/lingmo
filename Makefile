.PHONY: fmt check test test-manifold build clean

fmt:
	cargo fmt --all -- --check

check:
	cargo check --all-targets

test:
	cargo test --all-targets

test-manifold:
	cargo test --all-targets --no-default-features

build:
	cargo build --release

clean:
	cargo clean
