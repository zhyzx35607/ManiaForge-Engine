"""Difficulty scorecards built on ManiaForge's Rust normalization and strain output."""

from __future__ import annotations

import math
from bisect import bisect_right
from collections import defaultdict
from typing import Any


SKILLS = ("stream", "jump", "chord", "stamina", "density")
REFERENCE_INTENSITY = {
    "stream": 8.0,
    "jump": 1.0,
    "chord": 0.75,
    "stamina": 5.0,
    "density": 10.0,
}
PROFILES: dict[str, dict[str, float]] = {
    "balanced": {skill: 1.0 for skill in SKILLS},
    "stream_focus": {"stream": 1.5, "jump": 0.8, "chord": 0.7, "stamina": 1.0, "density": 0.8},
    "jump_focus": {"stream": 0.8, "jump": 1.6, "chord": 0.7, "stamina": 0.8, "density": 0.8},
    "chord_focus": {"stream": 0.8, "jump": 0.7, "chord": 1.7, "stamina": 0.8, "density": 0.8},
    "stamina_focus": {"stream": 0.9, "jump": 0.7, "chord": 0.7, "stamina": 1.7, "density": 0.8},
    "density_focus": {"stream": 0.8, "jump": 0.7, "chord": 0.7, "stamina": 0.8, "density": 1.7},
}


def _number(value: Any, label: str) -> float:
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        raise ValueError(f"{label} must be numeric")
    result = float(value)
    if not math.isfinite(result):
        raise ValueError(f"{label} must be finite")
    return result


def validate_chart(chart: dict[str, Any]) -> list[dict[str, Any]]:
    if not isinstance(chart, dict):
        raise ValueError("normalized chart must be a JSON object")
    keys = chart.get("keys")
    if isinstance(keys, bool) or not isinstance(keys, int) or not 1 <= keys <= 18:
        raise ValueError("chart keys must be between 1 and 18")
    objects = chart.get("hit_objects")
    if not isinstance(objects, list):
        raise ValueError("normalized chart must contain hit_objects")
    if len(objects) > 1_000_000:
        raise ValueError("chart exceeds the 1,000,000 event limit")
    ordered = []
    for index, obj in enumerate(objects):
        if not isinstance(obj, dict):
            raise ValueError(f"hit object {index} must be an object")
        time = obj.get("time")
        end_time = obj.get("end_time")
        lane = obj.get("column")
        is_hold = obj.get("is_hold")
        if any(isinstance(value, bool) or not isinstance(value, int) for value in (time, end_time, lane)):
            raise ValueError(f"hit object {index} has invalid time or lane")
        if not isinstance(is_hold, bool) or time < 0 or end_time < time or lane < 0 or lane >= keys:
            raise ValueError(f"hit object {index} has an invalid interval or lane")
        if is_hold and end_time <= time:
            raise ValueError(f"hold {index} must have positive duration")
        if not is_hold and end_time != time:
            raise ValueError(f"tap {index} cannot have a duration")
        ordered.append({"index": index, "time": time, "end_time": end_time, "lane": lane, "is_hold": is_hold})

    lane_busy_until = [-1] * keys
    lane_last_time: list[int | None] = [None] * keys
    for obj in sorted(ordered, key=lambda item: (item["time"], item["lane"], item["end_time"])):
        lane = obj["lane"]
        if obj["time"] < lane_busy_until[lane] or lane_last_time[lane] == obj["time"]:
            raise ValueError("chart contains overlapping events on the same lane")
        lane_busy_until[lane] = obj["end_time"]
        lane_last_time[lane] = obj["time"]
    return ordered


