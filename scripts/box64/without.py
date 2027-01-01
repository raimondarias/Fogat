#!/usr/bin/env python3
"""Android ends an app that makes some system calls, and the C library makes
these while it starts a thread, when nothing can answer in their place. It is
ready for a system that does not have them: each one is changed for that
answer, in the finished program.

  without.py <program>
"""
import struct
import sys

FORBIDDEN = {99: "set_robust_list", 293: "rseq", 435: "clone3"}
CALL = 0xD4000001  # svc #0
NOT_HERE = 0x92800000 | (38 - 1) << 5  # mov x0, #-38 (ENOSYS)
BRANCHES = ((0xFC000000, 0x14000000), (0xFC000000, 0x94000000), (0xFFFFFC1F, 0xD65F0000))


def code(data):
    place, = struct.unpack_from("<Q", data, 32)
    count, = struct.unpack_from("<H", data, 56)
    for index in range(count):
        kind, flags, offset, _, _, size = struct.unpack_from("<IIQQQQ", data, place + 56 * index)
        if kind == 1 and flags & 1:
            yield offset, size


def number(word):
    """What `mov x8, #n` or `mov w8, #n` puts there."""
    return word >> 5 & 0xFFFF if word & 0x7FE0001F == 0x52800008 else None


def main(path):
    with open(path, "rb") as file:
        data = bytearray(file.read())
    changed = {name: 0 for name in FORBIDDEN.values()}
    for offset, size in code(data):
        words = struct.unpack_from(f"<{size // 4}I", data, offset)
        for at, word in enumerate(words):
            if word != CALL:
                continue
            for back in range(at - 1, max(at - 24, -1), -1):
                if any(words[back] & mask == branch for mask, branch in BRANCHES):
                    break
                which = number(words[back])
                if which is not None:
                    if which in FORBIDDEN:
                        struct.pack_into("<I", data, offset + 4 * at, NOT_HERE)
                        changed[FORBIDDEN[which]] += 1
                    break
    print(changed)
    if not all(changed.values()):
        sys.exit("Some call was not found: look at how the program makes it.")
    with open(path, "wb") as file:
        file.write(data)


main(sys.argv[1])
