(function (root) {
  const time = {
    audioToChartMs(audioMs, offsetMs = 0) { return Number(audioMs) + Number(offsetMs); },
    chartToAudioMs(chartMs, offsetMs = 0) { return Number(chartMs) - Number(offsetMs); }
  };
  root.PracticeViewerTime = time;
  if (typeof module === 'object' && module.exports) module.exports = time;
})(typeof globalThis !== 'undefined' ? globalThis : this);

(function (root) {
  'use strict';
  if (!root.document) return;

  const $ = (selector) => root.document.querySelector(selector);
  const audio = $('#audio');
  const canvas = $('#stage');
  const context = canvas.getContext('2d');
  const controls = {
    play: $('#play'), seek: $('#seek'), rate: $('#rate'), offset: $('#offset'),
    setA: $('#set-a'), setB: $('#set-b'), loop: $('#loop')
  };
  const colors = ['#72a9ff', '#b99dff', '#74dfcf', '#ffbd7c', '#f28fbd', '#91d879', '#76d5f2'];
  let chart = null;
  let audioDurationMs = 0;
  let loopA = null;
  let loopB = null;
  let raf = 0;

  function formatTime(ms) {
    const safe = Math.max(0, Number(ms) || 0);
    const minutes = Math.floor(safe / 60000);
    const seconds = Math.floor(safe / 1000) % 60;
    const millis = Math.floor(safe % 1000).toString().padStart(3, '0');
    return `${minutes}:${String(seconds).padStart(2, '0')}.${millis}`;
  }

  function chartTime() {
    return root.PracticeViewerTime.audioToChartMs(audio.currentTime * 1000, Number(controls.offset.value));
  }

  function setStatus(message, isError = false) {
    const status = $('#status');
    status.textContent = message;
    status.classList.toggle('error', isError);
  }

  function durationMs() {
    return Math.max(audioDurationMs, Number(chart?.duration_ms) || 0, 1);
  }

  function refreshDuration() {
    if (Number.isFinite(audio.duration)) audioDurationMs = audio.duration * 1000;
    const max = Math.ceil(durationMs());
    controls.seek.max = String(max);
    $('#duration').textContent = formatTime(max);
  }

  function draw() {
    if (!chart) return;
    const rect = canvas.getBoundingClientRect();
    const pixelRatio = root.devicePixelRatio || 1;
    const width = Math.max(1, Math.round(rect.width * pixelRatio));
    const height = Math.max(1, Math.round(rect.height * pixelRatio));
    if (canvas.width !== width || canvas.height !== height) {
      canvas.width = width;
      canvas.height = height;
    }
    context.setTransform(pixelRatio, 0, 0, pixelRatio, 0, 0);
    const w = rect.width;
    const h = rect.height;
    context.clearRect(0, 0, w, h);
    context.fillStyle = '#0b111c';
    context.fillRect(0, 0, w, h);

    const left = 26;
    const right = 62;
    const laneWidth = (w - left - right) / chart.keys;
    const hitY = h - 48;
    const approachMs = 2500;
    const pixelsPerMs = (hitY - 27) / approachMs;
    const now = chartTime();
    const loopStart = loopA === null ? null : loopA;
    const loopEnd = loopB === null ? null : loopB;

    context.fillStyle = '#e9f0fb';
    context.font = '700 10px system-ui, sans-serif';
    context.textAlign = 'center';
    context.textBaseline = 'middle';
    for (let lane = 0; lane < chart.keys; lane++) {
      const x = left + lane * laneWidth;
      context.fillStyle = lane % 2 ? '#101827' : '#0e1522';
      context.fillRect(x, 0, laneWidth, h);
      context.fillStyle = '#8493aa';
      context.fillText(String(lane + 1), x + laneWidth / 2, 16);
      context.strokeStyle = '#344157';
      context.lineWidth = 1;
      context.beginPath();
      context.moveTo(x + .5, 0);
      context.lineTo(x + .5, h);
      context.stroke();
    }
    context.strokeStyle = '#344157';
    context.beginPath();
    context.moveTo(left + chart.keys * laneWidth + .5, 0);
    context.lineTo(left + chart.keys * laneWidth + .5, h);
    context.stroke();

    if (loopStart !== null) drawLoopMarker(loopStart, 'A', '#78e3b2', now, left, chart.keys * laneWidth, hitY, pixelsPerMs);
    if (loopEnd !== null) drawLoopMarker(loopEnd, 'B', '#ffbd7c', now, left, chart.keys * laneWidth, hitY, pixelsPerMs);

    for (const note of chart.objects) {
      if (note.end_time_ms < now - 100 || note.time_ms > now + approachMs) continue;
      const laneX = left + note.column * laneWidth;
      const color = colors[note.column % colors.length];
      const noteHeadY = hitY - (note.time_ms - now) * pixelsPerMs;
      const noteEndY = hitY - (note.end_time_ms - now) * pixelsPerMs;
      const centerX = laneX + laneWidth / 2;
      const noteWidth = Math.max(9, laneWidth * .56);
      const headHeight = 11;

      if (note.is_hold) {
        const top = Math.max(20, Math.min(noteHeadY, noteEndY));
        const bottom = Math.min(hitY + 5, Math.max(noteHeadY, noteEndY));
        if (bottom >= 20 && top <= hitY + 5) {
          context.globalAlpha = .7;
          roundedRect(context, centerX - noteWidth * .38, top + 4, noteWidth * .76, Math.max(4, bottom - top - 1), 5, color);
          context.globalAlpha = 1;
        }
      }
      if (noteHeadY >= 19 && noteHeadY <= hitY + 6) {
        roundedRect(context, centerX - noteWidth / 2, noteHeadY - headHeight / 2, noteWidth, headHeight, 5, color);
        if (noteHeadY < hitY - 21) {
          context.fillStyle = '#eaf2ff';
          context.font = '10px ui-monospace, monospace';
          context.textAlign = 'left';
          context.textBaseline = 'middle';
          context.fillText(formatTime(note.time_ms), left + chart.keys * laneWidth + 8, noteHeadY);
        }
      }
    }

    context.fillStyle = '#d8e5f4';
    context.font = '800 9px system-ui, sans-serif';
    context.textAlign = 'left';
    context.textBaseline = 'middle';
    context.fillText('HIT', 4, hitY);
    context.strokeStyle = '#71e0e2';
    context.lineWidth = 2;
    context.shadowColor = '#71e0e2aa';
    context.shadowBlur = 7;
    context.beginPath();
    context.moveTo(left, hitY + .5);
    context.lineTo(left + chart.keys * laneWidth, hitY + .5);
    context.stroke();
    context.shadowBlur = 0;
    context.fillStyle = '#71e0e2';
    context.beginPath();
    context.moveTo(left - 1, hitY - 5);
    context.lineTo(left + 5, hitY);
    context.lineTo(left - 1, hitY + 5);
    context.closePath();
    context.fill();
  }

  function drawLoopMarker(time, label, color, now, left, lanesWidth, hitY, pixelsPerMs) {
    const y = hitY - (time - now) * pixelsPerMs;
    if (y < 20 || y > hitY + 8) return;
    context.strokeStyle = color;
    context.globalAlpha = .48;
    context.setLineDash([4, 4]);
    context.beginPath();
    context.moveTo(left, y);
    context.lineTo(left + lanesWidth, y);
    context.stroke();
    context.setLineDash([]);
    context.globalAlpha = 1;
    context.fillStyle = color;
    context.font = '700 9px system-ui, sans-serif';
    context.textAlign = 'left';
    context.textBaseline = 'bottom';
    context.fillText(label, left + 5, y - 3);
  }

  function roundedRect(ctx, x, y, width, height, radius, color) {
    const r = Math.min(radius, width / 2, height / 2);
    ctx.fillStyle = color;
    ctx.beginPath();
    ctx.roundRect(x, y, width, height, r);
    ctx.fill();
  }

  function updateLoopUI() {
    $('#point-a').textContent = `A ${loopA === null ? '—' : formatTime(loopA)}`;
    $('#point-b').textContent = `B ${loopB === null ? '—' : formatTime(loopB)}`;
    const valid = loopA !== null && loopB !== null && loopB > loopA;
    controls.loop.disabled = !valid;
    if (!valid && controls.loop.getAttribute('aria-pressed') === 'true') {
      controls.loop.setAttribute('aria-pressed', 'false');
      controls.loop.textContent = 'Loop off';
    }
  }

  function setPlayState(isPlaying) {
    controls.play.textContent = isPlaying ? 'Pause' : 'Play';
    controls.play.setAttribute('aria-label', isPlaying ? 'Pause' : 'Play');
  }

  function seekChartTime(timeMs) {
    const target = Math.max(0, Math.min(durationMs(), Number(timeMs) || 0));
    const offset = Number(controls.offset.value);
    audio.currentTime = Math.max(0, root.PracticeViewerTime.chartToAudioMs(target, offset) / 1000);
    controls.seek.value = String(target);
    updateView();
  }

  function updateView() {
    if (!chart) return;
    refreshDuration();
    let now = chartTime();
    const max = durationMs();
    if (controls.loop.getAttribute('aria-pressed') === 'true' && loopA !== null && loopB !== null && now >= loopB) {
      audio.currentTime = Math.max(0, root.PracticeViewerTime.chartToAudioMs(loopA, Number(controls.offset.value)) / 1000);
      now = chartTime();
    }
    const shown = Math.max(0, Math.min(max, now));
    $('#clock').textContent = formatTime(shown);
    if (!controls.seek.matches(':active')) controls.seek.value = String(shown);
    draw();
  }

  function tick() {
    if (!chart) return;
    updateView();
    raf = root.requestAnimationFrame(tick);
  }

  async function load() {
    try {
      const response = await root.fetch('/api/chart');
      if (!response.ok) throw new Error(`Player data request failed (${response.status}).`);
      const data = await response.json();
      chart = data.chart;
      if (!chart || ![4, 7].includes(chart.keys) || !Array.isArray(chart.objects)) throw new Error('The local server returned an unsupported Mania chart.');
      audio.src = data.audio_url || '/audio';
      audio.load();
      $('#song-title').textContent = chart.title || 'Untitled Mania chart';
      const byline = [chart.artist, chart.creator && `mapped by ${chart.creator}`, chart.difficulty].filter(Boolean).join(' · ');
      $('#chart-meta').textContent = byline || 'Local osu!mania chart';
      $('#key-count').textContent = `${chart.keys} keys`;
      if (data.audio_name) audio.setAttribute('aria-label', `Audio: ${data.audio_name}`);
      for (const control of Object.values(controls)) control.disabled = false;
      refreshDuration();
      setStatus(data.audio_name ? `Ready · ${data.audio_name}` : 'Ready to preview.');
      updateLoopUI();
      if (raf) root.cancelAnimationFrame(raf);
      tick();
    } catch (error) {
      setStatus(error.message || 'Could not load the local chart.', true);
      $('#chart-meta').textContent = 'Check the chart and audio paths passed to the launcher.';
    }
  }

  controls.play.addEventListener('click', async () => {
    if (audio.paused) {
      try {
        await audio.play();
        setStatus('Playing locally.');
      } catch (error) {
        setStatus(`Playback could not start: ${error.message}`, true);
      }
    } else {
      audio.pause();
    }
  });
  audio.addEventListener('play', () => setPlayState(true));
  audio.addEventListener('pause', () => setPlayState(false));
  audio.addEventListener('ended', () => setStatus('Playback finished. Seek or set a new loop to practice again.'));
  audio.addEventListener('loadedmetadata', refreshDuration);
  audio.addEventListener('error', () => setStatus('The audio file could not be decoded by this browser.', true));
  controls.seek.addEventListener('input', () => seekChartTime(Number(controls.seek.value)));
  controls.rate.addEventListener('input', () => {
    audio.playbackRate = Number(controls.rate.value);
    $('#rate-value').textContent = `${audio.playbackRate.toFixed(2)}×`;
  });
  controls.offset.addEventListener('input', () => {
    $('#offset-value').textContent = `${Number(controls.offset.value)} ms`;
    updateView();
  });
  controls.setA.addEventListener('click', () => {
    loopA = Math.max(0, chartTime());
    if (loopB !== null && loopB <= loopA) loopB = null;
    updateLoopUI();
    setStatus(`Loop start A set to ${formatTime(loopA)}.`);
  });
  controls.setB.addEventListener('click', () => {
    loopB = Math.max(0, chartTime());
    updateLoopUI();
    if (loopA !== null && loopB <= loopA) setStatus('B must be after A. Seek later or move A first.', true);
    else setStatus(`Loop end B set to ${formatTime(loopB)}.`);
  });
  controls.loop.addEventListener('click', () => {
    const enabled = controls.loop.getAttribute('aria-pressed') !== 'true';
    controls.loop.setAttribute('aria-pressed', String(enabled));
    controls.loop.textContent = enabled ? 'Loop on' : 'Loop off';
    if (enabled && loopA !== null && loopB !== null && chartTime() >= loopB) seekChartTime(loopA);
    setStatus(enabled ? `Repeating ${formatTime(loopA)} to ${formatTime(loopB)}.` : 'A/B loop disabled.');
  });
  root.addEventListener('resize', draw);
  root.document.addEventListener('visibilitychange', () => { if (!root.document.hidden) draw(); });
  load();
})(typeof globalThis !== 'undefined' ? globalThis : window);
