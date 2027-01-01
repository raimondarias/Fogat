#!/bin/sh
# Builds Horizon's server for a phone, from the sources of one of its builds:
# its project makes none for Linux on ARM. Nothing of them is changed. It goes
# in one piece, so that it asks nothing of Android.
#
#   sh scripts/horizon/build.sh <folder>      (needs rustup, clang and 8 GB of memory)
#
# It leaves there fogat-horizon-arm64.tar.gz, which goes in the release
# `horizon-phone-<number>`; its hash, its size and the files of the game that it
# reads go in `phone`, in crates/fogat-core/src/horizon.rs.
set -e
mkdir -p "$1" && cd "$1" && root=$PWD

COMMIT=b7fad5b
DATE=2026-12-31
SOURCE=925df9d7fe053adeb24c4cee392dba17140866fbec486c27678ff51e647f0807
TOOLS=aarch64--musl--stable-2024.05-1
get() { # name, address, hash
  [ -f "$1" ] || { curl -fL -sS --retry 5 --retry-all-errors -C - -o "$1.part" "$2" && mv "$1.part" "$1"; }
  [ "$(shasum -a 256 "$1" | cut -d' ' -f1)" = "$3" ] || { echo "$1 is not the one it should be"; exit 1; }
}
get tools.tar.xz "https://toolchains.bootlin.com/downloads/releases/toolchains/aarch64/tarballs/$TOOLS.tar.xz" f847da1195325525f3f07eef045ef40c6b48464a37e0f7fea77360dfe0bc1aa1
# Each day the one of the day before is gone: ours keeps the one it was made of.
get horizon-source.tar.gz "https://github.com/raimondarias/Fogat/releases/download/horizon-phone-1/horizon-source.tar.gz" "$SOURCE"
# Only the headers of its C library: the compiler is clang, and Rust has the rest.
[ -d headers ] || { mkdir headers.part && tar xJf tools.tar.xz -C headers.part --strip-components=5 "$TOOLS/aarch64-buildroot-linux-musl/sysroot/usr/include" && mv headers.part headers; }
[ -d source ] || { mkdir source.part && tar xzf horizon-source.tar.gz -C source.part --strip-components=1 && mv source.part source; }

target=aarch64-unknown-linux-musl
cd source
RUSTUP_TOOLCHAIN=$(cat tools/ci/rust-version)
export RUSTUP_TOOLCHAIN
rustup toolchain install "$RUSTUP_TOOLCHAIN" --profile minimal --target $target
export CC_aarch64_unknown_linux_musl=clang CARGO_TARGET_DIR="$root/target" CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld
export CFLAGS_aarch64_unknown_linux_musl="--target=aarch64-linux-musl -isystem $root/headers"
export RUSTFLAGS='-C target-feature=+crt-static' CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_STRIP=symbols CARGO_INCREMENTAL=0
# The sources do not come with their history, where it would look for this.
export HORIZON_GAME_BUILD_ID=$COMMIT
cargo build --release --locked --target $target -j "${JOBS:-2}" -p horizon-server --bin horizon-server
# The game without sound or controllers, which is what a server runs. Somebody
# asks for a library that here is part of the C one: an empty one will do.
mkdir -p "$root/empty" && printf '!<arch>\n' > "$root/empty/libdl.a"
cargo rustc --release --locked --target $target -j "${JOBS:-2}" -p horizon-game --bin horizon-client --no-default-features -- -L "$root/empty"

cd "$root" && rm -rf ready && mkdir -p ready/horizon
cp "target/$target/release/horizon-server" "target/$target/release/horizon-client" ready/horizon/
cp -r source/LICENSE source/LICENSES source/THIRD_PARTY_NOTICES.md ready/horizon/
cat > ready/horizon/README.txt <<END
The server of Horizon for the phone app of Fogat, which downloads it by itself.
It has nothing of Mojang's, and Horizon's project neither makes nor supports it.

Horizon, LGPL-3.0, build of $DATE, commit $COMMIT, without changes:
  https://github.com/horizon-rust/horizon
Its sources are beside this file, in the same release: horizon-source.tar.gz.
Made by scripts/horizon/build.sh of Fogat, where there is all that is needed to
make it again: https://github.com/raimondarias/Fogat
It contains the musl C library (MIT) and libunwind (Apache-2.0 with LLVM
exceptions), as they come with Rust.
END
# Always the same file for the same content.
python3 -I - <<'END'
import gzip, os, tarfile
def plain(entry):
    entry.uid = entry.gid = 0
    entry.uname = entry.gname = ""
    entry.mtime = 1767225600
    entry.mode = 0o755 if entry.isdir() or os.path.basename(entry.name) in ("horizon-server", "horizon-client") else 0o644
    return entry
with open("fogat-horizon-arm64.tar.gz", "wb") as raw, gzip.GzipFile("", "wb", 9, raw, 0) as out:
    with tarfile.open(fileobj=out, mode="w", format=tarfile.GNU_FORMAT) as tar:
        tar.add("ready/horizon", "horizon", filter=plain)  # in order, by their names
END
shasum -a 256 fogat-horizon-arm64.tar.gz && wc -c fogat-horizon-arm64.tar.gz
