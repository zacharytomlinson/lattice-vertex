#!/usr/bin/env python3
"""Package the linked M0 ELF with the pinned Ox64 ROM profile; no flasher."""
import hashlib
from pathlib import Path
import struct
import sys
import zlib

XIP = 0x58000000
LIMIT = 0x100000  # Entire sector-rounded package; D0 begins here.
PREFIX = Path(__file__).parent / "boot/bl808-m0.prefix"
PROFILE_SHA = "17114a206a2976289ccc3f28240e6b7d532ac668e5a8d110d30aa1f9d2a672c7"


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def payload(elf):
    ident, kind, machine, _, entry, phoff, _, flags, _, step, count = struct.unpack_from("<16sHHIIIIIHHH", elf)
    require(ident[:7] == b"\x7fELF\x01\x01\x01" and (kind, machine, entry, flags) == (2, 243, XIP, 3),
            "expected RV32IMAF+C ILP32F executable at M0 XIP origin")
    segments = []
    for i in range(count):
        tag, offset, va, pa, size, memory, perms, _ = struct.unpack_from("<8I", elf, phoff+i*step)
        if tag != 1:
            continue
        require(memory >= size and offset+size <= len(elf), "invalid LOAD extent")
        require(any(lo <= va <= va+memory <= hi for lo, hi in
                    [(XIP, XIP+LIMIT-4096), (0x22020000, 0x2202f000), (0x22038000, 0x22039000)]),
                "LOAD outside reserved memory")
        require(not (perms & 2 and perms & 1), "writable executable LOAD")
        if size:
            require(XIP <= pa < pa+size <= XIP+LIMIT-4096, "flash LMA outside M0 package")
            segments.append((pa, elf[offset:offset+size]))
    require(segments and min(pa for pa, _ in segments) == XIP, "missing startup")
    result = bytearray()
    for pa, data in sorted(segments):
        gap = pa-XIP-len(result)
        require(gap >= 0, "overlapping LOADs")
        result.extend(bytes(gap))
        result.extend(data)
    result.extend(bytes(-len(result) % 16))
    return result


def package(elf):
    profile = PREFIX.read_bytes()
    require(len(profile) == 4096 and hashlib.sha256(profile).hexdigest() == PROFILE_SHA, "boot profile changed")
    require(profile[:4] == b"BFNP" and profile[8:12] == b"FCFG" and profile[100:104] == b"PCFG", "ROM magic")
    for start, end in [(12, 96), (104, 124), (0, 348)]:
        require(zlib.crc32(profile[start:end]) == struct.unpack_from("<I", profile, end)[0], "profile CRC")
    require(profile[0xb0:0xb2] == bytes([1, 0]) and profile[0xc8] == profile[0xe0] == 0, "non-M0 core enabled")
    require(struct.unpack_from("<I", profile, 0x84)[0] == 4096 and
            struct.unpack_from("<I", profile, 0xc0)[0] == XIP, "ROM mapping")
    data = payload(elf)
    image = bytearray(profile)
    struct.pack_into("<I", image, 0x8c, len(data))
    image[0x90:0xb0] = hashlib.sha256(data).digest()
    struct.pack_into("<I", image, 0x15c, zlib.crc32(image[:0x15c]))
    image.extend(data)
    require((len(image)+4095)//4096*4096 <= LIMIT, "package would erase D0 slot")
    return image


if __name__ == "__main__":
    elf, output = map(Path, sys.argv[1:])
    image = package(elf.read_bytes())
    output.write_bytes(image)
    require(output.read_bytes() == image, "package readback")
    print(f"M0 package: {len(image)} bytes; SHA256 {hashlib.sha256(image).hexdigest()}")
