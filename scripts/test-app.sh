#!/bin/sh
# Builds Fogat exactly as it is installed (same page, same security policy),
# but with a name, data and keys of its own, to try it next to the real one
# before every release. `npm run dev` is not enough: its policy is laxer.
#
#   sh scripts/test-app.sh          # then open the app it says
set -eu
cd "$(dirname "$0")/.."
export FOGAT_TEST_APP=1
# Signed by nobody, as the published one: without it macOS does not let
# Bedrock servers start.
export APPLE_SIGNING_IDENTITY=-
[ "$(uname)" = Darwin ] && kind=app || kind=
npm --prefix apps/desktop run build -- ${kind:+--bundles "$kind"} \
  --config '{"productName":"Fogat Test","identifier":"net.xerohost.fogat.test"}'
echo "Ready: ${CARGO_TARGET_DIR:-target}/release/bundle"
