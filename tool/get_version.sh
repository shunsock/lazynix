#!/usr/bin/env bash
set -euo pipefail

readonly CARGO_MANIFEST="application/Cargo.toml"

if [ ! -f "${CARGO_MANIFEST}" ]; then
	echo "Error: ${CARGO_MANIFEST} not found" >&2
	exit 1
fi

VERSION=$(grep '^version = ' "${CARGO_MANIFEST}" | head -1 | cut -d'"' -f2)

if [ -z "$VERSION" ]; then
	echo "Error: Could not extract version from ${CARGO_MANIFEST}" >&2
	exit 1
fi

echo "$VERSION"
