# mania-audio benchmark

Run the deterministic synthetic-WAV release benchmark from the workspace root
with `python3 crates/mania-audio/benchmarks/audio_bench.py`. It generates a
30-second, 44.1 kHz mono click track at 120 BPM with a fixed phase and seeded
low-level noise, then builds the release CLI and runs
`target/release/maniaforge audio FILE.wav`.
The report includes median wall time, PCM throughput, absolute BPM error, beat
positions, confidence, analysis allocation count/bytes, and the child process's
peak resident set size. Allocation counts come from a separate release binary
with a counting global allocator and include the returned onset and beat arrays.

Use `--seconds`, `--sample-rate`, `--bpm`, and `--repeats` to vary fixture size
and estimator accuracy. For example, `python3
crates/mania-audio/benchmarks/audio_bench.py --seconds 90 --bpm 137 --repeats 5`.
The script uses only the Python standard library and deletes its temporary WAV
when complete.

Peak RSS is a memory-footprint measurement that also includes CLI and WAV
decoder overhead. The separate allocation benchmark isolates the analyzer and
its output vectors.
