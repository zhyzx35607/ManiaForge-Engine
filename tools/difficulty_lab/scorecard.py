"""Small, dependency-free renderers for difficulty-lab reports."""

from html import escape
import json


SKILLS = ("stream", "jump", "chord", "stamina", "density")


def _skills(report):
    return report.get("skills", {})


def _score(value):
    if isinstance(value, dict):
        return value.get("score", value.get("value", 0))
    return value


def _format_score(value):
    try:
        return f"{float(value):.2f}"
    except (TypeError, ValueError):
        return str(value)


def _md(value):
    return escape(str(value), quote=False).replace("|", "&#124;").replace("\n", " ")


def _interval(peak):
    start = peak.get("start_ms", peak.get("time_ms", 0))
    end = peak.get("end_ms", start)
    return f"{_format_score(start)}–{_format_score(end)} ms"


def _beat_span(section):
    start, end = section.get("start_beat"), section.get("end_beat")
    if start is None or end is None:
        return "—"
    try:
        return f"{float(start):.8g}–{float(end):.8g} beats"
    except (TypeError, ValueError):
        return "—"


def _peak_reason(peak):
    return peak.get("reason", peak.get("explanation", "Measured peak section"))


def render_markdown(report):
    """Render a report as readable Markdown."""
    chart = report.get("chart", {})
    summary = report.get("summary", {})
    timing = report.get("timing", {})
    profile = report.get("profile", {})
    title = chart.get("title") or "Untitled chart"
    artist = chart.get("artist") or "Unknown artist"
    source = chart.get("source") or (chart.get("metadata") or {}).get("source")
    peaks = report.get("peaks", [])

    lines = [
        f"# {_md(title)} — difficulty scorecard",
        "",
        f"**Artist:** {_md(artist)}  ",
        f"**Creator:** {_md(chart.get('creator', 'Unknown'))}  ",
        f"**Difficulty:** {_md(chart.get('version', 'Unspecified'))}  ",
        f"**Keys:** {chart.get('keys', 'Unknown')} · **Objects:** {chart.get('event_count', summary.get('event_count', 'Unknown'))}  ",
        f"**Duration:** {_format_score(chart.get('duration_ms', 0))} ms · **Holds:** {chart.get('hold_count', 0)}  ",
        f"**Profile:** {_md(profile.get('name', 'Default'))}  ",
        f"**Overall level:** {_md(summary.get('overall_level', 'Unrated'))} · "
        f"**Rating:** {_format_score(summary.get('overall_rating', 0))}",
        "",
        "## Timing assumptions",
        "",
    ]
    if source:
        lines.insert(5, f"**Source:** {_md(source)}  ")
    for key in ("source", "assumption", "beat_grid_events"):
        if key in timing:
            lines.append(f"- **{key.replace('_', ' ').capitalize()}:** {_md(timing[key])}")
    for segment in timing.get("tempo_segments", []):
        lines.append(
            f"- **Tempo:** {_format_score(segment.get('bpm', 0))} BPM from "
            f"{_format_score(segment.get('start_ms', 0))} ms"
        )
    if not timing:
        lines.append("- Timing follows the chart's parsed timing points.")
    if profile.get("weights"):
        lines.append("- **Profile weights:** " + ", ".join(f"{_md(key)} {value}" for key, value in profile["weights"].items()))
    for key in ("section_ms", "decay_ms"):
        if key in summary:
            lines.append(f"- **{key.replace('_', ' ').capitalize()}:** {summary[key]} ms")

    lines.extend(["", "## Skill dimensions", "", "| Skill | Score | Measured reason |", "| --- | ---: | --- |"])
    for skill in SKILLS:
        value = _skills(report).get(skill, 0)
        peak = value.get("peak", {}) if isinstance(value, dict) else {}
        reason = (value.get("reason") or peak.get("reason", "")) if isinstance(value, dict) else ""
        lines.append(f"| {skill.capitalize()} | {_format_score(_score(value))} | {_md(reason) if reason else '—'} |")

    lines.extend(["", "## Notable peaks", ""])
    if peaks:
        for peak in peaks:
            skill = peak.get("skill", "overall").capitalize()
            event_indices = peak.get("event_indices", [])
            evidence = f"Events: {', '.join(map(str, event_indices))}. " if event_indices else ""
            lines.append(
                f"- **{skill}** · {_interval(peak)} · score {_format_score(peak.get('score', 0))}: "
                f"{_md(evidence + str(_peak_reason(peak)))}"
            )
    else:
        lines.append("No peak sections were reported.")

    lines.extend(["", "## Strain segments", "", "| Time | Beat span | Events | Score | Dominant skill |", "| --- | --- | ---: | ---: | --- |"])
    for section in report.get("sections", []):
        start = section.get("start_ms", 0)
        end = section.get("end_ms", start)
        score = section.get("score", section.get("overall_score", 0))
        lines.append(
            f"| {_format_score(start)}–{_format_score(end)} ms | {_beat_span(section)} | {section.get('event_count', 0)} | "
            f"{_format_score(score)} | {_md(section.get('dominant_skill', '—'))} |"
        )
    return "\n".join(lines) + "\n"


