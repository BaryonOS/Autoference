"""Synthetic split GGUF shared by native selection and loopback transfer probes."""
import struct


def split_fixture_part(index):
    """Follow the pinned gguf-split metadata distribution with synthetic tensors."""
    def text(value):
        return struct.pack("<Q", len(value)) + value

    blob = struct.pack("<4sIQQ", b"GGUF", 3, 1, 6 if index == 0 else 3)
    if index == 0:
        blob += text(b"general.architecture") + struct.pack("<I", 8) + text(b"fixture")
        blob += text(b"fixture.context_length") + struct.pack("<II", 4, 524288)
        blob += text(b"fixture.block_count") + struct.pack("<II", 4, 1)
    blob += text(b"split.no") + struct.pack("<IH", 2, index)
    blob += text(b"split.count") + struct.pack("<IH", 2, 2)
    blob += text(b"split.tensors.count") + struct.pack("<Ii", 5, 2)
    blob += text(b"blk.0.weight" if index == 0 else b"output.weight") + struct.pack("<IQIQ", 1, 32, 2, 0)
    return blob + bytes(-len(blob) % 32 + 18)
