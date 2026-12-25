#!/bin/sh
# Signs the APK that GitHub builds. The key stays on this Mac: the file in
# ~/.fogat-signing and its password in the keychain. Losing either means that
# phones cannot update the app without removing it first: keep a copy.
#
#   scripts/sign-apk.sh <folder with app-release-unsigned.apk and apksigner.jar> <result.apk>
set -eu
# Without Java on the Mac, one that Fogat has downloaded for its servers.
java=${JAVA:-java}
if ! "$java" -version >/dev/null 2>&1; then
  java=$(find "$HOME/Library/Application Support/net.xerohost.fogat/jdks" -path '*/bin/java' | sort -V | tail -1)
fi
FOGAT_KEY=$(security find-generic-password -s fogat-android-signing -w)
export FOGAT_KEY
"$java" -jar "$1/apksigner.jar" sign --ks "$HOME/.fogat-signing/android.p12" --ks-key-alias fogat \
  --ks-pass env:FOGAT_KEY --out "$2" "$1/app-release-unsigned.apk"
unset FOGAT_KEY
rm -f "$2.idsig"
"$java" -jar "$1/apksigner.jar" verify --print-certs "$2"
