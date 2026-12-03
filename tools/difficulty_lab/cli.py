#!/usr/bin/env python3
"""Create a JSON, Markdown, or self-contained HTML ManiaForge difficulty scorecard."""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Any

from analyzer import PROFILES, analyze
from scorecard import render_html, render_markdown


ROOT = Path(__file__).resolve().parents[2]


def _cargo_json(*args: str) -> Any:
    command = ["cargo", "run", "--quiet", "--offline", *args]
    result = subprocess.run(command, cwd=ROOT, capture_output=True, text=True)
    if result.returncode:
        detail = result.stderr.strip() or result.stdout.strip()
        raise RuntimeError(f"{' '.join(command)} failed: {detail}")
    return json.loads(result.stdout)


def _normalized_chart(source: Path, temp_dir: Path) -> dict[str, Any]:
    if source.suffix.lower() == ".osu":
        result = subprocess.run(
            [
                "cargo",
                "run",
                "--quiet",
                "--offline",
                "-p",
                "mania-chart-convert",
                "--bin",
                "mania-chart-convert",
                "--",
                "convert",
                str(source),
                "--to",
                "json",
            ],
            cwd=ROOT,
            capture_output=True,
            text=True,
        )
        if result.returncode:
            raise RuntimeError(f"chart normalization failed: {result.stderr.strip()}")
        chart = json.loads(result.stdout)
    else:
        chart = json.loads(source.read_text(encoding="utf-8"))
        if isinstance(chart, dict) and isinstance(chart.get("chart"), dict):
            chart = chart["chart"]
    if not isinstance(chart, dict):
        raise ValueError("chart input must be a JSON object or an osu!mania .osu file")
    (temp_dir / "normalized-chart.json").write_text(json.dumps(chart), encoding="utf-8")
    return chart


def _beatgrid_input(chart: dict[str, Any]) -> dict[str, Any]:
    timing_points = chart.get("timing_points", [])
    has_red_tempo = any(
        point.get("uninherited") and point.get("beat_length", 0) > 0
        for point in timing_points
    )
    if has_red_tempo:
        return chart
    return {
        **chart,
        "timing_points": [
            *timing_points,
            {"time": 0.0, "beat_length": 500.0, "uninherited": True},
        ],
    }


def _profile(args: argparse.Namespace) -> dict[str, Any]:
    if args.profile_file:
        profile = json.loads(args.profile_file.read_text(encoding="utf-8"))
        if not isinstance(profile, dict):
            raise ValueError("profile file must contain a JSON object")
        supplied_weights = profile.get("weights", {})
        if not isinstance(supplied_weights, dict):
            raise ValueError("profile weights must be a JSON object")
        weights = {**PROFILES["balanced"], **supplied_weights}
        return {"name": profile.get("name", args.profile_file.stem), "weights": weights}
    return {"name": args.profile, "weights": dict(PROFILES[args.profile])}


def _write_output(report: dict[str, Any], output_format: str, output: Path | None) -> None:
    if output_format == "json":
        content = json.dumps(report, indent=2, ensure_ascii=False) + "\n"
    elif output_format == "markdown":
        content = render_markdown(report)
    elif output_format == "html":
        content = render_html(report)
    else:
        assert output is not None
        base = output.with_suffix("") if output.suffix else output
        for suffix, content in (
            (".json", json.dumps(report, indent=2, ensure_ascii=False) + "\n"),
            (".md", render_markdown(report)),
            (".html", render_html(report)),
        ):
            base.with_suffix(suffix).write_text(content, encoding="utf-8")
        return
    if output is None or str(output) == "-":
        sys.stdout.write(content)
    else:
        output.write_text(content, encoding="utf-8")


def build_report(args: argparse.Namespace) -> dict[str, Any]:
    with tempfile.TemporaryDirectory(prefix="maniaforge-difficulty-", dir=ROOT) as temp:
        temp_dir = Path(temp)
        chart = _normalized_chart(args.chart, temp_dir)
        normalized_path = temp_dir / "normalized-chart.json"
        if args.beat_grid:
            beat_grid = json.loads(args.beat_grid.read_text(encoding="utf-8"))
        else:
            beatgrid_path = temp_dir / "beatgrid-chart.json"
            beatgrid_path.write_text(json.dumps(_beatgrid_input(chart)), encoding="utf-8")
            beat_grid = _cargo_json(
                "-p",
                "mania-beatgrid",
                "--bin",
                "beatgrid",
                "--",
                "inspect",
                str(beatgrid_path),
            )
        engine = _cargo_json(
            "-p",
            "mania-difficulty",
            "--bin",
            "mania-difficulty",
            "--",
            str(normalized_path),
            "--section-ms",
            str(args.section_ms),
            "--decay-ms",
            str(args.decay_ms),
        )
        return analyze(chart, beat_grid, engine, _profile(args), args.section_ms, args.decay_ms)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("chart", type=Path, help="validated .osu chart or normalized chart JSON")
    parser.add_argument("--format", choices=("json", "markdown", "html", "all"), default="html")
    parser.add_argument("--output", type=Path, help="output file, or basename for --format all")
    parser.add_argument("--profile", choices=tuple(PROFILES), default="balanced")
    parser.add_argument("--profile-file", type=Path, help="JSON {name, weights} ruleset/player profile")
    parser.add_argument("--beat-grid", type=Path, help="reuse a Rust beatgrid inspect JSON report")
    parser.add_argument("--section-ms", type=int, default=400, help="strain section width (default: 400 ms)")
    parser.add_argument("--decay-ms", type=float, default=1000.0, help="strain and stamina window (default: 1000 ms)")
    args = parser.parse_args()
    if not args.chart.is_file():
        parser.error(f"chart file does not exist: {args.chart}")
    if args.profile_file and args.profile != "balanced":
        parser.error("use either --profile or --profile-file, not both")
    if args.format == "all" and args.output is None:
        parser.error("--output is required with --format all")
    args.chart = args.chart.resolve()
    if args.profile_file:
        args.profile_file = args.profile_file.resolve()
    if args.beat_grid:
        args.beat_grid = args.beat_grid.resolve()
    try:
        report = build_report(args)
        _write_output(report, args.format, args.output)
    except (OSError, ValueError, RuntimeError, json.JSONDecodeError) as error:
        print(f"difficulty-lab: {error}", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
