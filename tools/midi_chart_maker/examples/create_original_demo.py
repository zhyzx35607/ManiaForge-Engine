#!/usr/bin/env python3
"""生成原创、免外部依赖的 MIDI 示例文件。"""

from pathlib import Path


HERE = Path(__file__).resolve().parent


def vlq(value: int) -> bytes:
    parts = [value & 0x7F]
    value >>= 7
    while value:
        parts.append((value & 0x7F) | 0x80)
        value >>= 7
    return bytes(reversed(parts))


def chunk(kind: bytes, payload: bytes) -> bytes:
    return kind + len(payload).to_bytes(4, "big") + payload


def meta(kind: int, value: bytes) -> bytes:
    return bytes((0xFF, kind)) + vlq(len(value)) + value


def track(events: list[tuple[int, bytes]]) -> bytes:
    events.sort(key=lambda event: event[0])
    payload = bytearray()
    previous_tick = 0
    for tick, event in events:
        payload.extend(vlq(tick - previous_tick))
        payload.extend(event)
        previous_tick = tick
    payload.extend(b"\x00\xff\x2f\x00")
    return chunk(b"MTrk", bytes(payload))


def build_midi() -> bytes:
    # 480 ticks per beat; 120 BPM changes to 150 BPM after four beats.
    conductor = track(
        [
            (0, meta(0x03, b"Original Demo")),
            (0, b"\xff\x51\x03\x07\xa1\x20"),  # 500,000 us/quarter
            (1920, b"\xff\x51\x03\x06\x1a\x80"),  # 400,000 us/quarter
            (4800, meta(0x01, b"Original melody; tempo change at 2s")),
        ]
    )
    notes = [
        (0, 60, 480),
        (480, 64, 240),
        (720, 67, 720),
        (1440, 64, 480),
        (1920, 62, 480),
        (2400, 65, 240),
        (2640, 69, 720),
        (3360, 65, 480),
        (3840, 67, 960),
    ]
    events: list[tuple[int, bytes]] = [(0, meta(0x03, b"Original Melody"))]
    for tick, pitch, duration in notes:
        events.append((tick, bytes((0x90, pitch, 88))))
        events.append((tick + duration, bytes((0x80, pitch, 0))))
    # At equal timestamps, note-offs precede note-ons to keep retriggers clean.
    events.sort(key=lambda item: (item[0], 0 if item[1][0] == 0x80 else 1))
    melody = track(events)
    header = b"MThd" + (6).to_bytes(4, "big") + (1).to_bytes(2, "big") + (2).to_bytes(2, "big") + (480).to_bytes(2, "big")
    return header + conductor + melody


if __name__ == "__main__":
    destination = HERE / "original-melody.mid"
    destination.write_bytes(build_midi())
    print(destination)
