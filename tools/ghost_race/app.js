(function (root, factory) {
  const api = factory(root);
  if (typeof module === 'object' && module.exports) module.exports = api;
  if (root) root.GhostRace = api;
  if (root && root.document) api.mount(root.document);
})(typeof globalThis !== 'undefined' ? globalThis : this, function (root) {
  'use strict';
  const HIT_WINDOW = 120;
  const GREAT = 22;
  const GOOD = 50;
  const APPROACH_MS = 1900;
  const SECTION_COUNT = 4;
  const KEY_LABELS = ['S', 'D', 'K', 'L', 'A', 'F', 'J', ';', 'Q', 'W', 'E', 'R', 'U', 'I', 'O', 'P', 'Z', 'X'];

  function parseOsu(text) {
    const lines = String(text).replace(/^\uFEFF/, '').split(/\r?\n/);
    let section = '';
    let mode = 0;
    let keys = 4;
    const metadata = { title: '', artist: '', creator: '', version: '' };
    const objects = [];
    for (const raw of lines) {
      const line = raw.trim();
      if (!line || line.startsWith('//')) continue;
      const match = line.match(/^\[([^\]]+)\]$/);
      if (match) { section = match[1]; continue; }
      if (section === 'General' && /^Mode\s*:/i.test(line)) mode = Number(line.split(':')[1].trim());
      if (section === 'Difficulty' && /^CircleSize\s*:/i.test(line)) keys = Number(line.split(':')[1].trim());
      if (section === 'Metadata') {
        const parts = line.split(':');
        const key = parts.shift().trim().toLowerCase();
        if (key in metadata) metadata[key] = parts.join(':').trim();
      }
      if (section !== 'HitObjects') continue;
      const parts = line.split(',');
      if (parts.length < 5) continue;
      const x = Number(parts[0]);
      const rawTime = Number(parts[2]);
      const type = Number(parts[3]);
      if (!Number.isFinite(x) || !Number.isFinite(rawTime) || !Number.isFinite(type)) continue;
      const column = Math.max(0, Math.min(keys - 1, Math.floor(x * keys / 512)));
      const isHold = (type & 128) !== 0;
      let endTime = rawTime;
      if (isHold && parts[5]) {
        const holdEnd = Number(parts[5].split(':')[0]);
        if (Number.isFinite(holdEnd)) endTime = Math.max(rawTime, holdEnd);
      }
      objects.push({ raw_time_ms: Math.round(rawTime), raw_end_time_ms: Math.round(endTime), time_ms: Math.round(rawTime), end_time_ms: Math.round(endTime), column, is_hold: isHold });
    }
    if (mode !== 3) throw new Error('This chart is not osu!mania (Mode: 3).');
    if (!Number.isInteger(keys) || keys < 1 || keys > 18) throw new Error('Chart key count must be between 1 and 18.');
    if (!objects.length) throw new Error('Chart has no readable Mania notes.');
    objects.sort((a, b) => a.raw_time_ms - b.raw_time_ms || a.column - b.column);
    const origin = objects[0].raw_time_ms;
    for (const object of objects) {
      object.time_ms -= origin;
      object.end_time_ms -= origin;
    }
    return {
      keys,
      title: metadata.title || 'Untitled Mania chart',
      artist: metadata.artist,
      creator: metadata.creator,
      difficulty: metadata.version || 'Mania',
      origin_ms: origin,
      duration_ms: Math.max(...objects.map(object => object.end_time_ms)),
      objects
    };
  }

  function encodeChart(text) {
    const bytes = new TextEncoder().encode(text);
    let binary = '';
    for (let offset = 0; offset < bytes.length; offset += 0x8000) {
      binary += String.fromCharCode(...bytes.subarray(offset, offset + 0x8000));
    }
    return btoa(binary).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/g, '');
  }

  function decodeChart(hash) {
    const match = String(hash).match(/^#osu=([A-Za-z0-9_-]+)$/);
    if (!match) return null;
    const base64 = match[1].replace(/-/g, '+').replace(/_/g, '/');
    const binary = atob(base64 + '='.repeat((4 - base64.length % 4) % 4));
    const bytes = new Uint8Array(binary.length);
    for (let index = 0; index < binary.length; index++) bytes[index] = binary.charCodeAt(index);
    return new TextDecoder().decode(bytes);
  }

  function parseReplay(input, originMs = 0) {
    if (typeof input !== 'string') input = JSON.stringify(input);
    const source = input.trim();
    let rawReplay;
    if (source.startsWith('{')) {
      rawReplay = JSON.parse(source);
    } else {
      const lines = source.split(/\r?\n/).map(line => line.trim()).filter(line => line && !line.startsWith('#'));
      if (lines[0] !== 'MFR1') throw new Error('Replay must be MFR1 text or replay JSON.');
      const keysMatch = (lines[1] || '').match(/^keys=(\d+)$/);
      if (!keysMatch) throw new Error('MFR1 replay needs a keys=N declaration.');
      rawReplay = { keys: Number(keysMatch[1]), events: lines.slice(2).map((line, index) => {
        const fields = line.split(',');
        if (fields.length !== 3 || !Number.isFinite(Number(fields[0])) || !Number.isInteger(Number(fields[1])) || !['down', 'up'].includes(fields[2])) {
          throw new Error(`Invalid MFR1 event on line ${index + 3}.`);
        }
        return { time_ms: Number(fields[0]), column: Number(fields[1]), action: fields[2] };
      }) };
    }
    if (!Number.isInteger(rawReplay.keys) || rawReplay.keys < 1 || rawReplay.keys > 18 || !Array.isArray(rawReplay.events)) throw new Error('Replay JSON needs keys and an events list.');
    const events = rawReplay.events.map((event, index) => {
      const time = Number(event.time_ms ?? (Number(event.time_us) / 1000));
      const column = Number(event.column ?? event.lane);
      const action = String(event.action ?? (event.state === 'press' ? 'down' : event.state === 'release' ? 'up' : '')).toLowerCase();
      if (!Number.isFinite(time) || !Number.isInteger(column) || column < 0 || column >= rawReplay.keys || !['down', 'up'].includes(action)) throw new Error(`Invalid replay event ${index + 1}.`);
      return { time_ms: Math.round(time - originMs), column, action };
    });
    events.sort((a, b) => a.time_ms - b.time_ms);
    return { keys: rawReplay.keys, events, name: rawReplay.name || rawReplay.metadata?.name || 'Local replay' };
  }

  function makeTarget(chart) {
    const events = [];
    for (const object of chart.objects) {
      events.push({ time_ms: object.time_ms, column: object.column, action: 'down' });
      events.push({ time_ms: object.is_hold ? Math.max(object.end_time_ms, object.time_ms + 1) : object.time_ms + 1, column: object.column, action: 'up' });
    }
    events.sort((a, b) => a.time_ms - b.time_ms || a.column - b.column || (a.action === b.action ? 0 : a.action === 'up' ? -1 : 1));
    return { keys: chart.keys, events, name: 'Perfect target' };
  }

  function asEvents(replay) { return Array.isArray(replay) ? replay : (replay && replay.events) || []; }

  function align(chart, replay, throughMs = Infinity) {
    const events = asEvents(replay).filter(event => event.action === 'down' && event.time_ms <= throughMs);
    const claimed = new Set();
    const notes = [];
    const sectionSize = Math.max(1, Math.ceil(chart.objects.length / SECTION_COUNT));
    for (let index = 0; index < chart.objects.length; index++) {
      const object = chart.objects[index];
      if (object.time_ms + HIT_WINDOW > throughMs) continue;
      let best = -1;
      let bestDelta = Infinity;
      for (let eventIndex = 0; eventIndex < events.length; eventIndex++) {
        const event = events[eventIndex];
        if (claimed.has(eventIndex) || event.column !== object.column) continue;
        const delta = event.time_ms - object.time_ms;
        if (Math.abs(delta) <= HIT_WINDOW && Math.abs(delta) < Math.abs(bestDelta)) {
          best = eventIndex;
          bestDelta = delta;
        }
      }
      let judgment = 'miss';
      if (best >= 0) {
        claimed.add(best);
        judgment = Math.abs(bestDelta) <= GREAT ? 'great' : Math.abs(bestDelta) <= GOOD ? 'good' : 'ok';
      }
      notes.push({ object_index: index, time_ms: object.time_ms, column: object.column, error_ms: best < 0 ? null : bestDelta, judgment, section: Math.min(SECTION_COUNT - 1, Math.floor(index / sectionSize)) });
    }
    const counts = { great: 0, good: 0, ok: 0, miss: 0 };
    const sectionData = Array.from({ length: SECTION_COUNT }, (_, index) => ({ index: index + 1, start_index: index * sectionSize, end_index: Math.min(chart.objects.length, (index + 1) * sectionSize), total: 0, great: 0, good: 0, ok: 0, miss: 0, accuracy: 0 }));
    const errors = [];
    let score = 0;
    let combo = 0;
    let maxCombo = 0;
    for (const note of notes) {
      counts[note.judgment]++;
      const section = sectionData[note.section];
      section.total++;
      section[note.judgment]++;
      const points = note.judgment === 'great' ? 1000 : note.judgment === 'good' ? 700 : note.judgment === 'ok' ? 300 : 0;
      score += points;
      if (note.error_ms !== null) errors.push(note.error_ms);
      if (note.judgment === 'miss') combo = 0;
      else { combo++; maxCombo = Math.max(maxCombo, combo); }
    }
    for (const section of sectionData) section.accuracy = section.total ? (section.great + section.good * .7 + section.ok * .3) / section.total : 0;
    const accuracy = notes.length ? (counts.great + counts.good * .7 + counts.ok * .3) / notes.length : 0;
    const hist = Array.from({ length: 13 }, (_, index) => ({ lower_ms: (index - 6) * 20, count: 0 }));
    for (const error of errors) {
      const bin = Math.max(0, Math.min(hist.length - 1, Math.floor(error / 20) + 6));
      hist[bin].count++;
    }
    return {
      score,
      accuracy,
      combo,
      max_combo: maxCombo,
      counts,
      notes,
      errors,
      mean_signed_error_ms: errors.length ? errors.reduce((sum, value) => sum + value, 0) / errors.length : null,
      histogram: hist,
      sections: sectionData
    };
  }

  function normalizeReplayEvents(replay, origin) {
    if (!replay) return { keys: 0, events: [] };
    if (typeof replay === 'string') return parseReplay(replay, origin);
    if (Array.isArray(replay)) return { keys: 0, events: replay };
    return replay;
  }

  function chartIdentity(chart) {
    const identity = JSON.stringify([
      String(chart.artist || ''), String(chart.title || 'Untitled Mania chart'),
      String(chart.difficulty || 'Mania'), Number(chart.keys),
      Number(chart.objects.length), Math.round(Number(chart.duration_ms) || 0),
      chart.objects.map(object => [
        Number(object.time_ms), Number(object.column), Number(object.end_time_ms), Boolean(object.is_hold)
      ])
    ]);
    let hash = 2166136261;
    for (const byte of new TextEncoder().encode(identity)) hash = Math.imul(hash ^ byte, 16777619) >>> 0;
    return `chart-${hash.toString(16).padStart(8, '0')}`;
  }

  function resultCard(chart, playerEvents, ghostEvents, rate = 1, playedAt = new Date().toISOString()) {
    const playerReplay = normalizeReplayEvents(playerEvents, 0);
    const ghostReplay = normalizeReplayEvents(ghostEvents, 0);
    const player = align(chart, playerReplay);
    const ghost = align(chart, ghostReplay);
    return {
      schema_version: 1,
      title: `${chart.title} · ${chart.difficulty}`,
      chart_id: chartIdentity(chart),
      chart: { title: chart.title, artist: chart.artist || '', difficulty: chart.difficulty, keys: chart.keys, objects: chart.objects.length, duration_ms: chart.duration_ms },
      rate: Number(rate),
      score_mode: 'maniaforge-practice-v1',
      played_at: playedAt,
      player: { score: player.score, accuracy: player.accuracy, combo: player.max_combo, counts: player.counts, mean_signed_error_ms: player.mean_signed_error_ms },
      ghost: { score: ghost.score, accuracy: ghost.accuracy, combo: ghost.max_combo, counts: ghost.counts, mean_signed_error_ms: ghost.mean_signed_error_ms },
      score_gap: player.score - ghost.score,
      combo_gap: player.max_combo - ghost.max_combo,
      max_combo_gap: player.max_combo - ghost.max_combo,
      timing_histogram: player.histogram,
      sections: player.sections.map((section, index) => ({ index: section.index, start_index: section.start_index, end_index: section.end_index, player_accuracy: section.accuracy, ghost_accuracy: ghost.sections[index].accuracy, player_counts: { great: section.great, good: section.good, ok: section.ok, miss: section.miss }, ghost_counts: { great: ghost.sections[index].great, good: ghost.sections[index].good, ok: ghost.sections[index].ok, miss: ghost.sections[index].miss } }))
    };
  }

  function mount(doc) {
    const $ = id => doc.getElementById(id);
    const els = {
      chartSelect: $('chart-select'), chartFile: $('chart-file'), editChart: $('edit-chart-link'), ghostSelect: $('ghost-select'), replayFile: $('replay-file'), rate: $('rate'), rateOutput: $('rate-output'), start: $('start-button'), pause: $('pause-button'), restart: $('restart-button'), chartTitle: $('chart-title'), chartDetails: $('chart-details'), ghostStatus: $('ghost-status'), visible: $('ghost-visible'), stage: $('stage'), laneButtons: $('lane-buttons'), raceState: $('race-state'), progress: $('progress-label'), keyHint: $('key-hint'), scoreGap: $('score-gap'), playerScore: $('player-score'), ghostScore: $('ghost-score'), comboGap: $('combo-gap'), combo: $('combo-value'), accuracy: $('accuracy-value'), mean: $('mean-value'), histogram: $('histogram'), sections: $('sections'), exportJson: $('export-json'), exportHtml: $('export-html'), notice: $('notice')
    };
    if (!els.stage) return;
    const ctx = els.stage.getContext('2d');
    const state = { chart: null, ghost: null, playerEvents: [], clock: -APPROACH_MS, running: false, paused: false, done: false, lastFrame: 0, fileReplay: null, raf: 0, pressed: new Set(), completedResult: null };
    let audioCtx;

    function notice(message = '', isError = false) { els.notice.textContent = message; els.notice.style.color = isError ? 'var(--red)' : 'var(--amber)'; }
    function setStatus(message, kind = '') { els.ghostStatus.textContent = message; els.ghostStatus.className = `status ${kind}`; }
    function formatScore(value) { return Math.round(value).toLocaleString(); }
    function signed(value) { return value == null ? '—' : `${value >= 0 ? '+' : ''}${Math.round(value)} ms`; }

    function setChartText(text, label) {
      const chart = parseOsu(text);
      chart.source = label;
      state.chart = chart;
      state.playerEvents = [];
      state.done = false;
      if (els.editChart) els.editChart.href = `/editor/#osu=${encodeChart(text)}`;
      renderMeta();
    }

    async function loadChartText(text, label) {
      resetRace();
      state.chart = null;
      state.ghost = null;
      els.start.disabled = true;
      setStatus('Loading local chart…');
      try {
        setChartText(text, label);
        await resolveGhost();
        if (new URLSearchParams(root.location?.search || '').get('autostart') === '1') start();
      } catch (error) { setStatus(error.message, 'error'); notice(error.message, true); }
    }

    async function loadChart(source, label) {
      resetRace();
      state.chart = null;
      state.ghost = null;
      els.start.disabled = true;
      setStatus('Loading local chart…');
      try {
        const response = await fetch(source);
        if (!response.ok) throw new Error(`Could not load chart (${response.status}).`);
        setChartText(await response.text(), label);
        await resolveGhost();
      } catch (error) { setStatus(error.message, 'error'); notice(error.message, true); }
    }

    function renderMeta() {
      if (!state.chart) return;
      els.chartTitle.textContent = `${state.chart.artist ? `${state.chart.artist} — ` : ''}${state.chart.title}`;
      els.chartDetails.textContent = `${state.chart.difficulty} · ${state.chart.keys}K · ${state.chart.objects.length} notes · ${Math.ceil(state.chart.duration_ms / 1000)} sec`;
      buildLanes();
      resizeCanvas();
      updateMetrics();
      draw();
    }

    async function resolveGhost() {
      if (!state.chart) return;
      state.ghost = null; els.start.disabled = true;
      try {
        if (state.fileReplay) {
          state.ghost = parseReplay(state.fileReplay.text, state.chart.origin_ms);
          state.ghost.name = state.fileReplay.name;
        } else if (els.ghostSelect.value === 'target') {
          state.ghost = makeTarget(state.chart);
        } else {
          const response = await fetch('fixtures/phrase-perfect.json');
          if (!response.ok) throw new Error('Bundled phrase replay is missing. Select a local replay or generate a target.');
          state.ghost = parseReplay(await response.text(), state.chart.origin_ms);
          state.ghost.name = 'Saved sample replay';
        }
        if (state.ghost.keys !== state.chart.keys) throw new Error(`Chart is ${state.chart.keys}K but replay is ${state.ghost.keys}K.`);
        const downs = state.ghost.events.filter(event => event.action === 'down');
        if (!downs.length) throw new Error('Replay has no note presses to race.');
        setStatus(`${state.ghost.name} · ${downs.length} presses`, 'ok');
        els.start.disabled = false;
        notice('Ready. Start the race, then use the lane keys or tap the lane buttons.');
        updateMetrics();
        draw();
      } catch (error) {
        state.ghost = null;
        els.start.disabled = true;
        setStatus(error.message, 'error');
        notice(error.message, true);
      }
    }

    function buildLanes() {
      if (!state.chart) return;
      els.laneButtons.innerHTML = '';
      const labels = laneLabels(state.chart.keys);
      els.keyHint.textContent = labels.join(' · ');
      labels.forEach((label, column) => {
        const button = doc.createElement('button');
        button.className = 'lane-button'; button.type = 'button'; button.textContent = label;
        button.setAttribute('aria-label', `Hit lane ${column + 1} (${label})`);
        button.addEventListener('pointerdown', event => { event.preventDefault(); hit(column); button.classList.add('active'); });
        button.addEventListener('pointerup', () => button.classList.remove('active'));
        button.addEventListener('pointerleave', () => button.classList.remove('active'));
        els.laneButtons.appendChild(button);
      });
    }
    function laneLabels(keys) { return Array.from({ length: keys }, (_, i) => KEY_LABELS[i] || String(i + 1)); }

    function resetRace() {
      cancelAnimationFrame(state.raf);
      state.running = false; state.paused = false; state.done = false; state.clock = -APPROACH_MS; state.lastFrame = 0; state.playerEvents = [];
      els.start.disabled = !state.chart || !state.ghost; els.pause.disabled = true; els.pause.textContent = 'Pause'; els.restart.disabled = true; els.rate.disabled = false;
      els.raceState.textContent = 'Ready when you are'; els.exportJson.disabled = true; els.exportHtml.disabled = true;
      updateMetrics(); draw();
    }

    function start(restart = false) {
      if (!state.chart || !state.ghost) return;
      if (!restart && state.running) return;
      state.playerEvents = [];
      state.completedResult = null;
      els.exportJson.disabled = true; els.exportHtml.disabled = true;
      els.rate.disabled = true;
      state.clock = -APPROACH_MS;
      state.lastFrame = 0;
      state.running = true; state.paused = false; state.done = false;
      els.start.disabled = true; els.pause.disabled = false; els.pause.textContent = 'Pause'; els.restart.disabled = false;
      els.raceState.textContent = 'Race in progress'; notice(''); updateMetrics(); draw();
      cancelAnimationFrame(state.raf);
      state.raf = requestAnimationFrame(frame);
    }
    function togglePause() {
      if (!state.running) return;
      state.paused = !state.paused;
      els.pause.textContent = state.paused ? 'Resume' : 'Pause';
      els.raceState.textContent = state.paused ? 'Race paused' : 'Race in progress';
      state.lastFrame = 0;
      if (!state.paused) state.raf = requestAnimationFrame(frame);
      draw();
    }
    function finish() {
      state.running = false; state.done = true; state.clock = state.chart.duration_ms + HIT_WINDOW;
      els.raceState.textContent = 'Race complete'; els.pause.disabled = true; els.pause.textContent = 'Pause'; els.start.disabled = false; els.rate.disabled = false;
      els.exportJson.disabled = false; els.exportHtml.disabled = false;
      updateMetrics(); draw();
      state.completedResult = resultCard(state.chart, state.playerEvents, state.ghost, Number(els.rate.value));
      if (root.parent !== root) root.parent.postMessage({ type: 'ghost-race-chart-complete', chartId: chartIdentity(state.chart) }, root.location.origin);
      if (root.fetch) {
        root.fetch('/api/results', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ play: state.completedResult }) })
          .then(response => { if (!response.ok) throw new Error('record save failed'); notice('Race complete. Personal record saved; export your comparison card or restart for another run.'); })
          .catch(() => notice('Race complete. The local record store is unavailable; you can still export your comparison card.', true));
      } else {
        notice('Race complete. Export your comparison card or restart for another run.');
      }
    }
    function frame(timestamp) {
      if (!state.running || state.paused) return;
      if (state.lastFrame) {
        const delta = Math.min(50, timestamp - state.lastFrame);
        state.clock += delta * Number(els.rate.value);
      }
      state.lastFrame = timestamp;
      const doneAt = state.chart.duration_ms + 250;
      if (state.clock >= doneAt) { finish(); return; }
      updateMetrics(); draw();
      state.raf = requestAnimationFrame(frame);
    }
    function hit(column) {
      if (!state.running || state.paused) return;
      const timing = Math.round(state.clock);
      state.playerEvents.push({ time_ms: timing, column, action: 'down' }, { time_ms: timing + 1, column, action: 'up' });
      state.playerEvents.sort((a, b) => a.time_ms - b.time_ms);
      beep(column);
      updateMetrics(); draw();
    }
    function beep(column) {
      try {
        audioCtx ||= new (root.AudioContext || root.webkitAudioContext)();
        const osc = audioCtx.createOscillator(); const gain = audioCtx.createGain();
        osc.frequency.value = 360 + column * 70; gain.gain.setValueAtTime(.06, audioCtx.currentTime); gain.gain.exponentialRampToValueAtTime(.001, audioCtx.currentTime + .06);
        osc.connect(gain); gain.connect(audioCtx.destination); osc.start(); osc.stop(audioCtx.currentTime + .07);
      } catch (_) { /* audio is optional; timing input still works */ }
    }
    function scoreThrough(clock) { return clock < 0 ? -1 : Math.min(state.chart.duration_ms + HIT_WINDOW, clock); }
    function updateMetrics() {
      if (!state.chart || !state.ghost) return;
      const through = state.done ? Infinity : scoreThrough(state.clock);
      const player = align(state.chart, state.playerEvents, through);
      const ghost = align(state.chart, state.ghost, through);
      const scoreGap = player.score - ghost.score;
      const comboGap = player.combo - ghost.combo;
      els.playerScore.textContent = formatScore(player.score);
      els.ghostScore.textContent = formatScore(ghost.score);
      els.scoreGap.textContent = `${scoreGap > 0 ? '+' : ''}${formatScore(scoreGap)}`;
      els.scoreGap.style.color = scoreGap >= 0 ? 'var(--mint)' : 'var(--red)';
      els.comboGap.textContent = `${comboGap > 0 ? '+' : ''}${comboGap}`;
      els.comboGap.style.color = comboGap >= 0 ? 'var(--mint)' : 'var(--red)';
      els.combo.textContent = String(player.combo);
      els.accuracy.textContent = player.notes.length ? `${(player.accuracy * 100).toFixed(1)}%` : '—';
      els.mean.textContent = signed(player.mean_signed_error_ms);
      const progressed = Math.max(0, Math.min(state.chart.objects.length, player.notes.length));
      els.progress.textContent = `${progressed} / ${state.chart.objects.length} notes judged`;
      els.histogram.innerHTML = histogramHtml(player.histogram);
      els.sections.innerHTML = sectionsHtml(player.sections, ghost.sections);
      if (state.done) {
        const hasRun = state.playerEvents.some(event => event.action === 'down');
        els.exportJson.disabled = !hasRun; els.exportHtml.disabled = !hasRun;
      }
    }
    function histogramHtml(hist) {
      const peak = Math.max(1, ...hist.map(bin => bin.count));
      if (!hist.some(bin => bin.count)) return '<p class="empty">Complete notes to see your timing.</p>';
      return hist.map((bin, index) => `<div class="hist-bar ${bin.lower_ms < 0 ? 'negative' : 'positive'}" title="${bin.lower_ms} to ${bin.lower_ms + 20} ms: ${bin.count}" style="height:${Math.max(3, (bin.count / peak) * 48)}px"><span class="hist-label">${index === 0 ? '−120' : index === 6 ? '0' : index === 12 ? '+120' : ''}</span></div>`).join('');
    }
    function sectionsHtml(playerSections, ghostSections) {
      return playerSections.map((section, index) => `<div class="section-row"><span>Section ${index + 1}</span><div class="section-bars"><i style="width:${(section.accuracy * 100).toFixed(1)}%"></i><i class="ghost" style="width:${(ghostSections[index].accuracy * 100).toFixed(1)}%"></i></div><strong>${(section.accuracy * 100).toFixed(0)} / ${(ghostSections[index].accuracy * 100).toFixed(0)}%</strong></div>`).join('');
    }

    function resizeCanvas() {
      const rect = els.stage.getBoundingClientRect();
      if (!rect.width || !rect.height) return;
      const ratio = root.devicePixelRatio || 1;
      els.stage.width = Math.floor(rect.width * ratio); els.stage.height = Math.floor(rect.height * ratio);
      ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
      draw();
    }
    function draw() {
      const rect = els.stage.getBoundingClientRect();
      const width = rect.width, height = rect.height;
      if (!width || !height || !state.chart) return;
      const keys = state.chart.keys, laneLeft = width * .08, laneWidth = width * .84 / keys, hitY = height - 56, chartClock = state.clock;
      ctx.clearRect(0, 0, width, height);
      const bg = ctx.createLinearGradient(0, 0, 0, height); bg.addColorStop(0, '#101722'); bg.addColorStop(1, '#192334'); ctx.fillStyle = bg; ctx.fillRect(0, 0, width, height);
      for (let lane = 0; lane < keys; lane++) {
        const x = laneLeft + lane * laneWidth;
        ctx.fillStyle = lane % 2 ? '#ffffff04' : '#ffffff08'; ctx.fillRect(x, 0, laneWidth, height);
        ctx.strokeStyle = '#8192aa24'; ctx.lineWidth = 1; ctx.beginPath(); ctx.moveTo(x, 0); ctx.lineTo(x, height); ctx.stroke();
        ctx.fillStyle = '#7e8ca333'; ctx.font = '10px system-ui'; ctx.textAlign = 'center'; ctx.fillText(laneLabels(keys)[lane], x + laneWidth / 2, 18);
      }
      ctx.strokeStyle = '#f3f7ff55'; ctx.lineWidth = 1; ctx.setLineDash([4, 5]); ctx.beginPath(); ctx.moveTo(laneLeft, hitY); ctx.lineTo(laneLeft + laneWidth * keys, hitY); ctx.stroke(); ctx.setLineDash([]);
      // Falling chart objects define the practice line.
      for (const object of state.chart.objects) {
        const diff = object.time_ms - chartClock;
        if (diff < -150 || diff > APPROACH_MS + 200) continue;
        const y = hitY - (diff / APPROACH_MS) * (height - 92);
        const x = laneLeft + object.column * laneWidth + 5;
        ctx.fillStyle = '#ffc36d'; ctx.shadowColor = '#ffc36d77'; ctx.shadowBlur = 9;
        roundRect(ctx, x, y - 4, laneWidth - 10, object.is_hold ? Math.min(52, 13 + (object.end_time_ms - object.time_ms) / APPROACH_MS * (height - 92)) : 8, 4); ctx.fill(); ctx.shadowBlur = 0;
      }
      // Ghost presses travel through the same chart clock; hide only the markers.
      if (els.visible.checked && state.ghost) {
        for (const event of state.ghost.events) {
          if (event.action !== 'down') continue;
          const diff = event.time_ms - chartClock;
          if (diff < -160 || diff > APPROACH_MS + 200) continue;
          const y = hitY - (diff / APPROACH_MS) * (height - 92);
          const x = laneLeft + event.column * laneWidth + laneWidth / 2;
          ctx.beginPath(); ctx.arc(x, y, Math.min(6, laneWidth * .12), 0, Math.PI * 2); ctx.fillStyle = '#65dcf5'; ctx.shadowColor = '#65dcf599'; ctx.shadowBlur = 10; ctx.fill(); ctx.shadowBlur = 0;
        }
      }
      const countIn = Math.ceil((0 - chartClock) / 1000);
      if (countIn > 0 && countIn <= 2 && chartClock < 0) {
        ctx.fillStyle = '#e7f3ff'; ctx.globalAlpha = .9; ctx.textAlign = 'center'; ctx.font = '700 38px system-ui'; ctx.fillText(String(countIn), width / 2, height / 2); ctx.globalAlpha = 1;
      }
    }
    function roundRect(context, x, y, w, h, r) {
      context.beginPath(); context.roundRect(x, y, w, h, r);
    }
    function exportResult(format) {
      if (!state.done || !state.chart || !state.ghost) return;
      const result = state.completedResult || resultCard(state.chart, state.playerEvents, state.ghost, Number(els.rate.value));
      const json = JSON.stringify(result, null, 2);
      let blob, filename;
      if (format === 'json') { blob = new Blob([json], { type: 'application/json' }); filename = 'mania-ghost-race.json'; }
      else {
        const safe = value => String(value).replace(/[&<>"']/g, char => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[char]);
        const gap = result.score_gap > 0 ? `+${result.score_gap.toLocaleString()}` : result.score_gap.toLocaleString();
        const rows = result.sections.map(section => `<tr><td>Section ${section.index}</td><td>${(section.player_accuracy * 100).toFixed(1)}%</td><td>${(section.ghost_accuracy * 100).toFixed(1)}%</td></tr>`).join('');
        const html = `<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>Mania Ghost Race Result</title><style>body{margin:0;background:#0c1018;color:#f1f5fb;font:16px system-ui,sans-serif;padding:32px}.card{max-width:620px;margin:auto;background:#141b27;border:1px solid #283447;border-radius:16px;padding:28px}h1{font-size:25px;margin:4px 0}p,small{color:#a2aec0}.stats{display:flex;gap:24px;margin:24px 0}.stats div{flex:1;background:#1b2534;padding:16px;border-radius:10px}.stats strong{display:block;font-size:24px;margin-top:5px;color:#83edc0}table{border-collapse:collapse;width:100%;margin-top:18px}td,th{text-align:left;padding:10px;border-bottom:1px solid #2a3647}th{color:#65dcf5;font-size:12px}</style><main class="card"><small>MANIAFORGE · LOCAL GHOST RACE</small><h1>${safe(result.chart.title)} · ${safe(result.chart.difficulty)}</h1><p>${result.chart.keys}K · ${result.chart.objects} notes · ${result.rate.toFixed(2)}× rate</p><div class="stats"><div><small>Score gap · you − ghost</small><strong>${gap}</strong></div><div><small>Your accuracy</small><strong>${(result.player.accuracy * 100).toFixed(1)}%</strong></div><div><small>Best combo</small><strong>${result.player.combo}</strong></div></div><table><thead><tr><th>Section</th><th>You</th><th>Ghost</th></tr></thead><tbody>${rows}</tbody></table><p>Created locally by ManiaForge Ghost Race. This result contains no online submission.</p><script type="application/json" id="race-data">${json.replace(/</g, '\\u003c')}</script></main></html>`;
        blob = new Blob([html], { type: 'text/html' }); filename = 'mania-ghost-race-card.html';
      }
      const link = doc.createElement('a'); link.href = URL.createObjectURL(blob); link.download = filename; link.click(); URL.revokeObjectURL(link.href);
      notice(`${filename} exported.`);
    }

    els.chartSelect.addEventListener('change', () => { state.fileReplay = null; els.chartFile.value = ''; loadChart(els.chartSelect.value, els.chartSelect.options[els.chartSelect.selectedIndex].text); });
    els.chartFile.addEventListener('change', async () => {
      const file = els.chartFile.files[0]; if (!file) return;
      state.fileReplay = null;
      await loadChartText(await file.text(), file.name);
    });
    els.ghostSelect.addEventListener('change', () => { resetRace(); state.fileReplay = null; els.replayFile.value = ''; resolveGhost(); });
    els.replayFile.addEventListener('change', async () => {
      const file = els.replayFile.files[0]; if (!file) return;
      resetRace(); state.ghost = null; els.start.disabled = true;
      try { state.fileReplay = { text: await file.text(), name: file.name }; await resolveGhost(); }
      catch (error) { setStatus(error.message, 'error'); notice(error.message, true); }
    });
    els.rate.addEventListener('input', () => { els.rateOutput.value = `${Number(els.rate.value).toFixed(2)}×`; });
    els.start.addEventListener('click', () => start());
    els.pause.addEventListener('click', togglePause);
    els.restart.addEventListener('click', () => start(true));
    els.visible.addEventListener('change', draw);
    els.exportJson.addEventListener('click', () => exportResult('json'));
    els.exportHtml.addEventListener('click', () => exportResult('html'));
    doc.addEventListener('keydown', event => {
      if (event.repeat || event.ctrlKey || event.metaKey || event.altKey) return;
      const label = event.key.toUpperCase();
      const column = state.chart ? laneLabels(state.chart.keys).findIndex(key => key.toUpperCase() === label) : -1;
      if (column < 0) return;
      event.preventDefault();
      if (state.pressed.has(label)) return;
      state.pressed.add(label); hit(column);
      els.laneButtons.children[column]?.classList.add('active');
    });
    doc.addEventListener('keyup', event => {
      const label = event.key.toUpperCase(); state.pressed.delete(label);
      if (state.chart) { const column = laneLabels(state.chart.keys).findIndex(key => key.toUpperCase() === label); if (column >= 0) els.laneButtons.children[column]?.classList.remove('active'); }
    });
    root.addEventListener('resize', resizeCanvas);
    const requestedRate = Number(new URLSearchParams(root.location?.search || '').get('rate'));
    if (Number.isFinite(requestedRate) && requestedRate >= 0.5 && requestedRate <= 2) els.rate.value = String(requestedRate);
    els.rateOutput.value = `${Number(els.rate.value).toFixed(2)}×`;
    els.start.disabled = true; els.exportJson.disabled = true; els.exportHtml.disabled = true; els.pause.disabled = true; els.restart.disabled = true;
    let handoff = null;
    try { handoff = decodeChart(root.location?.hash || ''); }
    catch (error) { setStatus(error.message, 'error'); notice(error.message, true); }
    if (handoff !== null) {
      els.ghostSelect.value = 'target';
      loadChartText(handoff, 'Edited chart from Chart Editor');
    } else {
      loadChart(els.chartSelect.value, els.chartSelect.options[els.chartSelect.selectedIndex].text);
    }
    resizeCanvas();
    return { state, start, hit, draw, updateMetrics };
  }

  return { parseOsu, parseReplay, makeTarget, align, chartIdentity, resultCard, encodeChart, decodeChart, mount };
});
