#!/bin/sh
# Builds what a phone needs to run Mojang's Bedrock server, which only exists
# for Intel: Box64, in one piece so that it asks nothing of Android.
#
#   sh scripts/box64/build.sh <folder>      (on an x86-64 Linux)
#
# It leaves there fogat-box64-arm64.zip, which goes in the folder
# `bedrock-phone-<version>` of catalog.xero.lol/files; its hash goes in crates/fogat-core/src/box64.rs.
# It has nothing of Mojang's. Everything downloaded is checked first.
set -e
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$1" && cd "$1"

TOOLS=aarch64--glibc--stable-2024.05-1
BOX64=0.4.6
CMAKE=3.31.6
get() { # name, address, hash
  [ -f "$1" ] || curl -fL -sS --retry 5 --retry-all-errors -C - -o "$1.part" "$2"
  [ -f "$1" ] || mv "$1.part" "$1"
  echo "$3  $1" | sha256sum -c -
}
get tools.tar.xz "https://toolchains.bootlin.com/downloads/releases/toolchains/aarch64/tarballs/$TOOLS.tar.xz" b0fad860eb94b503a56d66ca8b9ba06d2d4826943e37ebd1d7217423f6ea5bb2
get box64.tar.gz "https://github.com/ptitSeb/box64/archive/refs/tags/v$BOX64.tar.gz" b160121f4b3c89ddfdced73afac2d547973e7c73d2861f96037c0357f6743564
get cmake.tar.gz "https://github.com/Kitware/CMake/releases/download/v$CMAKE/cmake-$CMAKE-linux-x86_64.tar.gz" 5a1133ff103c71eb5120e2cc3de922733e7d8a26a98ae716397e8676adb367bf
for name in tools box64 cmake; do
  [ -d $name ] || { mkdir $name.part && tar xf $name.tar.* -C $name.part --strip-components=1 && mv $name.part $name; }
done

with=$PWD/tools/bin/aarch64-buildroot-linux-gnu
"$with-gcc" -O2 -Wall -Werror -c "$here/interfaces.c" -o interfaces.o
sed -i "s|set(CMAKE_EXE_LINKER_FLAGS -static)|set(CMAKE_EXE_LINKER_FLAGS \"-static -Wl,--wrap=getifaddrs $PWD/interfaces.o\")|" box64/CMakeLists.txt
grep -q "wrap=getifaddrs" box64/CMakeLists.txt
cmake/bin/cmake -S box64 -B out -DCMAKE_C_COMPILER="$with-gcc" -DCMAKE_CXX_COMPILER="$with-g++" \
  -DCMAKE_ASM_COMPILER="$with-gcc" -DCMAKE_SYSTEM_NAME=Linux -DCMAKE_SYSTEM_PROCESSOR=aarch64 \
  -DARM64=ON -DARM_DYNAREC=ON -DBOX32=OFF -DBOX32_BINFMT=OFF -DSTATICBUILD=ON -DNOGIT=ON -DCMAKE_BUILD_TYPE=Release
cmake/bin/cmake --build out -j "$(nproc)"

rm -rf ready && mkdir ready
cp out/box64 ready/box64
cp box64/x64lib/libgcc_s.so.1 ready/libgcc_s.so.1
cp box64/LICENSE ready/LICENSE-box64.txt
python3 -I "$here/without.py" ready/box64
cat > ready/README.txt <<END
What Fogat uses to run Mojang's Bedrock server on a phone. It has nothing of
Mojang's. Made by scripts/box64/build.sh of Fogat.

Box64 $BOX64, MIT (see LICENSE-box64.txt), without three system calls that
Android forbids (scripts/box64/without.py), and with another way to know the
addresses of the phone (scripts/box64/interfaces.c):
  https://github.com/ptitSeb/box64/tree/v$BOX64
Inside it, the GNU C Library, LGPL-2.1, and libgcc, GPL-3.0 with its runtime
exception, of the tools of Bootlin ($TOOLS):
  https://toolchains.bootlin.com/downloads/releases/toolchains/aarch64/
libgcc_s.so.1, GPL-3.0 with its runtime exception, as it comes with Box64:
  https://github.com/ptitSeb/box64/tree/v$BOX64/x64lib
  https://gcc.gnu.org/git/?p=gcc.git
To build it all again: https://github.com/raimondarias/Fogat
END
# Always the same file for the same content, so its hash can be repeated.
python3 -I - <<'END'
import os, zipfile
with zipfile.ZipFile("fogat-box64-arm64.zip", "w", zipfile.ZIP_DEFLATED, compresslevel=9) as out:
    for name in sorted(os.listdir("ready")):
        entry = zipfile.ZipInfo(name, (2026, 1, 1, 0, 0, 0))
        entry.compress_type = zipfile.ZIP_DEFLATED
        entry.external_attr = (0o755 if name == "box64" else 0o644) << 16
        with open(os.path.join("ready", name), "rb") as file:
            out.writestr(entry, file.read())
END
sha256sum fogat-box64-arm64.zip
