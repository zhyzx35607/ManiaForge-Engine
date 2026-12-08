(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  if (root) root.PracticeSpeedClock = api;
})(typeof globalThis !== 'undefined' ? globalThis : this, function () {
  'use strict';

  // Chart time stays in the chart's original milliseconds. Re-anchor these
  // functions after pause, resume, a loop, or a rate change.
  function chartMsAtWallTime(wallTimeMs, anchorWallTimeMs, anchorChartMs, rate) {
    return anchorChartMs + (wallTimeMs - anchorWallTimeMs) * rate;
  }

  function wallTimeAtChartMs(chartTimeMs, anchorWallTimeMs, anchorChartMs, rate) {
    return anchorWallTimeMs + (chartTimeMs - anchorChartMs) / rate;
  }

  // HTMLMediaElement.currentTime is already in media seconds at the selected
  // playbackRate, so this mapping must not apply the rate a second time.
  function chartMsAtAudioTime(audioTimeSeconds, anchorAudioSeconds, anchorChartMs) {
    return anchorChartMs + (audioTimeSeconds - anchorAudioSeconds) * 1000;
  }

  function audioTimeAtChartMs(chartTimeMs, anchorAudioSeconds, anchorChartMs) {
    return anchorAudioSeconds + (chartTimeMs - anchorChartMs) / 1000;
  }

  return {
    chartMsAtWallTime,
    wallTimeAtChartMs,
    chartMsAtAudioTime,
    audioTimeAtChartMs
  };
});
