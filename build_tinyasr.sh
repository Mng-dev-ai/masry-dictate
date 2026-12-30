#!/bin/sh
# Builds .build/tinyasr/libtinyasr.a, the speech recognizer both executables link, from its pinned commit.
set -eu
cd "$(dirname "$0")"

commit=c2e03f26442ab2e4b9e14c3919a85eede2f86d84
target=aarch64-apple-darwin
if ! command -v cargo >/dev/null; then
    echo "cargo not found: install Rust with rustup (https://rustup.rs)" >&2
    exit 1
fi

# A partial clone without the repo's model files, renamed only once complete so an interrupted fetch starts over.
source=".build/tinyasr-$commit"
if [ ! -d "$source" ]; then
    rm -rf "$source.partial"
    git clone --quiet --filter=blob:none --no-checkout https://github.com/dkaraush/tinyasr "$source.partial"
    git -C "$source.partial" checkout --quiet "$commit" -- Cargo.toml LICENSE src include
    mv "$source.partial" "$source"
fi
if ! cmp "$source/include/tinyasr.h" Sources/CTinyASR/include/tinyasr.h; then
    echo "Sources/CTinyASR/include/tinyasr.h is not the header of tinyasr $commit" >&2
    exit 1
fi

rustc -Vv
MACOSX_DEPLOYMENT_TARGET=14.0 cargo build --release --features c-api --target "$target" \
    --manifest-path "$source/Cargo.toml" --target-dir .build/tinyasr-target
mkdir -p .build/tinyasr
cp ".build/tinyasr-target/$target/release/libtinyasr.a" "$source/LICENSE" .build/tinyasr/
lipo -info .build/tinyasr/libtinyasr.a
