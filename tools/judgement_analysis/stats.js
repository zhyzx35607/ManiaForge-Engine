(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  if (root) root.JudgementAnalysis = api;
})(typeof globalThis !== 'undefined' ? globalThis : this, function () {
  'use strict';

  const BIN_WIDTH_MS = 20;
  const FIRST_BIN_MS = -120;
  const BIN_COUNT = 12;
  const PHRASE_INTERVAL_MS = 10000;
  const PRACTICE_HALF_WINDOW_MS = 2500;
  const MIN_CLIP_MS = 250;

  function analyzeRun(run) {
    const keys = Number(run.chart.keys);
    const lanes = Array.from({ length: keys }, (_, column) => ({
      column,
      early: 0,
      late: 0,
      hits: 0,
      misses: 0,
      histogram: Array.from({ length: BIN_COUNT }, (_, index) => ({
        lower_ms: FIRST_BIN_MS + index * BIN_WIDTH_MS,
        count: 0
      }))
    }));

    for (const record of run.records) {
      const lane = lanes[record.column];
      if (record.judgment === 'miss') {
        lane.misses++;
        continue;
      }

      lane.hits++;
      if (record.error_ms == null) continue;
      if (record.error_ms < 0) lane.early++;
      if (record.error_ms > 0) lane.late++;
      const index = Math.max(0, Math.min(BIN_COUNT - 1, Math.floor((record.error_ms - FIRST_BIN_MS) / BIN_WIDTH_MS)));
      lane.histogram[index].count++;
    }

    return {
      lanes,
      total: run.records.length,
      misses: lanes.reduce((sum, lane) => sum + lane.misses, 0),
      hits: lanes.reduce((sum, lane) => sum + lane.hits, 0)
    };
  }

  function summarizePhrases(run) {
    const phrases = new Map();
    for (const record of run.records) {
      const timeMs = Number(record.time_ms);
      if (!Number.isFinite(timeMs) || timeMs < 0) continue;
      const index = Math.floor(timeMs / PHRASE_INTERVAL_MS);
      if (!phrases.has(index)) {
        const startMs = index * PHRASE_INTERVAL_MS;
        phrases.set(index, {
          index,
          start_ms: startMs,
          end_ms: startMs + PHRASE_INTERVAL_MS,
          early: 0,
          late: 0,
          samples: 0,
          misses: 0
        });
      }
      const phrase = phrases.get(index);
      if (record.judgment === 'miss') {
        phrase.misses++;
        continue;
      }
      if (record.error_ms == null || !Number.isFinite(Number(record.error_ms))) continue;
      phrase.samples++;
      if (record.error_ms < 0) phrase.early++;
      if (record.error_ms > 0) phrase.late++;
    }
    return Array.from(phrases.values()).sort((left, right) => left.index - right.index);
  }

  function recommendedClip(timeMs, durationMs) {
    const duration = Math.max(0, Number(durationMs) || 0);
    const position = Math.max(0, Math.min(duration, Number(timeMs) || 0));
    let start = Math.max(0, position - PRACTICE_HALF_WINDOW_MS);
    let end = Math.min(duration, position + PRACTICE_HALF_WINDOW_MS);
    if (duration >= MIN_CLIP_MS && end - start < MIN_CLIP_MS) {
      end = Math.min(duration, start + MIN_CLIP_MS);
      start = Math.max(0, end - MIN_CLIP_MS);
    }
    return { start_ms: Math.round(start), end_ms: Math.round(end), position_ms: Math.round(position) };
  }

  function formatTime(milliseconds) {
    const value = Math.max(0, Number(milliseconds) || 0);
    const minutes = Math.floor(value / 60000);
    const seconds = Math.floor(value / 1000) % 60;
    const tenths = Math.floor(value / 100) % 10;
    return `${String(minutes).padStart(2, '0')}:${String(seconds).padStart(2, '0')}.${tenths}`;
  }

  function formatError(errorMs) {
    if (errorMs == null) return '无命中偏差';
    if (errorMs < 0) return `提前 ${Math.abs(Math.round(errorMs))} ms`;
    if (errorMs > 0) return `滞后 ${Math.round(errorMs)} ms`;
    return '正时';
  }

  function judgmentLabel(judgment) {
    return ({ great: '优秀', good: '良好', ok: 'OK', miss: '漏击' })[judgment] || judgment;
  }

  function encodeChart(text) {
    const bytes = new TextEncoder().encode(text);
    let binary = '';
    for (let offset = 0; offset < bytes.length; offset += 0x8000) {
      binary += String.fromCharCode(...bytes.subarray(offset, offset + 0x8000));
    }
    return btoa(binary).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/g, '');
  }

  function practiceUrl(run, record) {
    const range = recommendedClip(record.time_ms, run.chart.duration_ms);
    const query = new URLSearchParams({
      clipStart: String(range.start_ms),
      clipEnd: String(range.end_ms),
      position: String(range.position_ms)
    });
    return `/?${query.toString()}#osu=${encodeChart(run.chart_text)}`;
  }

  return { analyzeRun, summarizePhrases, PHRASE_INTERVAL_MS, recommendedClip, formatTime, formatError, judgmentLabel, encodeChart, practiceUrl };
});
