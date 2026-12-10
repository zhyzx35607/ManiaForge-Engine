const assert = require('node:assert/strict');
const { summarizeRun } = require('./aggregation.js');

const result = summarizeRun({
  chart: { duration_ms: 25_000 },
  records: [
    { time_ms: 1_200, judgment: 'great', error_ms: -24 },
    { time_ms: 4_000, judgment: 'miss', error_ms: 200 },
    { time_ms: 12_500, judgment: 'good', error_ms: 31 },
    { time_ms: 13_000, judgment: 'great', error_ms: 0 },
    { time_ms: 14_000, judgment: 'great', error_ms: null }
  ]
});

assert.deepEqual(result.sections.map(({ start_ms, end_ms, early, late, samples, misses, errors_ms }) => ({
  start_ms, end_ms, early, late, samples, misses, errors_ms
})), [
  { start_ms: 0, end_ms: 10_000, early: 1, late: 0, samples: 1, misses: 1, errors_ms: [-24] },
  { start_ms: 10_000, end_ms: 20_000, early: 0, late: 1, samples: 2, misses: 0, errors_ms: [31, 0] },
  { start_ms: 20_000, end_ms: 25_000, early: 0, late: 0, samples: 0, misses: 0, errors_ms: [] }
]);

const noHits = summarizeRun({
  chart: { duration_ms: 10_000 },
  records: [{ time_ms: 250, judgment: 'miss', error_ms: null }]
});
assert.deepEqual(noHits.sections.map(({ samples, misses, errors_ms }) => ({ samples, misses, errors_ms })), [
  { samples: 0, misses: 1, errors_ms: [] }
]);

console.log('乐段偏差归集冒烟通过：早晚方向、样本数、漏击隔离和空样本段正确。');
