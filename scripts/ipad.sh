#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --locked --release --lib --target aarch64-apple-ios
xcodegen generate
xcodebuild -project Mirror.xcodeproj -scheme Mirror -configuration Release \
    -sdk iphoneos -destination 'generic/platform=iOS' -derivedDataPath build/DerivedData \
    CODE_SIGNING_ALLOWED=NO CODE_SIGNING_REQUIRED=NO build
stage=$(mktemp -d)
mkdir "$stage/Payload"
ditto build/DerivedData/Build/Products/Release-iphoneos/Mirror.app "$stage/Payload/Mirror.app"
test -x "$stage/Payload/Mirror.app/Mirror"
output="$PWD/build/Mirror.unsigned.ipa"
cd "$stage"
zip -qry Mirror.unsigned.ipa Payload
unzip -t Mirror.unsigned.ipa
mv Mirror.unsigned.ipa "$output"
