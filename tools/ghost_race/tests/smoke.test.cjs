const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const GhostRace = require('../app.js');

const root = path.resolve(__dirname, '../../..');
assert.equal(GhostRace.resolveLyricsSongId('playlist-song', '?song_id=page-song'), 'playlist-song', 'playlist lyrics use the active song id');
assert.equal(GhostRace.resolveLyricsSongId(undefined, '?song_id=page-song'), 'page-song', 'direct song playback keeps its URL song id');
const repeatedLine = [
  { time_ms: 1000, text: '第一句', line_id: 0 },
  { time_ms: 2000, text: '第一句', line_id: 0 },
  { time_ms: 3000, text: '第二句', line_id: 1 },
];
const repeatedLinePair = GhostRace.lyricsAtTime(repeatedLine, 1500);
assert.equal(repeatedLinePair.current.text, '第一句');
assert.equal(repeatedLinePair.next.text, '第二句', 'another timestamp from the same LRC source line is not shown as the next lyric');
const offsetPair = GhostRace.lyricsAtTime(repeatedLine, 1200, 200);
assert.equal(offsetPair.current.text, '第一句', 'lyrics offset shifts the lookup against audio time');
const demoLyrics = [
  { time_ms: 0, text: 'X', line_id: 0 },
  { time_ms: 4000, text: 'Y', line_id: 1 },
  { time_ms: 8000, text: 'X', line_id: 0 },
  { time_ms: 10000, text: 'Z', line_id: 2 },
  { time_ms: 14000, text: 'W', line_id: 3 },
];
assert.deepEqual(
  [2000, 6000, 12000].map(time => {
    const pair = GhostRace.lyricsAtTime(demoLyrics, time);
    return [pair.current.text, pair.next.text];
  }),
  [['X', 'Y'], ['Y', 'X'], ['Z', 'W']],
  'interleaved timestamps retain the demo lyric pairs at 02, 06, and 12 seconds',
);
const chartText = fs.readFileSync(path.join(root, 'tools/difficulty_arranger/fixtures/phrase-chart.osu'), 'utf8');
const replayText = fs.readFileSync(path.join(__dirname, '../fixtures/phrase-perfect.json'), 'utf8');
const chart = GhostRace.parseOsu(chartText);
const replay = GhostRace.parseReplay(replayText, chart.origin_ms);
assert.equal(GhostRace.decodeChart(`#osu=${GhostRace.encodeChart(chartText)}`), chartText, 'player handoff preserves the local chart text');

const chartId = GhostRace.chartIdentity(chart);
assert.equal(chartId, GhostRace.chartIdentity(GhostRace.parseOsu(chartText)), 'chart identity is stable when the same chart is parsed again');
const editedChart = { ...chart, objects: chart.objects.map(object => ({ ...object })) };
editedChart.objects[0].time_ms++;
assert.notEqual(GhostRace.chartIdentity(editedChart), chartId, 'changing one note changes chart identity');

assert.equal(chart.keys, 4);
assert.equal(chart.objects.length, 144);
assert.equal(chart.objects[0].time_ms, 0, 'chart notes use the first-note origin');
assert.equal(replay.keys, 4);
assert.equal(replay.events.length, 288);
assert.equal(replay.events[0].time_ms, 0, 'replay is normalized to the chart origin');

const offsetChart = GhostRace.parseOsu(`osu file format v14
[General]\nMode: 3
[Difficulty]\nCircleSize: 2
[HitObjects]\n64,192,1000,1,0`);
const offsetReplay = GhostRace.parseReplay(JSON.stringify({
  keys: 2,
  events: [
    { time_ms: 1000, column: 0, action: 'down' },
    { time_ms: 1001, column: 0, action: 'up' },
  ],
}), offsetChart.origin_ms);
assert.equal(offsetReplay.events[0].time_ms, 0, 'absolute replay times normalize against the first chart note');
assert.equal(GhostRace.align(offsetChart, offsetReplay).counts.great, 1);

const lateReplay = { events: [{ time_ms: 35, column: 0, action: 'down' }] };
const correctedLate = GhostRace.align(offsetChart, lateReplay, Infinity, 35);
assert.equal(correctedLate.notes[0].time_ms, 0, 'input correction leaves the chart note time unchanged');
assert.equal(correctedLate.notes[0].error_ms, 0, 'positive input offset subtracts lateness from the key event');
assert.equal(correctedLate.counts.great, 1, 'saved input correction changes the live judgment result');
const offsetCard = GhostRace.resultCard(offsetChart, lateReplay, GhostRace.makeTarget(offsetChart), 1, undefined, 35);
assert.equal(offsetCard.timing_offset_ms, 35, 'exported plays record the active input correction');
assert.equal(offsetCard.practice, true, 'exported practice results carry a separate practice marker');
assert.equal(offsetCard.player.mean_signed_error_ms, 0, 'exported play statistics use corrected input timing');

