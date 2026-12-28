.PHONY: release release-tarball release-tarball-build appimage appimage-build install install-build uninstall check test fmt licenses clean-appimage clean-dist

release:
	cargo build --release --locked

release-tarball:
	./scripts/bundle-release.sh

release-tarball-build:
	./scripts/bundle-release.sh --build

appimage:
	./scripts/bundle-appimage.sh

appimage-build:
	./scripts/bundle-appimage.sh --build

install:
	./scripts/install.sh --local

install-build:
	./scripts/install.sh --build

uninstall:
	./scripts/uninstall.sh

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

clean-dist:
	rm -rf target/release-dist
