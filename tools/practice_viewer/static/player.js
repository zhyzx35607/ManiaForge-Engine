(() => {
  const canvas = document.getElementById('chart-canvas');
  const context = canvas.getContext('2d');
  const audio = document.getElementById('audio');
  const playButton = document.getElementById('play-toggle');
  const seek = document.getElementById('seek');
  const speed = document.getElementById('speed');
  const offset = document.getElementById('offset');
  const message = document.getElementById('chart-message');
  const loopMessage = document.getElementById('loop-message');
  const playheadTime = document.getElementById('playhead-time');
  const durationTime = document.getElementById('duration-time');
  const loop = { a: null, b: null };
  let chart = null;
  let durationMs = 0;
  let audioOffsetMs = 0;
  let scrubTimeMs = null;
  let lastWidth = 0;
  let lastHeight = 0;

  const laneColors = ['#5de0d0', '#69b8ff', '#b6a1ff', '#ff9b75', '#ed82bd', '#84d995', '#f1c66d'];

  function formatTime(milliseconds) {
    const sign = milliseconds < 0 ? '−' : '';
    const value = Math.abs(milliseconds);
    const minutes = Math.floor(value / 60000);
    const seconds = Math.floor((value % 60000) / 1000);
    const fraction = Math.floor(value % 1000).toString().padStart(3, '0');
    return `${sign}${String(minutes).padStart(2, '0')}:${String(seconds).padStart(2, '0')}.${fraction}`;
  }

  function actualChartTime() {
    return audio.currentTime * 1000 - audioOffsetMs;
  }

  function displayChartTime() {
    return scrubTimeMs === null ? actualChartTime() : scrubTimeMs;
  }

  function mediaTimeForChart(chartMs) {
    return Math.max(0, (chartMs + audioOffsetMs) / 1000);
  }

  function seekToChart(chartMs) {
    audio.currentTime = mediaTimeForChart(chartMs);
  }

  function updateDurationFromAudio() {
    if (!Number.isFinite(audio.duration)) return;
    durationMs = Math.max(0, audio.duration * 1000 - audioOffsetMs);
    seek.max = String(Math.max(1, durationMs));
    durationTime.textContent = formatTime(durationMs);
  }

  function updatePlayState() {
    const playing = !audio.paused && !audio.ended;
    document.getElementById('play-icon').textContent = playing ? 'Ⅱ' : '▶';
    document.getElementById('play-label').textContent = playing ? 'Pause' : 'Play';
    const state = document.getElementById('play-state');
    state.classList.toggle('playing', playing);
    state.lastChild.textContent = playing ? 'PLAYING' : 'PAUSED';
  }

  function updateLoopControls() {
    document.getElementById('point-a').textContent = loop.a === null ? 'Not set' : formatTime(loop.a);
    document.getElementById('point-b').textContent = loop.b === null ? 'Not set' : formatTime(loop.b);
    const valid = loop.a !== null && loop.b !== null && loop.b > loop.a;
    loopMessage.classList.toggle('active', valid);
    loopMessage.classList.toggle('invalid', loop.a !== null && loop.b !== null && !valid);
    if (valid) {
      loopMessage.textContent = `Repeating ${formatTime(loop.a)} to ${formatTime(loop.b)}.`;
    } else if (loop.a !== null && loop.b !== null) {
      loopMessage.textContent = 'B must be after A. Set either point again to update the loop.';
    } else {
      loopMessage.textContent = 'Set A and B while playing or seeking.';
    }
  }

  function updateTimeline() {
    if (!chart) return;
    if (!audio.paused && loop.a !== null && loop.b !== null && loop.b > loop.a && actualChartTime() >= loop.b) {
      seekToChart(loop.a);
    }
    const current = displayChartTime();
    playheadTime.textContent = formatTime(current);
    durationTime.textContent = formatTime(durationMs);
    if (scrubTimeMs === null) {
      seek.value = String(Math.max(0, Math.min(durationMs, actualChartTime())));
    }
    drawChart(current);
  }

  function resizeCanvas() {
    const bounds = canvas.getBoundingClientRect();
    const ratio = window.devicePixelRatio || 1;
    const width = Math.round(bounds.width * ratio);
    const height = Math.round(bounds.height * ratio);
    if (width === canvas.width && height === canvas.height) return;
    canvas.width = width;
    canvas.height = height;
    context.setTransform(ratio, 0, 0, ratio, 0, 0);
    lastWidth = bounds.width;
    lastHeight = bounds.height;
  }

  function roundedRect(ctx, x, y, width, height, radius) {
    const r = Math.min(radius, width / 2, height / 2);
    ctx.beginPath();
    ctx.moveTo(x + r, y);
    ctx.arcTo(x + width, y, x + width, y + height, r);
    ctx.arcTo(x + width, y + height, x, y + height, r);
    ctx.arcTo(x, y + height, x, y, r);
    ctx.arcTo(x, y, x + width, y, r);
    ctx.closePath();
  }

  function drawChart(currentMs) {
    resizeCanvas();
    const width = lastWidth;
    const height = lastHeight;
    if (!width || !height) return;

    context.clearRect(0, 0, width, height);
    context.fillStyle = '#0b121a';
    context.fillRect(0, 0, width, height);
    if (!chart) return;

    const columns = chart.key_count;
    const gutter = 48;
    const rightPadding = 12;
    const laneWidth = (width - gutter - rightPadding) / columns;
    const laneStart = gutter;
    const laneEnd = width - rightPadding;
    const hitY = height * 0.79;
    const pixelsPerMs = Math.max(0.105, (hitY - 12) / 2850);
    const yAt = (eventMs) => hitY - (eventMs - currentMs) * pixelsPerMs;

    context.fillStyle = '#0e1721';
    context.fillRect(laneStart, 0, laneEnd - laneStart, height);
    for (let column = 0; column < columns; column += 1) {
      const x = laneStart + column * laneWidth;
      if (column % 2 === 1) {
        context.fillStyle = 'rgba(177, 203, 220, 0.018)';
        context.fillRect(x, 0, laneWidth, height);
      }
      context.strokeStyle = 'rgba(154, 180, 200, 0.12)';
      context.lineWidth = 1;
      context.beginPath();
      context.moveTo(Math.round(x) + 0.5, 0);
      context.lineTo(Math.round(x) + 0.5, height);
      context.stroke();
      context.fillStyle = '#64798b';
      context.font = '10px Inter, sans-serif';
      context.textAlign = 'center';
      context.fillText(String(column + 1), x + laneWidth / 2, height - 10);
    }
    context.strokeStyle = 'rgba(154, 180, 200, 0.12)';
    context.beginPath();
    context.moveTo(Math.round(laneEnd) + 0.5, 0);
    context.lineTo(Math.round(laneEnd) + 0.5, height);
    context.stroke();

    const firstGrid = Math.floor((currentMs - 800) / 500) * 500;
    for (let mark = firstGrid; mark <= currentMs + 3000; mark += 500) {
      const y = yAt(mark);
      if (y < 0 || y > height) continue;
      const major = mark % 1000 === 0;
      context.strokeStyle = major ? 'rgba(136, 166, 187, 0.17)' : 'rgba(136, 166, 187, 0.075)';
      context.setLineDash(major ? [] : [2, 5]);
      context.beginPath();
      context.moveTo(laneStart, Math.round(y) + 0.5);
      context.lineTo(laneEnd, Math.round(y) + 0.5);
      context.stroke();
      context.setLineDash([]);
      if (major) {
        context.fillStyle = '#718598';
        context.font = '9px Inter, sans-serif';
        context.textAlign = 'right';
        context.fillText(formatTime(mark).slice(0, 8), gutter - 7, y + 3);
      }
    }

    const visibleStart = currentMs - 850;
    const visibleEnd = currentMs + 3100;
    for (const note of chart.notes) {
      const start = Number(note.start_ms);
      const end = Number(note.end_ms);
      if (start < visibleStart && (!(end > start) || end < visibleStart)) continue;
      if (start > visibleEnd) continue;
      const column = Number(note.column);
      if (!Number.isInteger(column) || column < 0 || column >= columns) continue;
      const x = laneStart + column * laneWidth + Math.max(3, laneWidth * 0.13);
      const noteWidth = Math.max(5, laneWidth - Math.max(6, laneWidth * 0.26));
      const color = laneColors[column % laneColors.length];
      const startY = yAt(start);
      if (end > start) {
        const endY = yAt(end);
        const top = Math.min(startY, endY);
        const noteHeight = Math.max(7, Math.abs(endY - startY));
        context.fillStyle = `${color}35`;
        context.strokeStyle = `${color}bb`;
        context.lineWidth = 1;
        roundedRect(context, x, top, noteWidth, noteHeight, Math.min(5, noteWidth / 3));
        context.fill();
        context.stroke();
        context.fillStyle = color;
        roundedRect(context, x, startY - 3, noteWidth, 7, 3);
        context.fill();
      } else {
        const noteHeight = 9;
        context.fillStyle = color;
        context.shadowColor = `${color}88`;
        context.shadowBlur = 9;
        roundedRect(context, x, startY - noteHeight / 2, noteWidth, noteHeight, 4);
        context.fill();
        context.shadowBlur = 0;
      }
    }

    if (loop.a !== null && loop.b !== null && loop.b > loop.a) {
      const top = yAt(loop.b);
      const bottom = yAt(loop.a);
      context.fillStyle = 'rgba(93, 224, 208, 0.055)';
      context.fillRect(laneStart, top, laneEnd - laneStart, bottom - top);
      for (const [time, color] of [[loop.a, '#5de0d0'], [loop.b, '#ff7d73']]) {
        const y = yAt(time);
        context.strokeStyle = color;
        context.lineWidth = 1.5;
        context.beginPath();
        context.moveTo(laneStart, y);
        context.lineTo(laneEnd, y);
        context.stroke();
      }
    }

    context.fillStyle = 'rgba(93, 224, 208, 0.11)';
    context.fillRect(laneStart, hitY - 6, laneEnd - laneStart, 12);
    context.strokeStyle = '#5de0d0';
    context.lineWidth = 1.5;
    context.beginPath();
    context.moveTo(laneStart, Math.round(hitY) + 0.5);
    context.lineTo(laneEnd, Math.round(hitY) + 0.5);
    context.stroke();
    context.fillStyle = '#5de0d0';
    context.beginPath();
    context.moveTo(laneStart - 1, hitY - 5);
    context.lineTo(laneStart + 6, hitY);
    context.lineTo(laneStart - 1, hitY + 5);
    context.fill();
  }

  async function loadChart() {
    try {
      const response = await fetch(window.CHART_URL || '/chart.json');
      if (!response.ok) throw new Error(`Chart request failed (${response.status}).`);
      const data = await response.json();
      if (![4, 7].includes(Number(data.key_count)) || !Array.isArray(data.notes)) {
        throw new Error('This player supports 4-key and 7-key osu!mania charts.');
      }
      chart = {
        ...data,
        key_count: Number(data.key_count),
        notes: data.notes.map((note) => ({
          column: Number(note.column),
          start_ms: Number(note.start_ms),
          end_ms: Number(note.end_ms ?? note.start_ms),
        })),
      };
      durationMs = Math.max(0, Number(data.duration_ms) || 0);
      audioOffsetMs = Number(data.audio_offset_ms) || 0;
      offset.min = String(Math.floor((audioOffsetMs - 500) / 5) * 5);
      offset.max = String(Math.ceil((audioOffsetMs + 500) / 5) * 5);
      offset.value = String(audioOffsetMs);
      document.getElementById('offset-value').textContent = `${audioOffsetMs} ms`;
      document.getElementById('song-title').textContent = data.title || 'Mania Practice';
      document.getElementById('chart-meta').textContent = `${chart.key_count}K  ·  ${chart.notes.length} notes`;
      durationTime.textContent = formatTime(durationMs);
      seek.max = String(Math.max(1, durationMs));
      seek.disabled = false;
      speed.disabled = false;
      offset.disabled = false;
      playButton.disabled = false;
      document.getElementById('set-a').disabled = false;
      document.getElementById('set-b').disabled = false;
      document.getElementById('clear-loop').disabled = false;
      audio.src = window.AUDIO_URL || '/audio';
      message.classList.add('hidden');
      updateTimeline();
    } catch (error) {
      message.textContent = error.message || 'Unable to load chart.';
      document.getElementById('chart-meta').textContent = 'Chart unavailable';
    }
  }

  playButton.addEventListener('click', () => {
    if (audio.paused) {
      audio.play().catch((error) => {
        message.classList.remove('hidden');
        message.textContent = error.message || 'Audio could not be played.';
      });
    } else {
      audio.pause();
    }
  });

  seek.addEventListener('input', () => {
    scrubTimeMs = Number(seek.value);
    seekToChart(scrubTimeMs);
    updateTimeline();
  });
  seek.addEventListener('change', () => {
    scrubTimeMs = null;
    updateTimeline();
  });

  speed.addEventListener('change', () => {
    audio.playbackRate = Number(speed.value);
  });

  offset.addEventListener('input', () => {
    audioOffsetMs = Number(offset.value);
    document.getElementById('offset-value').textContent = `${audioOffsetMs} ms`;
    updateDurationFromAudio();
    updateTimeline();
  });

  document.getElementById('set-a').addEventListener('click', () => {
    loop.a = Math.max(0, Math.min(durationMs, actualChartTime()));
    updateLoopControls();
    updateTimeline();
  });
  document.getElementById('set-b').addEventListener('click', () => {
    loop.b = Math.max(0, Math.min(durationMs, actualChartTime()));
    updateLoopControls();
    updateTimeline();
  });
  document.getElementById('clear-loop').addEventListener('click', () => {
    loop.a = null;
    loop.b = null;
    updateLoopControls();
    updateTimeline();
  });

  audio.addEventListener('timeupdate', updateTimeline);
  audio.addEventListener('loadedmetadata', () => {
    updateDurationFromAudio();
    updateTimeline();
  });
  audio.addEventListener('play', updatePlayState);
  audio.addEventListener('pause', updatePlayState);
  audio.addEventListener('ended', updatePlayState);
  audio.addEventListener('error', () => {
    message.classList.remove('hidden');
    message.textContent = 'Audio could not be loaded. Check the audio file path and format.';
  });
  window.addEventListener('resize', () => {
    drawChart(displayChartTime());
  });
  window.addEventListener('keydown', (event) => {
    const target = event.target;
    const typing = target instanceof HTMLInputElement || target instanceof HTMLSelectElement || target instanceof HTMLButtonElement;
    if (event.code === 'Space' && !typing) {
      event.preventDefault();
      playButton.click();
    }
  });

  updateLoopControls();
  updatePlayState();
  loadChart();
  window.setInterval(updateTimeline, 50);
})();
