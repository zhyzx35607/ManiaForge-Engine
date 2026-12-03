# Difficulty Lab

Difficulty Lab turns an osu!mania chart into an explainable scorecard. It uses the repository's Rust chart tools for normalization, exact beat-grid inspection, and baseline strain analysis, then adds readable stream, jump, chord, stamina, and density dimensions. Ratings are configurable local heuristics, not official game ratings.

The Python CLI uses only the standard library and runs the Rust chart converter, beat-grid inspector, and difficulty engine with `cargo run` in the debug profile. Cargo builds them on the first invocation and reuses the build outputs afterward. Create a self-contained HTML scorecard from a chart:

```sh
python3 tools/difficulty_lab/cli.py tools/difficulty_arranger/fixtures/phrase-chart.osu --format html --output scorecard.html
```

Generate JSON, Markdown, and HTML together from the checked-in sample chart:

```sh
python3 tools/difficulty_lab/cli.py tools/difficulty_arranger/fixtures/phrase-chart.osu --format all --output scorecard
```

This writes `scorecard.json`, `scorecard.md`, and `scorecard.html`. A generated sample is available as [HTML](examples/phrase-practice-scorecard.html), [JSON](examples/phrase-practice-scorecard.json), and [Markdown](examples/phrase-practice-scorecard.md). The focused end-to-end smoke test runs the Rust-backed flow with `python3 -m unittest tools/difficulty_lab/test_cli.py`.

Choose JSON or Markdown when you want data to reuse or a text report:

```sh
python3 tools/difficulty_lab/cli.py CHART.osu --format json --output scorecard.json
python3 tools/difficulty_lab/cli.py CHART.osu --format markdown --output scorecard.md
```

The format defaults to HTML, and omitting `--output` writes the selected format to standard output. The input may be an osu!mania `.osu` chart or normalized ManiaForge chart JSON.

The checked-in example scorecards use the normalized chart fixture and its Rust beat-grid report. Regenerate all three formats from the repository root with:

```sh
python3 tools/difficulty_lab/cli.py crates/mania-chart-convert/fixtures/synthetic.json \
  --beat-grid tools/difficulty_lab/fixtures/synthetic.beatgrid.json \
  --format all --output tools/difficulty_lab/examples/synthetic
```

Select one of the built-in player profiles with `--profile`:

```sh
python3 tools/difficulty_lab/cli.py CHART.osu --profile stamina_focus --format html --output scorecard.html
```

Available profiles are `balanced` (default), `stream_focus`, `jump_focus`, `chord_focus`, `stamina_focus`, and `density_focus`. A custom profile can be supplied using `--profile-file`; its JSON has a name and nonnegative weights for all five dimensions:

```json
{
  "name": "My 4K ruleset",
  "weights": {
    "stream": 1.0,
    "jump": 1.0,
    "chord": 1.0,
    "stamina": 1.0,
    "density": 1.0
  }
}
```

Use `--section-ms` to set the strain-segment width and `--decay-ms` to set how quickly repeated notes contribute to sustained strain. Both values are positive millisecond intervals. For example:

```sh
python3 tools/difficulty_lab/cli.py CHART.osu --profile stream_focus --section-ms 500 --decay-ms 900 --format markdown
```

For `.osu` input, the CLI calls `mania-chart-convert` to validate and normalize the chart, `beatgrid inspect` to attach exact beat positions, and `mania-difficulty` for the engine's event and section strain evidence. The scorecard reports the selected timing/profile assumptions, skill scores, section strains, and the peaks that explain the overall rating. HTML embeds its styling and chart SVG, so it can be opened or shared as a single file.
