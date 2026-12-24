"""Makes two clips by changing one packet each of others in this folder."""

SEGMENT, CLUSTER, GROUP = b"\x18\x53\x80\x67", b"\x1f\x43\xb6\x75", b"\xa0"
BLOCKS = b"\xa3", b"\xa1"
# Bits of a picture's first byte. The first is not set for a whole one.
NEEDS_OTHERS, SHOWN = 0x01, 0x10


def length(first):
    return 9 - first.bit_length()


def pictures(file, at=0, end=None):
    """Where the data of each picture starts and ends."""
    end = end or len(file)
    while at < end:
        name = bytes(file[at : at + length(file[at])])
        at += len(name)
        width = length(file[at])
        size = int.from_bytes(file[at : at + width], "big") - (1 << 7 * width)
        at += width
        if name in (SEGMENT, CLUSTER, GROUP):
            yield from pictures(file, at, at + size)
        elif name in BLOCKS:
            # After the track, the time and the flags.
            yield at + 4, at + size
        at += size


def change(source, result, edit):
    with open(source, "rb") as f:
        file = bytearray(f.read())
    edit(file, list(pictures(file)))
    with open(result, "wb") as f:
        f.write(file)


def hide(file, found):
    assert len(found) == 120
    start, _ = found[10]
    assert file[start] & (NEEDS_OTHERS | SHOWN) == NEEDS_OTHERS | SHOWN
    file[start] &= ~SHOWN


def wipe(file, found):
    hidden = [start for start, _ in found if file[start] & SHOWN == 0]
    print(f"{len(hidden)} hidden pictures of {len(found)}")
    assert hidden and len(found) - len(hidden) == 120
    start, end = next(p for p in found[60:] if file[p[0]] & SHOWN)
    file[start:end] = bytes(end - start)


change("vp8.webm", "vp8-one-hidden.webm", hide)
change("vp8-hidden.webm", "vp8-damaged.webm", wipe)
