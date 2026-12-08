const assert = require('node:assert/strict');
const clock = require('./clock.js');

for (const rate of [0.5, 0.75, 0.9, 1]) {
  const chartMs = clock.chartMsAtWallTime(1250, 1000, 4000, rate);
  assert.equal(chartMs, 4000 + 250 * rate, `${rate}x scales elapsed wall time into chart time`);
  assert.equal(clock.wallTimeAtChartMs(chartMs, 1000, 4000, rate), 1250, `${rate}x converts chart time back to wall time`);
}

const chartAtAudio = clock.chartMsAtAudioTime(12.25, 10, 5000);
assert.equal(chartAtAudio, 7250, 'audio currentTime maps directly to original chart milliseconds');
assert.equal(clock.audioTimeAtChartMs(chartAtAudio, 10, 5000), 12.25, 'audio and chart positions round-trip');

const chartOriginMs = 4200;
const audioAnchorSeconds = clock.audioTimeAtChartMs(0, chartOriginMs / 1000, 0);
const audioAtSeekSeconds = clock.audioTimeAtChartMs(6000, audioAnchorSeconds, 0);
assert.equal(audioAnchorSeconds, 4.2, 'chart time zero starts at the chart origin on the audio timeline');
assert.equal(audioAtSeekSeconds, 10.2, 'a seek keeps the chart origin on the audio timeline');
assert.ok(Math.abs(clock.chartMsAtAudioTime(audioAtSeekSeconds, audioAnchorSeconds, 0) - 6000) < 1e-9, 'a nonzero-origin media seek maps back to the selected chart position');

const resumedChartMs = clock.chartMsAtWallTime(9200, 9000, 7250, 0.5);
assert.equal(resumedChartMs, 7350, 'a new pair of anchors resumes from the paused chart position');
assert.equal(clock.wallTimeAtChartMs(7350, 9000, 7250, 0.5), 9200, 're-anchored mapping remains invertible');

console.log('practice speed clock: rate scaling, media mapping, and re-anchoring passed');