def _section_is_peak(section, peaks):
    return bool(_section_peaks(section, peaks))


def _section_peaks(section, peaks):
    start = section.get("start_ms")
    end = section.get("end_ms", start)
    return [
        peak for peak in peaks
        if peak.get("start_ms") == start
        and peak.get("end_ms", peak.get("start_ms")) == end
    ]


def _strain_svg(sections, peaks):
    if not sections:
        return '<p class="empty">No strain segments were reported.</p>'
    times = [section.get("start_ms", 0) for section in sections]
    ends = [section.get("end_ms", section.get("start_ms", 0)) for section in sections]
    first, last = min(times), max(ends)
    span = max(last - first, 1)
    values = [
        float(section.get("score", section.get("overall_score", max(
            (_score(value) for value in section.get("skills", {}).values()), default=0
        ))))
        for section in sections
    ]
    maximum = max(max(values, default=0), 1e-9)
    mid_y = 106
    top_y = 32
    rects = []
    for section, value in zip(sections, values):
        start = section.get("start_ms", 0)
        end = section.get("end_ms", start)
        x = 48 + (start - first) / span * 924
        width = max((end - start) / span * 924, 3)
        y = 180 - value / maximum * 148
        height = 180 - y
        section_peaks = _section_peaks(section, peaks)
        peak = bool(section_peaks)
        label = f"{start}–{end} ms · score {_format_score(value)} · {section.get('event_count', 0)} events"
        peak_details = [
            {
                "id": item.get("skill", "overall"),
                "score": item.get("score", 0),
                "event_indices": item.get("event_indices", []),
            }
            for item in section_peaks
        ]
        if section_peaks:
            details = "; ".join(
                f"{item.get('skill', 'overall')} {_format_score(item.get('score', 0))}: "
                f"{_peak_reason(item)} (events {', '.join(map(str, item.get('event_indices', [])))})"
                for item in section_peaks
            )
            label += f" · peaks: {details}"
        peak_data = (
            f' data-peak-details="{escape(json.dumps(peak_details, separators=(",", ":")))}"'
            if section_peaks else ""
        )
        rects.append(
            f'<rect class="strain-bar{" peak" if peak else ""}"{peak_data} x="{x:.2f}" y="{y:.2f}" '
            f'width="{width:.2f}" height="{height:.2f}" rx="2"><title>{escape(label)}</title></rect>'
        )
    return (
        '<svg class="strain-chart" viewBox="0 0 1000 220" role="img" '
        'aria-label="Strain by chart section; red bars mark peak sections">'
        '<line x1="48" y1="32" x2="48" y2="180" class="axis"/>'
        '<line x1="48" y1="180" x2="972" y2="180" class="axis"/>'
        f'<line x1="48" y1="{mid_y}" x2="972" y2="{mid_y}" class="gridline"/>'
        f'<line x1="48" y1="{top_y}" x2="972" y2="{top_y}" class="gridline"/>'
        f'<text x="42" y="{top_y + 4}" text-anchor="end" class="axis-label">{escape(_format_score(maximum))}</text>'
        f'<text x="42" y="{mid_y + 4}" text-anchor="end" class="axis-label">{escape(_format_score(maximum / 2))}</text>'
        '<text x="42" y="184" text-anchor="end" class="axis-label">0</text>'
        '<text x="48" y="207" class="axis-label">'
        f'{escape(_format_score(first))} ms</text><text x="972" y="207" text-anchor="end" class="axis-label">'
        f'{escape(_format_score(last))} ms</text>{"".join(rects)}</svg>'
    )


