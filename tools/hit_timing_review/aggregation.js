(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  if (root) root.HitTimingReview = api;
})(typeof globalThis !== 'undefined' ? globalThis : this, function () {
  'use strict';

  // 使用固定的十秒乐段，方便玩家在每次练习之间比较同一首歌的位置。
  const SECTION_INTERVAL_MS = 10_000;

  function finiteNumber(value) {
    if (value === null || value === undefined || value === '') return null;
    const number = Number(value);
    return Number.isFinite(number) ? number : null;
  }

  function summarizeRun(run) {
    const records = Array.isArray(run?.records) ? run.records : [];
    const declaredDuration = finiteNumber(run?.chart?.duration_ms);
    const lastRecordTime = records.reduce((latest, record) => {
      const time = finiteNumber(record?.time_ms);
      return time !== null && time >= 0 ? Math.max(latest, time) : latest;
    }, 0);
    const durationMs = Math.max(0, declaredDuration ?? lastRecordTime);
    const sectionCount = Math.ceil(durationMs / SECTION_INTERVAL_MS);
    const sections = Array.from({ length: sectionCount }, (_, index) => ({
      index,
      start_ms: index * SECTION_INTERVAL_MS,
      end_ms: Math.min(durationMs, (index + 1) * SECTION_INTERVAL_MS),
      early: 0,
      late: 0,
      samples: 0,
      misses: 0,
      errors_ms: []
    }));

    for (const record of records) {
      const timeMs = finiteNumber(record?.time_ms);
      if (timeMs === null || timeMs < 0 || timeMs >= durationMs || !sections.length) continue;
      const section = sections[Math.floor(timeMs / SECTION_INTERVAL_MS)];
      if (!section) continue;

      if (record.judgment === 'miss') {
        section.misses++;
        continue;
      }

      const errorMs = finiteNumber(record.error_ms);
      if (errorMs === null) continue;
      section.samples++;
      section.errors_ms.push(errorMs);
      if (errorMs < 0) section.early++;
      if (errorMs > 0) section.late++;
    }

    return {
      duration_ms: durationMs,
      interval_ms: SECTION_INTERVAL_MS,
      sections
    };
  }

  return { summarizeRun, SECTION_INTERVAL_MS };
});
