#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p build
export MACOSX_DEPLOYMENT_TARGET=13.0
build_arch() {
    local arch="$1" target="$2"
    cargo build --locked --release --lib --target "$target"
    swiftc -O -parse-as-library -target "$arch-apple-macos13.0" \
      -module-cache-path build/modules -Xcc -DMIRROR_DESKTOP \
      -import-objc-header Apple/Mirror.h Apple/Mac.swift Apple/MacInput.swift \
      "target/$target/release/libmirror.a" -framework Security \
      -o "build/Mirror-$arch"
}
if [[ ${1:-} == --universal ]]; then
    build_arch arm64 aarch64-apple-darwin
    build_arch x86_64 x86_64-apple-darwin
    lipo -create build/Mirror-arm64 build/Mirror-x86_64 -output build/Mirror
elif [[ $(uname -m) == arm64 ]]; then
    build_arch arm64 aarch64-apple-darwin
    cp build/Mirror-arm64 build/Mirror
else
    build_arch x86_64 x86_64-apple-darwin
    cp build/Mirror-x86_64 build/Mirror
fi
codesign --force --sign - build/Mirror
cd build
zip -q - Mirror > Mirror-macOS.zip
