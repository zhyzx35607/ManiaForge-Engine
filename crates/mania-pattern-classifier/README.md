# mania-pattern-classifier

Deterministic, rule-based segmentation of osu!mania charts. Run `cargo run -p mania-pattern-classifier -- classify chart.osu` or pipe chart JSON with `classify -`. Output is a stable JSON classification containing event ranges, typed labels, feature evidence, and section fingerprints. `compare HASH_A HASH_B` compares fingerprint strings.

Fingerprint semantics v1 remove absolute start offset, rank lanes by ascending source lane identifier, and retain relative millisecond gaps, hold durations, and hold status. Thus lane renaming preserves fingerprints when it preserves event lane relationships. Timing is not tempo-normalized: proportional timing changes produce different fingerprints. The hash is versioned FNV-1a 64-bit; it is a compact structural identifier, not a cryptographic digest.
