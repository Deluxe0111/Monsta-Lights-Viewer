#!/usr/bin/env bash
# MONSTA_SIGNING contains a random export password and base64 PKCS12.
set -euo pipefail
set +x
umask 077
tools="${ANDROID_HOME:?}/build-tools/35.0.0"
input=${1:?aligned input}
output=${2:?signed output}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
[[ "${MONSTA_SIGNING:?Missing signing identity}" == *:* ]] || exit 1
export SIGN_PASS="${MONSTA_SIGNING%%:*}"
printf '%s' "${MONSTA_SIGNING#*:}" | tr -d '\r\n' | base64 --decode > "$tmp/identity.p12"
unset MONSTA_SIGNING
"$tools/apksigner" sign --ks "$tmp/identity.p12" --ks-type PKCS12 --ks-pass env:SIGN_PASS \
    --key-pass env:SIGN_PASS --out "$tmp/update.apk" "$input"
unset SIGN_PASS
"$tools/apksigner" verify --verbose --print-certs "$tmp/update.apk"
"$tools/zipalign" -c -P 16 4 "$tmp/update.apk"
mv "$tmp/update.apk" "$output"