def analyze(
    chart: dict[str, Any],
    beat_grid: dict[str, Any],
    engine: dict[str, Any],
    profile: dict[str, Any],
    section_ms: int = 400,
    decay_ms: int = 1000,
) -> dict[str, Any]:
    if isinstance(section_ms, bool) or not isinstance(section_ms, int) or section_ms <= 0:
        raise ValueError("section interval must be a positive integer")
    decay_ms = _number(decay_ms, "decay interval")
    if decay_ms <= 0:
        raise ValueError("section and decay intervals must be positive")
    objects = validate_chart(chart)
    if not isinstance(beat_grid, dict):
        raise ValueError("beat-grid output must be a JSON object")
    grid_events = beat_grid.get("events")
    object_count = beat_grid.get("object_count")
    if (
        not isinstance(grid_events, list)
        or isinstance(object_count, bool)
        or not isinstance(object_count, int)
        or object_count != len(objects)
        or len(grid_events) != len(objects)
    ):
        raise ValueError("beat-grid output does not match normalized chart event count")
    beat_by_index: dict[int, tuple[float, float]] = {}
    for event in grid_events:
        if not isinstance(event, dict):
            raise ValueError("beat-grid output contains an invalid event")
        index = event.get("object_index")
        beat = event.get("start_beat", {})
        if not isinstance(beat, dict):
            raise ValueError("beat-grid output contains an invalid event position")
        numerator = beat.get("numerator")
        denominator = beat.get("denominator")
        if (
            isinstance(index, bool)
            or not isinstance(index, int)
            or not 0 <= index < len(objects)
            or index in beat_by_index
            or isinstance(event.get("start_ms"), bool)
            or not isinstance(event.get("start_ms"), int)
            or isinstance(event.get("end_ms"), bool)
            or not isinstance(event.get("end_ms"), int)
            or not isinstance(event.get("is_hold"), bool)
            or event.get("start_ms") != objects[index]["time"]
            or event.get("end_ms") != objects[index]["end_time"]
            or event.get("is_hold") != objects[index]["is_hold"]
            or not isinstance(numerator, int)
            or isinstance(numerator, bool)
            or not isinstance(denominator, int)
            or isinstance(denominator, bool)
            or denominator == 0
        ):
            raise ValueError("beat-grid event does not match the normalized chart")
        end_beat = event.get("end_beat", beat)
        if not isinstance(end_beat, dict):
            raise ValueError("beat-grid output contains an invalid event end position")
        end_numerator = end_beat.get("numerator")
        end_denominator = end_beat.get("denominator")
        if (
            isinstance(end_numerator, bool)
            or not isinstance(end_numerator, int)
            or not isinstance(end_denominator, int)
            or isinstance(end_denominator, bool)
            or end_denominator == 0
        ):
            raise ValueError("beat-grid output contains an invalid event end position")
        beat_by_index[index] = (numerator / denominator, end_numerator / end_denominator)
    if set(beat_by_index) != set(range(len(objects))):
        raise ValueError("beat-grid output is missing normalized chart events")

    if not isinstance(profile, dict):
        raise ValueError("profile must be a JSON object")
    weights = profile.get("weights")
    if not isinstance(weights, dict) or set(weights) != set(SKILLS):
        raise ValueError("profile weights must define stream, jump, chord, stamina, and density")
    clean_weights = {skill: _number(weights[skill], f"{skill} weight") for skill in SKILLS}
    if any(weight < 0 or weight > 10 for weight in clean_weights.values()) or not any(clean_weights.values()):
        raise ValueError("profile weights must be between 0 and 10 and not all zero")

    grouped: dict[int, list[dict[str, Any]]] = defaultdict(list)
    for obj in objects:
        grouped[(obj["time"] // section_ms) * section_ms].append(obj)

    if not isinstance(engine, dict):
        raise ValueError("Rust difficulty output must be a JSON object")
    engine_count = engine.get("event_count")
    if (
        isinstance(engine_count, bool)
        or not isinstance(engine_count, int)
        or engine_count != len(objects)
    ):
        raise ValueError("Rust difficulty output does not match normalized chart event count")
    raw_engine_sections = engine.get("sections")
    if not isinstance(raw_engine_sections, list):
        raise ValueError("Rust difficulty output has no section evidence")
    engine_sections: dict[int, dict[str, Any]] = {}
    for section in raw_engine_sections:
        if not isinstance(section, dict):
            raise ValueError("Rust difficulty output contains an invalid section")
        start_ms = section.get("start_ms")
        if (
            isinstance(start_ms, bool)
            or not isinstance(start_ms, int)
            or start_ms not in grouped
            or start_ms in engine_sections
            or isinstance(section.get("event_count"), bool)
            or not isinstance(section.get("event_count"), int)
            or section.get("event_count") != len(grouped[start_ms])
        ):
            raise ValueError("Rust difficulty sections do not match normalized chart sections")
        engine_sections[start_ms] = section
    if set(engine_sections) != set(grouped):
        raise ValueError("Rust difficulty output is missing normalized chart sections")

    ordered_objects = sorted(objects, key=lambda item: (item["time"], item["index"]))
    times = [obj["time"] for obj in ordered_objects]
    holds = [obj for obj in objects if obj["is_hold"]]
    hold_changes: dict[int, int] = defaultdict(int)
    for hold in holds:
        hold_changes[hold["time"]] += 1
        hold_changes[hold["end_time"]] -= 1
    hold_boundaries: list[int] = []
    hold_rates: list[int] = []
    hold_areas: list[float] = []
    active_holds = 0
    accumulated_hold_ms = 0.0
    previous_boundary = 0
    for boundary, delta in sorted(hold_changes.items()):
        accumulated_hold_ms += active_holds * (boundary - previous_boundary)
        hold_boundaries.append(boundary)
        hold_areas.append(accumulated_hold_ms)
        active_holds += delta
        hold_rates.append(active_holds)
        previous_boundary = boundary

    def hold_integral(time_ms: float) -> float:
        if not hold_boundaries or time_ms <= hold_boundaries[0]:
            return 0.0
        index = bisect_right(hold_boundaries, time_ms) - 1
        return hold_areas[index] + hold_rates[index] * (time_ms - hold_boundaries[index])

    sections: list[dict[str, Any]] = []
    peaks: dict[str, dict[str, Any] | None] = {skill: None for skill in SKILLS}
    for start_ms in sorted(grouped):
        section_objects = grouped[start_ms]
        end_ms = start_ms + section_ms
        base = engine_sections.get(start_ms, {})
        event_indices = [obj["index"] for obj in section_objects]
        count = len(section_objects)
        section_seconds = section_ms / 1000.0
        window_end = max(obj["time"] for obj in section_objects)
        window_start = window_end - decay_ms
        recent_count = bisect_right(times, window_end) - bisect_right(times, window_start)
        hold_lane_ms = hold_integral(end_ms) - hold_integral(start_ms)
        decay_seconds = decay_ms / 1000.0
        section_scores = {
            "stream": max(0.0, _number(base.get("speed", 0.0), "stream strain")),
            "jump": max(0.0, _number(base.get("coordination", 0.0), "jump strain")),
            "chord": max(0.0, _number(base.get("chord", 0.0), "chord strain")),
            "stamina": recent_count / decay_seconds + hold_lane_ms / section_ms,
            "density": count / section_seconds,
        }
        weighted = {
            skill: 2.0
            * math.log1p(section_scores[skill] / REFERENCE_INTENSITY[skill])
            * clean_weights[skill]
            for skill in SKILLS
        }
        dominant = max(SKILLS, key=lambda skill: weighted[skill])
        section = {
            "start_ms": start_ms,
            "end_ms": end_ms,
            "start_beat": min(beat_by_index[index][0] for index in event_indices),
            "end_beat": max(beat_by_index[index][1] for index in event_indices),
            "event_count": count,
            "score": math.sqrt(sum(value * value for value in weighted.values())),
            "dominant_skill": dominant,
            "skills": weighted,
        }
        sections.append(section)
        reason_by_skill = {
            "stream": f"lane strain {section_scores['stream']:.2f} over {count} events",
            "jump": f"lane-change coordination {section_scores['jump']:.2f} over {count} events",
            "chord": f"simultaneous-note strain {section_scores['chord']:.2f} over {count} events",
            "stamina": (
                f"{recent_count} events in the preceding {decay_seconds:.2f} s and "
                f"{hold_lane_ms / 1000.0:.2f} hold-lane seconds in this section"
            ),
            "density": f"{count / section_seconds:.2f} events/s in a {section_ms} ms section",
        }
        for skill in SKILLS:
            candidate = {
                "start_ms": start_ms,
                "end_ms": end_ms,
                "score": weighted[skill],
                "raw_peak": section_scores[skill],
                "reason": reason_by_skill[skill],
                "event_indices": event_indices,
            }
            if peaks[skill] is None or candidate["score"] > peaks[skill]["score"]:
                peaks[skill] = candidate

    skill_report = {
        skill: {
            "score": 0.0 if peak is None else peak["score"],
            "raw_peak": 0.0 if peak is None else peak["raw_peak"],
            "peak": peak,
        }
        for skill, peak in peaks.items()
    }
    overall_rating = math.sqrt(sum(item["score"] ** 2 for item in skill_report.values()))
    if overall_rating < 1.5:
        overall_level = "Beginner"
    elif overall_rating < 3.0:
        overall_level = "Easy"
    elif overall_rating < 5.0:
        overall_level = "Moderate"
    elif overall_rating < 7.0:
        overall_level = "Hard"
    elif overall_rating < 10.0:
        overall_level = "Expert"
    else:
        overall_level = "Extreme"

    metadata = chart.get("metadata") or {}
    timing_points = sorted(
        [point for point in chart.get("timing_points", []) if point.get("uninherited") and point.get("beat_length", 0) > 0],
        key=lambda point: point["time"],
    )
    tempo_segments = [
        {"start_ms": point["time"], "bpm": 60000.0 / point["beat_length"]}
        for point in timing_points
    ]
    if not tempo_segments:
        tempo_segments = [{"start_ms": 0, "bpm": 120.0}]
        timing_assumption = (
            "Chart timestamps are milliseconds; no red BPM point was present, so the Rust beat-grid "
            "used a 120 BPM fallback at 0 ms. Inherited SV changes are ignored by this rating model."
        )
    else:
        timing_assumption = (
            "Chart timestamps are milliseconds; exact beat positions come from the Rust beat-grid. "
            "Red timing points set BPM. Inherited SV changes are ignored by this rating model."
        )
    duration_ms = max((obj["end_time"] for obj in objects), default=0)
    peak_list = [
        {"skill": skill, **peak}
        for skill, peak in peaks.items()
        if peak is not None and peak["score"] > 0
    ]
    return {
        "schema_version": 1,
        "algorithm": "maniaforge-difficulty-lab-v1",
        "chart": {
            "title": metadata.get("title", ""),
            "artist": metadata.get("artist", ""),
            "creator": metadata.get("creator", ""),
            "version": metadata.get("version", ""),
            "source": metadata.get("source", ""),
            "keys": chart["keys"],
            "event_count": len(objects),
            "duration_ms": duration_ms,
            "hold_count": len(holds),
        },
        "profile": {"name": profile["name"], "weights": clean_weights},
        "timing": {
            "source": "mania-beatgrid inspect",
            "assumption": timing_assumption,
            "tempo_segments": tempo_segments,
            "beat_grid_events": len(grid_events),
        },
        "summary": {
            "overall_level": overall_level,
            "overall_rating": overall_rating,
            "event_count": len(objects),
            "section_ms": section_ms,
            "decay_ms": decay_ms,
            "model_note": "Local explainable estimate; not an official game rating. Each skill uses 2 × ln(1 + measured intensity / reference intensity) × profile weight; overall rating is the Euclidean norm of skill scores.",
            "reference_intensity": REFERENCE_INTENSITY,
        },
        "skills": skill_report,
        "sections": sections,
        "peaks": peak_list,
    }
