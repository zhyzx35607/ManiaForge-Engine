(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  if (root) root.JudgementLedger = api;
})(typeof globalThis !== 'undefined' ? globalThis : this, function () {
  'use strict';

  const SCHEMA_VERSION = 1;

  function captureRun(chart, alignment, timingOffsetMs, chartText, chartTimeOffsetMs = 0, playedAt = new Date().toISOString()) {
    const timingOffset = Number.isFinite(timingOffsetMs) ? timingOffsetMs : 0;
    const chartTimeOffset = Number.isFinite(chartTimeOffsetMs) ? chartTimeOffsetMs : 0;

    return {
      schema_version: SCHEMA_VERSION,
      played_at: playedAt,
      chart: {
        title: chart.title,
        artist: chart.artist || '',
        difficulty: chart.difficulty,
        keys: chart.keys,
        duration_ms: chart.duration_ms
      },
      chart_text: String(chartText || ''),
      timing_offset_ms: timingOffset,
      clip: {
        start_ms: chartTimeOffset,
        end_ms: chartTimeOffset + chart.duration_ms
      },
      records: alignment.notes.map(note => ({
        object_index: note.object_index,
        time_ms: chartTimeOffset + note.time_ms,
        column: note.column,
        judgment: note.judgment,
        error_ms: note.judgment === 'miss' ? null : note.error_ms ?? null
      }))
    };
  }

  return { captureRun, SCHEMA_VERSION };
});
