#!/usr/bin/env python3
"""Generate a deterministic click-track WAV and benchmark the audio CLI."""

from __future__ import annotations

import argparse
import json
import math
import os
import resource
import struct
import subprocess
import tempfile
import time
import wave
from pathlib import Path


def write_fixture(path: Path, seconds: float, sample_rate: int, bpm: float) -> int:
    """Write a noisy, phase-shifted click track without third-party packages."""
    frames = round(seconds * sample_rate)
    beat_period = 60.0 / bpm
    phase = 0.173
    clicks = [phase + index * beat_period for index in range(math.ceil(seconds / beat_period))]
    noise_state = 0x5EED1234
    amplitude = 22_000
    with wave.open(str(path), "wb") as output:
        output.setnchannels(1)
        output.setsampwidth(2)
        output.setframerate(sample_rate)
        chunk = bytearray()
        click_index = 0
        for frame in range(frames):
            time_s = frame / sample_rate
            while click_index < len(clicks) and clicks[click_index] <= time_s:
                click_index += 1
            since_click = time_s - clicks[click_index - 1] if click_index else seconds
            click = amplitude * math.exp(-since_click * 95.0) if click_index and since_click < 0.055 else 0.0
            noise_state = (1664525 * noise_state + 1013904223) & 0xFFFFFFFF
            noise = (((noise_state >> 16) & 0xFFFF) - 32768) * 0.012
            sample = max(-32768, min(32767, round(click + noise)))
            chunk.extend(struct.pack("<h", sample))
            if len(chunk) >= 64 * 1024:
                output.writeframesraw(chunk)
                chunk.clear()
        if chunk:
            output.writeframesraw(chunk)
    return frames


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--seconds", type=float, default=30.0)
    parser.add_argument("--sample-rate", type=int, default=44_100)
    parser.add_argument("--bpm", type=float, default=120.0)
    parser.add_argument("--repeats", type=int, default=3)
    parser.add_argument("--command", nargs=argparse.REMAINDER, help="CLI command prefix; WAV path is appended")
    args = parser.parse_args()
    if args.seconds <= 0 or args.sample_rate <= 0 or args.repeats <= 0:
        parser.error("seconds, sample rate, and repeats must be positive")

    with tempfile.TemporaryDirectory(prefix="mania-audio-bench-") as temp_dir:
        wav_path = Path(temp_dir) / "synthetic-clicks.wav"
        frames = write_fixture(wav_path, args.seconds, args.sample_rate, args.bpm)
        data_bytes = frames * 2
        if args.command:
            command_prefix = args.command
        else:
            subprocess.run(["cargo", "build", "--release", "-p", "mania-cli", "-p", "mania-audio"], check=True)
            command_prefix = [str(Path("target/release/maniaforge").resolve()), "audio"]
        allocation_run = subprocess.run(
            [str(Path("target/release/allocation_bench").resolve()), str(round(args.seconds))],
            check=True,
            text=True,
            capture_output=True,
        )
        allocation_result = json.loads(allocation_run.stdout)
        command = [*command_prefix, str(wav_path)]
        durations = []
        peak_kib = 0
        latest_result = None
        for _ in range(args.repeats):
            started = time.perf_counter()
            completed = subprocess.run(command, check=True, text=True, capture_output=True)
            durations.append(time.perf_counter() - started)
            peak_kib = max(peak_kib, resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss)
            latest_result = json.loads(completed.stdout)

        # Accept either spelling so the measurement remains usable while the public
        # JSON schema settles. The report always emits the canonical key below.
        bpm = latest_result.get("bpm")
        beats = latest_result.get("beat_positions", latest_result.get("beats"))
        confidence = latest_result.get("confidence")
        if bpm is None or beats is None or confidence is None:
            raise SystemExit("CLI JSON must include bpm, beat_positions (or beats), and confidence")
        median_s = sorted(durations)[len(durations) // 2]
        print(json.dumps({
            "fixture": {"seconds": args.seconds, "sample_rate": args.sample_rate, "target_bpm": args.bpm},
            "measurement": {
                "repeats": args.repeats,
                "median_seconds": median_s,
                "throughput_mib_per_second": data_bytes / median_s / (1024 * 1024),
                "child_peak_rss_kib": peak_kib,
                "analysis_allocations": allocation_result["allocations"],
                "analysis_allocated_bytes": allocation_result["allocated_bytes"],
                "allocation_note": "Allocator counts include analyzer working state and returned onset/beat vectors. Peak RSS also includes CLI and decoder overhead.",
            },
            "analysis": {"bpm": bpm, "beat_positions": beats, "confidence": confidence},
            "accuracy": {"absolute_bpm_error": abs(float(bpm) - args.bpm)},
        }, indent=2))


if __name__ == "__main__":
    main()
