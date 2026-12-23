"""Gives the engine's Windows program Wayfarer's name, profile, icon and version details, in place.

firefox.exe carries its identity as a table of pointers to strings. The crash server's address is no
longer needed, so its space takes the new strings and its relocation entry serves the UA name.
"""
import io, struct
import pefile


def u16(s): return s.encode("utf-16le") + b"\0\0"
def pad(b): return b + b"\0" * (-len(b) % 4)


def node(key, value=b"", kids=(), text=False, n=None):
    head = u16(key)
    head += b"\0" * (-(6 + len(head)) % 4)
    body = pad(value) if kids else value
    for k in kids:
        body = pad(body) + k
    return struct.pack("<HHH", 6 + len(head) + len(body), (len(value) // 2 if text else len(value)) if n is None else n, int(text)) + head + body


def version_info(ver, strings):
    a = [int(x) for x in ver.split("-")[0].split(".")] + [0] * 4
    fixed = struct.pack("<13I", 0xFEEF04BD, 0x10000, a[0] << 16 | a[1], a[2] << 16 | a[3], a[0] << 16 | a[1], a[2] << 16 | a[3], 0x3F, 0, 4, 1, 0, 0, 0)
    return node("VS_VERSION_INFO", fixed, [node("StringFileInfo", kids=[node("040904b0", kids=[node(k, u16(v), text=True) for k, v in strings.items()], text=True)], text=True),
                                           node("VarFileInfo", kids=[node("Translation", struct.pack("<HH", 0x409, 1200))], text=True)])


def data_entries(pe, kind):
    for t in pe.DIRECTORY_ENTRY_RESOURCE.entries:
        if t.id == kind:
            for r in t.directory.entries:
                for l in r.directory.entries:
                    yield r.id, l.data.struct


def patch(src, dst, version, logo, name="Wayfarer", identity=True):
    pe = pefile.PE(str(src))
    b = bytearray(pe.__data__)
    base = pe.OPTIONAL_HEADER.ImageBase
    va = lambda off: base + pe.get_rva_from_offset(off)
    if identity:
        tab = next(i for i in range(0, len(b) - 8, 8) if struct.unpack_from("<Q", b, i)[0] == va(b.find(b"{ec8030f7-c20a-464f-9b0e-13a3a9e97384}\0"))) - 5 * 8
        get = lambda k: struct.unpack_from("<Q", b, tab + k * 8)[0]
        put = lambda k, v: struct.pack_into("<Q", b, tab + k * 8, v)
        text = lambda k: bytes(b[(o := pe.get_offset_from_rva(get(k) - base)):b.index(0, o)])
        assert text(0) == b"Mozilla" and text(1) == b"Firefox" and text(10).startswith(b"https://crash-reports") and get(12) == 0, "the identity table has changed"
        at = pe.get_offset_from_rva(get(10) - base)
        room = len(text(10))
        new = {0: b"Wayfarer", 2: b"wayfarer", 12: b"Firefox"}
        blob, where = b"", {}
        for k, s in new.items():
            where[k] = at + len(blob); blob += s + b"\0"
        assert len(blob) <= room
        b[at:at + room] = blob.ljust(room, b"\0")
        put(0, va(where[0])); put(1, va(where[0])); put(2, va(where[2])); put(12, va(where[12])); put(10, 0)
        put(7, get(7) & ~8)  # no crash reporter
        a, z, moved = pe.get_rva_from_offset(tab + 80), pe.get_rva_from_offset(tab + 96), False
        for blk in pe.DIRECTORY_ENTRY_BASERELOC:
            for r in blk.entries:
                if r.rva == a and r.type == 10:
                    assert a >> 12 == z >> 12
                    struct.pack_into("<H", b, r.struct.get_file_offset(), 10 << 12 | z & 0xFFF); moved = True
        assert moved, "no relocation to move"
    # icons: each picture goes where one of that size was
    from PIL import Image
    slot = {i: s for i, s in data_entries(pe, 3)}
    for _, g in data_entries(pe, 14):
        o = pe.get_offset_from_rva(g.OffsetToData)
        for k in range(struct.unpack_from("<H", b, o + 4)[0]):
            e = o + 6 + k * 14
            w, h, _, _, planes, bits, size, ident = struct.unpack_from("<BBBBHHIH", b, e)
            s = slot[ident]; px = w or 256
            pic = logo.resize((px, px), Image.LANCZOS)
            for c in (0, 255, 128, 64, 40, 24, 16):
                im = io.BytesIO(); (pic.quantize(c, method=Image.Quantize.FASTOCTREE) if c else pic).save(im, "PNG", optimize=True); p = im.getvalue()
                if len(p) <= s.Size:
                    break
            else:
                continue
            q = pe.get_offset_from_rva(s.OffsetToData)
            b[q:q + s.Size] = p.ljust(s.Size, b"\0")
            struct.pack_into("<I", b, s.get_file_offset() + 4, len(p))
            struct.pack_into("<BBBBHHIH", b, e, w, h, 0, 0, 1, 32, len(p), ident)
    for _, s in data_entries(pe, 16):
        v = version_info(version, {"FileDescription": name, "FileVersion": version, "InternalName": name, "ProductName": "Wayfarer", "ProductVersion": version, "LegalCopyright": "MPL 2.0"})
        assert len(v) <= s.Size, (len(v), s.Size)
        q = pe.get_offset_from_rva(s.OffsetToData)
        b[q:q + s.Size] = v.ljust(s.Size, b"\0")
        struct.pack_into("<I", b, s.get_file_offset() + 4, len(v))
    # the signature was for the original
    d = pe.OPTIONAL_HEADER.DATA_DIRECTORY[4]
    if d.VirtualAddress:
        del b[d.VirtualAddress:]
        struct.pack_into("<II", b, d.get_file_offset(), 0, 0)
    dst.write_bytes(b)