def render_html(report):
    """Render a fully self-contained HTML scorecard with inline SVG and CSS."""
    chart = report.get("chart", {})
    summary = report.get("summary", {})
    profile = report.get("profile", {})
    timing = report.get("timing", {})
    peaks = report.get("peaks", [])
    sections = report.get("sections", [])
    title = chart.get("title") or "Untitled chart"
    artist = chart.get("artist") or "Unknown artist"
    source = chart.get("source") or (chart.get("metadata") or {}).get("source")
    source_label = f' · Source: {escape(str(source))}' if source else ""
    overall = summary.get("overall_level", "Unrated")
    rating = summary.get("overall_rating", 0)

    skill_cards = []
    skill_values = [_score(_skills(report).get(skill, 0)) for skill in SKILLS]
    try:
        skill_scale = max((float(value) for value in skill_values), default=0) or 1
    except (TypeError, ValueError):
        skill_scale = 1
    for skill in SKILLS:
        value = _skills(report).get(skill, 0)
        numeric = _score(value)
        peak = value.get("peak", {}) if isinstance(value, dict) else {}
        reason = (value.get("reason") or peak.get("reason", "")) if isinstance(value, dict) else ""
        try:
            width = max(0.0, min(float(numeric) / skill_scale * 100, 100.0))
        except (TypeError, ValueError):
            width = 0
        skill_cards.append(
            f'<article class="skill"><div class="skill-heading"><h3>{skill.capitalize()}</h3>'
            f'<strong>{escape(_format_score(numeric))}</strong></div>'
            f'<div class="meter"><span style="width:{width:.2f}%"></span></div>'
            f'<p>{escape(str(reason or "Measured from chart events and timing."))}</p></article>'
        )

    timing_rows = []
    for key in ("source", "assumption", "beat_grid_events"):
        if key in timing:
            timing_rows.append(
                f'<div class="fact"><dt>{escape(key.replace("_", " ").capitalize())}</dt>'
                f'<dd>{escape(str(timing[key]))}</dd></div>'
            )
    for segment in timing.get("tempo_segments", []):
        timing_rows.append(
            '<div class="fact"><dt>Tempo</dt><dd>'
            f'{escape(_format_score(segment.get("bpm", 0)))} BPM from '
            f'{escape(_format_score(segment.get("start_ms", 0)))} ms</dd></div>'
        )
    if profile.get("weights"):
        weights = ", ".join(f"{key} {value}" for key, value in profile["weights"].items())
        timing_rows.append(f'<div class="fact"><dt>Profile weights</dt><dd>{escape(weights)}</dd></div>')
    for key in ("section_ms", "decay_ms"):
        if key in summary:
            timing_rows.append(
                f'<div class="fact"><dt>{escape(key.replace("_", " ").capitalize())}</dt>'
                f'<dd>{escape(str(summary[key]))} ms</dd></div>'
            )
    if not timing_rows:
        timing_rows.append('<div class="fact"><dt>Assumption</dt><dd>Chart timing points are used as supplied.</dd></div>')

    peak_items = []
    for peak in peaks:
        event_indices = peak.get("event_indices", [])
        evidence = f"Events: {', '.join(map(str, event_indices))}. " if event_indices else ""
        peak_items.append(
            f'<li data-peak-id="{escape(str(peak.get("skill", "overall")))}" '
            f'data-peak-score="{escape(json.dumps(peak.get("score", 0), separators=(",", ":")))}" '
            f'data-event-indices="{escape(json.dumps(event_indices, separators=(",", ":")))}">'
            '<strong>' + escape(str(peak.get("skill", "overall")).capitalize()) + '</strong>'
            f'<span>{escape(_interval(peak))} · score {escape(_format_score(peak.get("score", 0)))}</span>'
            f'<p>{escape(str(evidence + str(_peak_reason(peak))))}</p></li>'
        )
    if not peak_items:
        peak_items.append('<li class="empty">No peak sections were reported.</li>')

    segment_rows = []
    for section in sections:
        start = section.get("start_ms", 0)
        end = section.get("end_ms", start)
        section_peaks = _section_peaks(section, peaks)
        peak_details = "<br>".join(
            f'<strong>{escape(str(peak.get("skill", "overall")).capitalize())} '
            f'{escape(_format_score(peak.get("score", 0)))}</strong>: '
            f'{escape(str(_peak_reason(peak)))} '
            f'<span class="subtle">(events {escape(", ".join(map(str, peak.get("event_indices", []))))})</span>'
            for peak in section_peaks
        ) or "—"
        row_class = ' class="peak-row"' if _section_is_peak(section, peaks) else ""
        segment_rows.append(
            f'<tr{row_class}>'
            f'<td>{escape(_format_score(start))}–{escape(_format_score(end))} ms</td>'
            f'<td>{escape(_beat_span(section))}</td>'
            f'<td>{section.get("event_count", 0)}</td>'
            f'<td>{escape(_format_score(section.get("score", section.get("overall_score", 0))))}</td>'
            f'<td>{escape(str(section.get("dominant_skill", "—")))}</td>'
            f'<td>{peak_details}</td></tr>'
        )
    if not segment_rows:
        segment_rows.append('<tr><td colspan="6" class="empty">No strain segments were reported.</td></tr>')

    embedded_report = json.dumps(report, ensure_ascii=False, separators=(",", ":"))
    embedded_report = embedded_report.replace("&", "\\u0026").replace("<", "\\u003c").replace(">", "\\u003e")

    return f'''<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>{escape(str(title))} — ManiaForge difficulty scorecard</title>
<style>
:root{{color-scheme:light;--ink:#17212b;--muted:#596a78;--line:#d9e2e9;--paper:#f4f7f9;--card:#fff;--blue:#176b87;--peak:#c34646}}
*{{box-sizing:border-box}}body{{margin:0;background:var(--paper);color:var(--ink);font:16px/1.5 system-ui,-apple-system,"Segoe UI",sans-serif}}
main{{max-width:1040px;margin:0 auto;padding:32px 20px 56px}}header,.panel,.skill{{background:var(--card);border:1px solid var(--line);border-radius:12px}}
header{{padding:28px;margin-bottom:18px}}h1{{font-size:clamp(1.6rem,4vw,2.5rem);line-height:1.1;margin:0 0 8px}}h2{{font-size:1.2rem;margin:0 0 18px}}h3{{font-size:1rem;margin:0}}p{{margin:8px 0 0}}.subtle,.skill p,.peak-list p{{color:var(--muted)}}
.summary{{display:flex;flex-wrap:wrap;gap:12px;margin-top:22px}}.badge{{padding:10px 14px;background:#e8f3f6;border-radius:8px}}.badge strong{{display:block;font-size:1.2rem}}
.panel{{padding:22px;margin-top:18px}}.skills{{display:grid;grid-template-columns:repeat(auto-fit,minmax(165px,1fr));gap:12px}}.skill{{padding:15px}}.skill-heading{{display:flex;justify-content:space-between;align-items:baseline;gap:8px}}.meter{{height:8px;background:#e5edf1;border-radius:8px;margin:12px 0 8px;overflow:hidden}}.meter span{{display:block;height:100%;background:var(--blue);border-radius:8px}}
.facts{{display:grid;grid-template-columns:repeat(auto-fit,minmax(180px,1fr));gap:12px}}.fact dt{{font-size:.82rem;color:var(--muted)}}.fact dd{{margin:2px 0 0;font-weight:600;overflow-wrap:anywhere}}
.strain-chart{{display:block;width:100%;height:auto;min-height:150px}}.axis{{stroke:var(--line);stroke-width:2}}.gridline{{stroke:var(--line);stroke-width:1;stroke-dasharray:3 4}}.axis-label{{fill:var(--muted);font-size:12px}}.strain-bar{{fill:#398ba2;opacity:.86}}.strain-bar.peak{{fill:var(--peak);opacity:1;stroke:#8d2929;stroke-width:2}}
.peak-list{{list-style:none;margin:0;padding:0;display:grid;gap:10px}}.peak-list li{{border-left:4px solid var(--peak);padding:8px 12px;background:#fff7f6}}.peak-list li span{{display:block;color:var(--muted)}}table{{border-collapse:collapse;width:100%;font-size:.94rem}}th,td{{text-align:left;padding:10px;border-bottom:1px solid var(--line)}}th{{color:var(--muted);font-weight:600}}.peak-row{{background:#fff1ef}}.peak-row td:first-child{{font-weight:700;color:#8d2929}}.empty{{color:var(--muted)}}footer{{padding:18px 4px;color:var(--muted);font-size:.86rem}}
@media(max-width:600px){{main{{padding:16px 12px 36px}}header,.panel{{padding:18px}}table{{font-size:.84rem}}th,td{{padding:8px 5px}}}}
</style></head><body><main>
<script type="application/json" id="scorecard-data">{embedded_report}</script>
<header><p class="subtle">ManiaForge · Difficulty analysis</p><h1>{escape(str(title))}</h1>
<p class="subtle">Artist: {escape(str(artist))} · Creator: {escape(str(chart.get('creator', 'Unknown creator')))}{source_label} · Version: {escape(str(chart.get('version', 'Unspecified')))} · {escape(str(chart.get('keys', 'Unknown')))} keys · {escape(str(chart.get('event_count', summary.get('event_count', 'Unknown'))))} events · {escape(str(chart.get('duration_ms', 0)))} ms · {escape(str(chart.get('hold_count', 0)))} holds</p>
<div class="summary"><div class="badge"><span>Overall level</span><strong data-summary-field="overall_level" data-value="{escape(json.dumps(overall, ensure_ascii=False))}">{escape(str(overall))}</strong></div>
<div class="badge"><span>Difficulty rating</span><strong data-summary-field="overall_rating" data-value="{escape(json.dumps(rating))}">{escape(_format_score(rating))}</strong></div>
<div class="badge"><span>Profile</span><strong>{escape(str(profile.get('name', 'Default')))}</strong></div></div></header>
<section class="panel"><h2>Skill dimensions</h2><div class="skills">{"".join(skill_cards)}</div></section>
<section class="panel"><h2>Timing assumptions</h2><dl class="facts">{"".join(timing_rows)}</dl></section>
<section class="panel"><h2>Strain by section</h2>{_strain_svg(sections, peaks)}</section>
<section class="panel"><h2>Notable peaks</h2><ul class="peak-list">{"".join(peak_items)}</ul></section>
<section class="panel"><h2>Measured sections</h2><div style="overflow-x:auto"><table><thead><tr><th>Time</th><th>Beat span</th><th>Events</th><th>Score</th><th>Dominant skill</th><th>Exact peaks</th></tr></thead><tbody>{"".join(segment_rows)}</tbody></table></div></section>
<footer>{escape(str(summary.get('model_note', 'Ratings are explainable chart estimates based on the selected profile and timing assumptions.')))}</footer>
</main></body></html>'''
