#!/usr/bin/env bash
set -euo pipefail

if [ ! -f "Cargo.toml" ]; then
	echo "Error: Cargo.toml not found" >&2
	exit 1
fi

VERSION=$(grep '^version = ' Cargo.toml | head -1 | cut -d'"' -f2)

if [ -z "$VERSION" ]; then
	echo "Error: Could not extract version from Cargo.toml" >&2
	exit 1
fi

echo "$VERSION"
