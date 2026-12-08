(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  if (root) root.SectionPractice = api;
})(typeof globalThis !== 'undefined' ? globalThis : this, function () {
  'use strict';
  const HIT_WINDOW = 120;
  const MIN_CLIP_MS = 250;

  function clampRange(startMs, endMs, durationMs) {
    const duration = Math.max(0, Number.isFinite(Number(durationMs)) ? Number(durationMs) : 0);
    const minimum = Math.min(MIN_CLIP_MS, duration);
    let start = Number.isFinite(Number(startMs)) ? Number(startMs) : 0;
    let end = Number.isFinite(Number(endMs)) ? Number(endMs) : Math.min(duration, start + minimum);
    start = Math.max(0, Math.min(duration, start));
    end = Math.max(0, Math.min(duration, end));
    if (end - start < minimum) {
      end = Math.min(duration, start + minimum);
      if (end - start < minimum) start = Math.max(0, end - minimum);
    }
    return { start_ms: start, end_ms: end };
  }

  function summarizeRound(chart, events, startMs, endMs, alignFn) {
    const selected = chart.objects.filter(object => object.time_ms >= startMs && object.time_ms < endMs);
    const clipChart = {
      ...chart,
      duration_ms: endMs - startMs,
      objects: selected.map(object => ({
        ...object,
        time_ms: object.time_ms - startMs,
        end_time_ms: Math.max(object.time_ms, Math.min(object.end_time_ms, endMs)) - startMs
      }))
    };
    const sourceEvents = Array.isArray(events) ? events : (events && events.events) || [];
    const clipEvents = sourceEvents
      .filter(event => event.time_ms >= startMs - HIT_WINDOW && event.time_ms <= endMs + HIT_WINDOW)
      .map(event => ({ ...event, time_ms: event.time_ms - startMs }));
    const result = alignFn(clipChart, clipEvents);
    return {
      accuracy: result.accuracy,
      counts: { ...result.counts },
      total: selected.length,
      misses: result.counts.miss,
      combo: result.combo,
      max_combo: result.max_combo,
      score: result.score
    };
  }

  function withComparison(current, previous) {
    return {
      ...current,
      delta: previous ? {
        accuracy: current.accuracy - previous.accuracy,
        misses: current.misses - previous.misses,
        max_combo: current.max_combo - previous.max_combo
      } : { accuracy: null, misses: null, max_combo: null }
    };
  }

  return { clampRange, summarizeRound, withComparison };
});
