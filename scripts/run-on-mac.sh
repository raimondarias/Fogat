#!/bin/sh
# What `cargo run` starts on a Mac: the same program, signed by nobody but with
# the permission that Fogat has once installed.
case "${1##*/}" in
Fogat | machine)
  codesign --force --sign - --entitlements "$(dirname "$0")/../apps/desktop/src-tauri/installer/mac.entitlements" "$1" 2>/dev/null ||
    echo "Could not sign $1: Bedrock servers will not start" >&2
  ;;
esac
exec "$@"
