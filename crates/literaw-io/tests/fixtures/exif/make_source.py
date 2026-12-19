#!/usr/bin/env python3
"""Generates source.tif: a little-endian TIFF/EXIF blob used as export metadata input
(T-P12-05, AC-P12-08/09). It carries every field the export policy must drop: GPS IFD,
MakerNote, serial numbers, CameraOwnerName, ImageUniqueID, DocumentName/HostComputer with a
private path and machine name, and a thumbnail IFD1. Orientation = 6.

Run: python3 -I make_source.py  (writes source.tif next to this script)
"""
import os
import struct

ASCII, SHORT, LONG, RATIONAL, UNDEFINED, BYTE, SRATIONAL = 2, 3, 4, 5, 7, 1, 10
SIZES = {BYTE: 1, ASCII: 1, SHORT: 2, LONG: 4, RATIONAL: 8, UNDEFINED: 1, SRATIONAL: 8}


def a(s):
    b = s.encode("utf-8") + b"\0"
    return (ASCII, len(b), b)


def sh(*v):
    return (SHORT, len(v), struct.pack("<%dH" % len(v), *v))


def lo(*v):
    return (LONG, len(v), struct.pack("<%dI" % len(v), *v))


def ra(*pairs):
    return (RATIONAL, len(pairs), b"".join(struct.pack("<II", n, d) for n, d in pairs))


def sra(*pairs):
    return (SRATIONAL, len(pairs), b"".join(struct.pack("<ii", n, d) for n, d in pairs))


def un(b):
    return (UNDEFINED, len(b), b)


def by(*v):
    return (BYTE, len(v), bytes(v))


PTR = "ptr"
IFD0 = {
    0x010E: a("Sunset over the bay"),
    0x010F: a("FUJIFILM"),
    0x0110: a("X-T5"),
    0x0112: sh(6),
    0x011A: ra((300, 1)),
    0x011B: ra((300, 1)),
    0x0128: sh(2),
    0x0131: a("Camera Firmware 1.0"),
    0x0132: a("2030:01:01 00:00:00"),
    0x013B: a("Trần Minh"),
    0x013C: a("HANH-PC"),
    0x010D: a("C:\\Users\\Hạnh\\Ảnh\\Khách VIP\\DSC0001.RAF"),
    0x8298: a("(c) 2026 Trần Minh"),
    0x8769: PTR,
    0x8825: PTR,
}
EXIF = {
    0x829A: ra((1, 250)),
    0x829D: ra((28, 10)),
    0x8822: sh(3),
    0x8827: sh(400),
    0x9003: a("2026:12:16 10:30:45"),
    0x9011: a("+07:00"),
    0x9204: sra((-1, 3)),
    0x9207: sh(5),
    0x9209: sh(16),
    0x920A: ra((35, 1)),
    0x927C: un(b"FUJIFILM\x0c\x00\x00\x00SECRET-MAKERNOTE"),
    0x9286: un(b"ASCII\0\0\0hello export"),
    0x9291: a("123"),
    0xA001: sh(1),
    0xA002: lo(6000),
    0xA003: lo(4000),
    0xA403: sh(0),
    0xA405: sh(52),
    0xA420: a("UNIQUE-ID-42"),
    0xA430: a("Trần Minh"),
    0xA431: a("SERIAL-BODY-123"),
    0xA433: a("FUJIFILM"),
    0xA434: a("XF35mmF1.4 R"),
    0xA435: a("SERIAL-LENS-456"),
}
GPS = {
    0x0000: by(2, 3, 0, 0),
    0x0001: a("N"),
    0x0002: ra((10, 1), (46, 1), (30, 1)),
    0x0003: a("E"),
    0x0004: ra((106, 1), (41, 1), (0, 1)),
}
THUMB = b"\xff\xd8THUMBNAIL-BYTES\xff\xd9"
IFD1 = {0x0103: sh(6), 0x0201: lo(0), 0x0202: lo(len(THUMB))}


def ifd_len(ifd):
    n = 2 + 12 * len(ifd) + 4
    for v in ifd.values():
        if v != PTR:
            size = SIZES[v[0]] * v[1]
            if size > 4:
                n += size + (size & 1)
    return n


def write_ifd(out, ifd, ptrs, next_off):
    base = len(out)
    data_off = base + 2 + 12 * len(ifd) + 4
    entries, data = b"", b""
    for tag in sorted(ifd):
        v = ifd[tag]
        if v == PTR:
            v = lo(ptrs[tag])
        typ, count, raw = v
        if len(raw) <= 4:
            field = raw.ljust(4, b"\0")
        else:
            field = struct.pack("<I", data_off + len(data))
            data += raw + (b"\0" if len(raw) & 1 else b"")
        entries += struct.pack("<HHI", tag, typ, count) + field
    out += struct.pack("<H", len(ifd)) + entries + struct.pack("<I", next_off) + data


off0 = 8
off_exif = off0 + ifd_len(IFD0)
off_gps = off_exif + ifd_len(EXIF)
off1 = off_gps + ifd_len(GPS)
off_thumb = off1 + ifd_len(IFD1)
IFD1[0x0201] = lo(off_thumb)
out = bytearray(b"II*\0" + struct.pack("<I", off0))
write_ifd(out, IFD0, {0x8769: off_exif, 0x8825: off_gps}, off1)
write_ifd(out, EXIF, {}, 0)
write_ifd(out, GPS, {}, 0)
write_ifd(out, IFD1, {}, 0)
out += THUMB
with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "source.tif"), "wb") as f:
    f.write(out)
