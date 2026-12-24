"""Makes clips by changing one packet each of others in this folder."""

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


def hide_before_whole(file, found):
    """Hide the picture before the whole one in the middle, and give it the same time."""
    (start, _), (whole, _) = found[62:64]
    assert [kind_of(file[at]) for at in (start, whole)] == ["shown", "whole"]
    # Times count from the start of the part of the file that holds them.
    assert CLUSTER not in file[start:whole]
    file[start] &= ~SHOWN
    file[start - 3 : start - 1] = file[whole - 3 : whole - 1]


def wipe(kind, after):
    """Set to zeros the first picture of a kind from this place on."""

    def edit(file, found):
        kinds = [kind_of(file[start]) for start, _ in found]
        print(f"{kinds.count('hidden')} hidden and {kinds.count('whole')} whole of {len(found)}")
        assert len(found) - kinds.count("hidden") == 120
        start, end = found[kinds.index(kind, after)]
        file[start:end] = bytes(end - start)

    return edit


def kind_of(first):
    if not first & NEEDS_OTHERS:
        return "whole"
    return "shown" if first & SHOWN else "hidden"


change("vp8.webm", "vp8-one-hidden.webm", hide)
change("vp8-jump.webm", "vp8-jump.webm", hide_before_whole)
change("vp8-hidden.webm", "vp8-damaged.webm", wipe("shown", 60))
change("vp8-hidden.webm", "vp8-damaged-hidden.webm", wipe("hidden", 20))
change("vp8-hidden.webm", "vp8-damaged-whole.webm", wipe("whole", 20))
change("vp8-hidden.webm", "vp8-damaged-start.webm", wipe("whole", 0))
