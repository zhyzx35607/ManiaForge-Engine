# Rational beat-grid quantization

`mania-beatgrid` maps chart timestamps onto a piecewise-constant tempo map using
checked rational arithmetic, then proposes bounded timing repairs. The proposal
is a JSON report; it does not modify the source chart. Tempo changes and
optional beat jumps are represented explicitly, and each repair reports its
timing uncertainty and constraint explanations.

The crate is registered in the root Cargo workspace so `cargo -p mania-beatgrid`
and workspace-wide validation can discover it. Its package metadata and shared
dependencies are inherited from that workspace.

## Binaries

The four focused binaries accept synthetic input when no chart is supplied:

```sh
cargo run -p mania-beatgrid --bin beatgrid-inspect --
cargo run -p mania-beatgrid --bin beatgrid-propose --
cargo run -p mania-beatgrid --bin beatgrid-verify -- --seed 29 --cases 5 --max-notes 10 --oracle exhaustive
cargo run -p mania-beatgrid --bin beatgrid-bench -- --notes 24 --iterations 2
```

`beatgrid` is also available as a combined entry point with `inspect`,
`propose`, `verify`, and `bench` subcommands. Inspect and propose accept a
mania-parser JSON chart, either directly or wrapped in an object with optional
`config` and `beat_jumps` fields. Pass `-` to read that JSON from standard input.

## Independent optimizer check

Planning uses a layered dynamic program to find a minimum-cost sequence of
ordered grid candidates. The verifier provides an independent second solver:
it exhaustively enumerates compatible paths over the same candidate costs and
transition graph, then compares the full `(cost, path)` result with the
dynamic program. The oracle accepts at most 10 notes and enforces a configurable
assignment-count limit (100,000 by default); these bounds keep exhaustive
verification suitable for small synthetic cases. `verify` uses a seeded
synthetic chart generator and reports the seed, case count, and pass status as
JSON. The two solvers run synchronously; the oracle is not a background worker.
