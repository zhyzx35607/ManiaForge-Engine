const assert = require('node:assert/strict');
const { audioToChartMs, chartToAudioMs } = require('../app.js');

assert.equal(audioToChartMs(2500, 120), 2620);
assert.equal(chartToAudioMs(2620, 120), 2500);
assert.equal(chartToAudioMs(2500, -80), 2580);
