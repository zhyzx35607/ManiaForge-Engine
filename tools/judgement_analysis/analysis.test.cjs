const assert = require('node:assert/strict');
const GhostRace = require('../ghost_race/app.js');
const JudgementLedger = require('../ghost_race/judgement-ledger.js');
const Analysis = require('./stats.js');

const chartText = `osu file format v14
[General]
Mode: 3
[Metadata]
Title: Smoke Chart
Artist: Factory
Version: Short
[Difficulty]
CircleSize: 2
[HitObjects]
64,192,1000,1,0
320,192,1300,1,0
64,192,1600,1,0
`;
const chart = GhostRace.parseOsu(chartText);
assert.equal(chart.duration_ms, 601, '谱面播放区间包含最后一音符，避免结算前被片段边界排除');
const alignment = GhostRace.align(chart, { events: [
  { time_ms: -30, column: 0, action: 'down' },
  { time_ms: 365, column: 1, action: 'down' }
] });
const run = JudgementLedger.captureRun(chart, alignment, 0, chartText, 100);
run.chart.duration_ms = 700;
const summary = Analysis.analyzeRun(run);

assert.deepEqual(summary.lanes.map(({ early, late, hits, misses }) => ({ early, late, hits, misses })), [
  { early: 1, late: 0, hits: 1, misses: 1 },
  { early: 0, late: 1, hits: 1, misses: 0 }
]);
assert.deepEqual(run.records.map(record => record.error_ms), [-30, 65, null]);
assert.deepEqual(run.records.map(record => record.time_ms), [100, 400, 700]);
assert.equal(run.timing_offset_ms, 0);
assert.deepEqual(Analysis.recommendedClip(100, 700), { start_ms: 0, end_ms: 700, position_ms: 100 });
assert.deepEqual(Analysis.recommendedClip(700, 700), { start_ms: 0, end_ms: 700, position_ms: 700 });
const practiceUrl = new URL(Analysis.practiceUrl(run, run.records[2]), 'http://127.0.0.1');
assert.equal(practiceUrl.searchParams.get('position'), '700');
assert.equal(practiceUrl.searchParams.get('clipStart'), '0');
assert.equal(practiceUrl.searchParams.get('clipEnd'), '700');
assert.equal(GhostRace.decodeChart(practiceUrl.hash), chartText);
assert.equal(Analysis.formatError(null), '无命中偏差');
console.log('逐键分析冒烟通过：提前、滞后、漏击、全谱时间及建议片段边界正确。');
