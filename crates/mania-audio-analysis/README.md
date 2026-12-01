# mania-audio-analysis

Deterministic PCM onset and tempo analysis with bounded frame-processing state. The library accepts mono or interleaved stereo PCM, validates sample rate and input size, computes Hann-windowed spectral flux, and reports onset evidence plus tempo alternatives and half/double-time ambiguity.

Run the fixture CLI with `cargo run --manifest-path crates/mania-audio-analysis/Cargo.toml -- synthetic --kind click --bpm 123 --seconds 16`. Fixture kinds include `click`, `change` (tempo rises by 25% halfway), `silence`, and `noise`. JSON PCM fixtures use `{"sample_rate":16000,"samples":[...]}` and can be analyzed with `pcm-json FILE`.
