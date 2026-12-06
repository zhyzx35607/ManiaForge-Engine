const assert = require('node:assert/strict');
const JudgementLedger = require('../judgement-ledger.js');

const chart = {
  title: 'Factory 短谱',
  artist: 'ManiaForge',
  difficulty: '测试',
  keys: 4,
  duration_ms: 5000,
};
const alignment = {
  notes: [
    { object_index: 0, time_ms: 0, column: 0, judgment: 'good', error_ms: -24 },
    { object_index: 1, time_ms: 600, column: 2, judgment: 'ok', error_ms: 31 },
    { object_index: 2, time_ms: 1200, column: 3, judgment: 'miss', error_ms: null },
  ],
};

const run = JudgementLedger.captureRun(chart, alignment, 12, '[HitObjects]\n...', 3000, '2026-12-06T00:00:00.000Z');
assert.equal(run.schema_version, 1);
assert.equal(run.timing_offset_ms, 12, '分析记录包含本局使用的输入偏移');
assert.equal(run.chart_text, '[HitObjects]\n...', '分析可从原谱面重新进入练习');
assert.equal(run.chart.duration_ms, 5000, '保留原谱面长度供片段定位使用');
assert.deepEqual(run.records.map(note => [note.time_ms, note.column, note.judgment, note.error_ms]), [
  [3000, 0, 'good', -24],
  [3600, 2, 'ok', 31],
  [4200, 3, 'miss', null],
]);
assert.equal(run.records[0].error_ms < 0, true, '提前命中的有符号偏差为负');
assert.equal(run.records[1].error_ms > 0, true, '滞后命中的有符号偏差为正');
assert.equal(JSON.parse(JSON.stringify(run)).records[2].error_ms, null, '漏击明确没有偏差值');

console.log('judgement ledger smoke: early, late, miss and absolute chart times');
