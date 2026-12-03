# Difficulty arranger

Turn a supported four-key osu!mania chart into a separate, lighter difficulty with the workspace importer and exporter.

```sh
cargo run -p mania-cli -- arrange tools/difficulty_arranger/fixtures/phrase-chart.osu --preset gentle --output tools/difficulty_arranger/fixtures/phrase-chart-gentle.osu
cargo run -p mania-cli -- arrange tools/difficulty_arranger/fixtures/phrase-chart.osu --preset easy --output tools/difficulty_arranger/fixtures/phrase-chart-easy.osu
```

The `gentle` preset targets 70% of source notes and `easy` targets 50%. The printed phrase bars compare source and retained note counts over four-bar phrases. The source file is never used as the output path.

The arranger groups all notes at the same timestamp so chords stay intact. It retains the first onset in each four-bar phrase as an anchor, then selects additional onset groups at even intervals through the remaining notes until it reaches the target density. A retained long note keeps its full start and end times. Retained hit-object rows are copied verbatim, preserving combo flags and per-note samples; timing points, audio filename, and the other source sections also remain as written. The exported difficulty receives a distinct `Version` value.

The bundled `fixtures/phrase-chart.osu` is a synthetic four-key chart with a BPM change, scroll-speed point, chords, and long notes. `fixtures/phrase-tone.wav` is its generated audio track. The checked-in gentle and easy exports are playable alongside that audio file.

To run the arranger directly instead of through `maniaforge`:

```sh
cargo run --manifest-path tools/difficulty_arranger/Cargo.toml -- tools/difficulty_arranger/fixtures/phrase-chart.osu --preset easy --output tools/difficulty_arranger/fixtures/phrase-chart-easy.osu
```