const scoringChart = {
  title: 'Scoring check', artist: '', difficulty: 'Normal', keys: 4, duration_ms: 4000,
  objects: [
    { time_ms: 1000, column: 0, is_hold: false },
    { time_ms: 2000, column: 1, is_hold: false },
    { time_ms: 3000, column: 2, is_hold: false },
    { time_ms: 4000, column: 3, is_hold: false },
  ],
};
const scoringCard = GhostRace.resultCard(scoringChart, [
  { time_ms: 1010, column: 0, action: 'down' },
  { time_ms: 2030, column: 1, action: 'down' },
  { time_ms: 3075, column: 2, action: 'down' },
], GhostRace.makeTarget(scoringChart), 1, '2026-12-10T12:30:00Z');
assert.deepEqual(scoringCard.player.counts, { great: 1, good: 1, ok: 1, miss: 1 });
assert.equal(scoringCard.player.score, 2000, 'deterministic judgments award 1000, 700, 300, and 0 points');
assert.equal(scoringCard.player.accuracy, 0.5, 'accuracy uses Great/Good/OK weights and counts misses');
assert.equal(scoringCard.player.combo, 3, 'a miss ends the preceding three-note combo');

const holdChart = { ...offsetChart, duration_ms: 1000, objects: [{ ...offsetChart.objects[0], raw_end_time_ms: 2000, end_time_ms: 1000, is_hold: true }] };
assert.equal(holdChart.objects[0].time_ms, 0, 'hold heads keep their normalized chart time');
assert.equal(holdChart.objects[0].end_time_ms, 1000, 'hold tails keep their normalized chart time');
const holdTarget = GhostRace.makeTarget(holdChart);
assert.equal(GhostRace.align(holdChart, holdTarget).counts.great, 1, 'a hold target judges both head and tail');
const correctedHold = { events: [
  { time_ms: 35, column: 0, action: 'down' },
  { time_ms: 1035, column: 0, action: 'up' },
] };
const holdWithOffset = GhostRace.align(holdChart, correctedHold, Infinity, 35);
assert.equal(holdWithOffset.notes[0].error_ms, 0, 'input calibration corrects the hold head without moving chart time');
assert.equal(holdWithOffset.notes[0].tail_error_ms, 0, 'input calibration corrects the hold tail on the same chart clock');
assert.equal(holdWithOffset.counts.great, 1);
const lateHoldTail = GhostRace.align(holdChart, { events: [
  { time_ms: -10, column: 0, action: 'down' },
  { time_ms: 1040, column: 0, action: 'up' },
] });
assert.equal(lateHoldTail.notes[0].error_ms, 40, 'hold ledger records the tail deviation that determined the actual judgment');
assert.equal(GhostRace.align(holdChart, { events: [{ time_ms: 0, column: 0, action: 'down' }] }).counts.miss, 1, 'a hold without a release is not credited as complete');
assert.equal(GhostRace.align(holdChart, { events: [
  { time_ms: 0, column: 0, action: 'down' },
  { time_ms: 700, column: 0, action: 'up' },
] }).counts.miss, 1, 'an early hold release misses the tail');

const shortChartText = fs.readFileSync(path.join(root, 'tools/section_practice/fixtures/loop-study.osu'), 'utf8');
const shortChart = GhostRace.parseOsu(shortChartText);
const firstNote = shortChart.objects[0];
const shortChartTrial = { events: [{ time_ms: firstNote.time_ms + 35, column: firstNote.column, action: 'down' }] };
assert.equal(GhostRace.align(shortChart, shortChartTrial).notes[0].error_ms, 35, 'original CC0 short-chart input retains its uncorrected error');
assert.equal(GhostRace.align(shortChart, shortChartTrial, Infinity, 35).notes[0].error_ms, 0, 'saved input correction centers a trial hit on the original CC0 short chart');
assert.equal(shortChart.objects[0].time_ms, firstNote.time_ms, 'trial correction leaves original short-chart note timing unchanged');

const mfr = GhostRace.parseReplay('MFR1\nkeys=4\n0,0,down\n1,0,up', chart.origin_ms);
assert.equal(mfr.events.length, 2, 'local MFR1 replay files import');

const target = GhostRace.makeTarget(chart);
const perfect = GhostRace.align(chart, replay);
const generated = GhostRace.align(chart, target);
for (const result of [perfect, generated]) {
  assert.equal(result.notes.length, chart.objects.length);
  assert.equal(result.counts.great, chart.objects.length);
  assert.equal(result.counts.miss, 0);
  assert.ok(result.histogram.length > 0, 'timing distribution is available');
  assert.ok(result.sections.length >= 2, 'chart is compared by section');
}

const shiftedReplay = {
  ...replay,
  events: replay.events.map((event) => ({ ...event, time_ms: event.time_ms + 12 })),
};
const shifted = GhostRace.align(chart, shiftedReplay);
assert.equal(shifted.notes[0].error_ms, 12, 'timing errors stay in normalized chart milliseconds');
assert.equal(shifted.counts.great, chart.objects.length);

const card = GhostRace.resultCard(chart, shiftedReplay.events, replay.events, 1.25);
assert.equal(card.rate, 1.25, 'rate is recorded in the result card');
assert.ok(card.sections.length >= 2);
assert.doesNotThrow(() => JSON.stringify(card), 'result cards are JSON-exportable');
console.log(`ghost race smoke: ${chart.objects.length} notes, ${replay.events.length} replay events, rate ${card.rate}x`);
