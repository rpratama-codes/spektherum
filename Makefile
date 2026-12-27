.PHONY: release appimage appimage-build check test fmt licenses clean-appimage

release:
	cargo build --release --locked

appimage:
	./scripts/bundle-appimage.sh

appimage-build:
	./scripts/bundle-appimage.sh --build

check:
	cargo fmt --check
	cargo clippy --all-targets --locked -- -D warnings
	cargo test --locked

test:
	cargo test --locked

fmt:
	cargo fmt

licenses:
	python3 scripts/generate-licenses.py

clean-appimage:
	rm -rf target/appimage
