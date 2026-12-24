#!/bin/bash
# Sign an app and put it in a disk image: sign.sh APP FOLDER_FOR_THE_IMAGE IMAGE
#
# With MACOS_CERTIFICATE set, the app gets that signature and Apple's
# notarisation. Without it the signature is "ad hoc", which names nobody but
# which Apple silicon needs to run a program at all.
set -euo pipefail

app=$1 folder=$2 image=$3
identity=- timestamp=--timestamp=none

if [ -n "${MACOS_CERTIFICATE:-}" ]; then
  : "${MACOS_CERTIFICATE_PASSWORD:?}" "${NOTARY_KEY:?}" "${NOTARY_KEY_ID:?}" "${NOTARY_ISSUER:?}"
  secret=$(mktemp -d)
  keychain=$secret/sign.keychain-db
  trap 'security delete-keychain "$keychain"; rm -rf "$secret"' EXIT
  password=$(openssl rand -hex 16)
  base64 --decode <<<"$MACOS_CERTIFICATE" >"$secret/certificate.p12"
  printf '%s\n' "$NOTARY_KEY" >"$secret/notary.p8"
  security create-keychain -p "$password" "$keychain"
  security set-keychain-settings -lut 21600 "$keychain"
  security unlock-keychain -p "$password" "$keychain"
  security import "$secret/certificate.p12" -P "$MACOS_CERTIFICATE_PASSWORD" \
    -T /usr/bin/codesign -f pkcs12 -k "$keychain"
  security set-key-partition-list -S apple-tool:,apple: -k "$password" "$keychain" >/dev/null
  security list-keychains -d user -s "$keychain"
  identity=$(security find-identity -v -p codesigning "$keychain" |
    sed -n 's/.*"\(Developer ID Application: .*\)"/\1/p' | head -1)
  : "${identity:?The certificate is not a Developer ID Application certificate}"
  timestamp=--timestamp
fi

# Programs inside the app first, because the app's signature covers them.
sign() { codesign --force --options runtime "$timestamp" --sign "$identity" "$@"; }
sign "$app/Contents/MacOS/ffmpeg"
sign "$app/Contents/MacOS/opt-track"
sign "$app"
codesign --verify --deep --strict "$app"

hdiutil create -volname "$(basename "$app" .app)" -srcfolder "$folder" -format UDZO "$image"

if [ "$identity" != - ]; then
  codesign --timestamp --sign "$identity" "$image"
  xcrun notarytool submit "$image" --wait --timeout 30m \
    --key "$secret/notary.p8" --key-id "$NOTARY_KEY_ID" --issuer "$NOTARY_ISSUER"
  # Fails if Apple refused.
  xcrun stapler staple "$image"
  spctl --assess --type open --context context:primary-signature --verbose "$image"
fi
