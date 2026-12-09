#!/usr/bin/env bash
# Construit le paquet Capto pour Ubuntu sur ce PC : ./construire-deb.sh
# (Les versions publiées sont construites par GitHub, voir .github/workflows/release.yml.)
set -euo pipefail
cd "$(dirname "$0")"
VERSION=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
cargo build --release
packaging/linux/build-deb.sh target/release/capto "$VERSION"
echo "  Installer : sudo apt install ./capto_${VERSION}_amd64.deb"
