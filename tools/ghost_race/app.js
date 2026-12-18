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
  const COUNTDOWN_MS = 3000;
  const SECTION_COUNT = 4;
  const CLIP_STORAGE_KEY = 'maniaforge.section-practice.v1'; // gitleaks:allow -- stable browser storage namespace, not a credential
  const JUDGEMENT_ANALYSIS_KEY = 'maniaforge.judgement-analysis.v1';
  const PRACTICE_RATES = [0.5, 0.75, 0.9, 1];
  const DEFAULT_KEY_LABELS = ['S', 'D', 'K', 'L', 'A', 'F', 'J', ';', 'Q', 'W', 'E', 'R', 'U', 'I', 'O', 'P', 'Z', 'X'];
  const SHIFTED_PUNCTUATION = { ':': ';', '<': ',', '>': '.', '?': '/', '{': '[', '}': ']', '_': '-', '+': '=', '"': "'", '~': '`' };

  function nearestPracticeRate(value) {
    const rate = Number(value);
    return PRACTICE_RATES.reduce((nearest, option) => Math.abs(option - rate) < Math.abs(nearest - rate) ? option : nearest, 1);
  }

  function resolveLyricsSongId(requestedSongId, search) {
    return requestedSongId || new URLSearchParams(search || '').get('song_id') || '';
  }

  function lyricsAtTime(lines, timeMs, offsetMs = 0) {
    const shifted = lines.map(line => ({ ...line, effective: Number(line.time_ms) + offsetMs }));
    let currentIndex = -1;
    for (let index = 0; index < shifted.length; index += 1) if (shifted[index].effective <= timeMs) currentIndex = index;
    const current = currentIndex >= 0 ? shifted[currentIndex] : null;
    let nextIndex = currentIndex + 1;
    if (current && Number.isInteger(current.line_id)) {
      while (nextIndex < shifted.length && shifted[nextIndex].line_id === current.line_id) nextIndex += 1;
    }
    return { current, next: shifted[nextIndex] || null };
  }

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
    if (mode !== 3) throw new Error('该谱面不是 osu!mania 格式（Mode: 3）。');
    if (!Number.isInteger(keys) || keys < 1 || keys > 18) throw new Error('谱面轨道数必须在 1 到 18 之间。');
    if (!objects.length) throw new Error('谱面中没有可读取的 Mania 音符。');
    objects.sort((a, b) => a.raw_time_ms - b.raw_time_ms || a.column - b.column);
    const origin = objects[0].raw_time_ms;
    for (const object of objects) {
      object.time_ms -= origin;
      object.end_time_ms -= origin;
    }
    return {
      keys,
      title: metadata.title || '未命名 Mania 谱面',
      artist: metadata.artist,
      creator: metadata.creator,
      difficulty: metadata.version || 'Mania',
      origin_ms: origin,
      duration_ms: Math.max(...objects.map(object => object.end_time_ms)) + 1,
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
      try { rawReplay = JSON.parse(source); }
      catch (_) { throw new Error('回放 JSON 格式无效。'); }
    } else {
      const lines = source.split(/\r?\n/).map(line => line.trim()).filter(line => line && !line.startsWith('#'));
      if (lines[0] !== 'MFR1') throw new Error('回放文件必须是 MFR1 文本或 JSON。');
      const keysMatch = (lines[1] || '').match(/^keys=(\d+)$/);
      if (!keysMatch) throw new Error('MFR1 回放需要声明轨道数，例如 keys=4。');
      rawReplay = { keys: Number(keysMatch[1]), events: lines.slice(2).map((line, index) => {
        const fields = line.split(',');
        if (fields.length !== 3 || !Number.isFinite(Number(fields[0])) || !Number.isInteger(Number(fields[1])) || !['down', 'up'].includes(fields[2])) {
          throw new Error(`MFR1 回放第 ${index + 3} 行事件无效。`);
        }
        return { time_ms: Number(fields[0]), column: Number(fields[1]), action: fields[2] };
      }) };
    }
    if (!Number.isInteger(rawReplay.keys) || rawReplay.keys < 1 || rawReplay.keys > 18 || !Array.isArray(rawReplay.events)) throw new Error('回放 JSON 需要轨道数和事件列表。');
    const events = rawReplay.events.map((event, index) => {
      const time = Number(event.time_ms ?? (Number(event.time_us) / 1000));
      const column = Number(event.column ?? event.lane);
      const action = String(event.action ?? (event.state === 'press' ? 'down' : event.state === 'release' ? 'up' : '')).toLowerCase();
      if (!Number.isFinite(time) || !Number.isInteger(column) || column < 0 || column >= rawReplay.keys || !['down', 'up'].includes(action)) throw new Error(`第 ${index + 1} 个回放事件无效。`);
      return { time_ms: Math.round(time - originMs), column, action };
    });
    events.sort((a, b) => a.time_ms - b.time_ms);
    return { keys: rawReplay.keys, events, name: rawReplay.name || rawReplay.metadata?.name || '本地回放' };
  }

  function makeTarget(chart) {
    const events = [];
    for (const object of chart.objects) {
      events.push({ time_ms: object.time_ms, column: object.column, action: 'down' });
      events.push({ time_ms: object.is_hold ? Math.max(object.end_time_ms, object.time_ms + 1) : object.time_ms + 1, column: object.column, action: 'up' });
    }
    events.sort((a, b) => a.time_ms - b.time_ms || a.column - b.column || (a.action === b.action ? 0 : a.action === 'up' ? -1 : 1));
    return { keys: chart.keys, events, name: '完美目标线' };
  }

  function asEvents(replay) { return Array.isArray(replay) ? replay : (replay && replay.events) || []; }

  function align(chart, replay, throughMs = Infinity, inputOffsetMs = 0) {
    const offset = Number.isFinite(inputOffsetMs) ? inputOffsetMs : 0;
    const events = asEvents(replay);
    const downs = events.map((event, index) => ({ ...event, index })).filter(event => event.action === 'down' && event.time_ms - offset <= throughMs);
    const ups = events.map((event, index) => ({ ...event, index })).filter(event => event.action === 'up');
    const claimedDowns = new Set();
    const claimedUps = new Set();
    const notes = [];
    const sectionSize = Math.max(1, Math.ceil(chart.objects.length / SECTION_COUNT));
    for (let index = 0; index < chart.objects.length; index++) {
      const object = chart.objects[index];
      const judgmentTime = object.is_hold ? object.end_time_ms : object.time_ms;
      if (judgmentTime + HIT_WINDOW > throughMs) continue;
      let best = -1;
      let bestDelta = Infinity;
      for (let eventIndex = 0; eventIndex < downs.length; eventIndex++) {
        const event = downs[eventIndex];
        if (claimedDowns.has(event.index) || event.column !== object.column) continue;
        const delta = event.time_ms - offset - object.time_ms;
        if (Math.abs(delta) <= HIT_WINDOW && Math.abs(delta) < Math.abs(bestDelta)) {
          best = eventIndex;
          bestDelta = delta;
        }
      }
      let tailDelta = null;
      if (best >= 0 && object.is_hold) {
        const downTime = downs[best].time_ms - offset;
        let tail = null;
        for (const event of ups) {
          if (event.column !== object.column || claimedUps.has(event.index)) continue;
          const releaseTime = event.time_ms - offset;
          if (releaseTime < downTime) continue;
          const delta = releaseTime - object.end_time_ms;
          if (Math.abs(delta) > HIT_WINDOW || (tail && Math.abs(delta) >= Math.abs(tail.delta))) continue;
          tail = { index: event.index, delta };
        }
        if (tail) {
          tailDelta = tail.delta;
          claimedUps.add(tail.index);
        }
      }
      let judgment = 'miss';
      let errorDelta = bestDelta;
      if (best >= 0) {
        claimedDowns.add(downs[best].index);
        if (!object.is_hold || tailDelta !== null) {
          const worstDelta = tailDelta !== null && Math.abs(tailDelta) > Math.abs(bestDelta) ? tailDelta : bestDelta;
          errorDelta = worstDelta;
          judgment = Math.abs(worstDelta) <= GREAT ? 'great' : Math.abs(worstDelta) <= GOOD ? 'good' : 'ok';
        }
      }
      notes.push({ object_index: index, time_ms: object.time_ms, column: object.column, error_ms: judgment === 'miss' ? null : errorDelta, tail_error_ms: tailDelta, judgment, section: Math.min(SECTION_COUNT - 1, Math.floor(index / sectionSize)) });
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
      String(chart.artist || ''), String(chart.title || '未命名 Mania 谱面'),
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

  function resultCard(chart, playerEvents, ghostEvents, rate = 1, playedAt = new Date().toISOString(), inputOffsetMs = 0, songId = '') {
    const playerReplay = normalizeReplayEvents(playerEvents, 0);
    const ghostReplay = normalizeReplayEvents(ghostEvents, 0);
    const offset = Number.isFinite(inputOffsetMs) ? inputOffsetMs : 0;
    const player = align(chart, playerReplay, Infinity, offset);
    const ghost = align(chart, ghostReplay);
    return {
      schema_version: 1,
      title: `${chart.title} · ${chart.difficulty}`,
      chart_id: chartIdentity(chart),
      song_id: songId,
      chart: { title: chart.title, artist: chart.artist || '', difficulty: chart.difficulty, keys: chart.keys, objects: chart.objects.length, duration_ms: chart.duration_ms },
      rate: Number(rate),
      practice: true,
      timing_offset_ms: offset,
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
      chartSelect: $('chart-select'), chartFile: $('chart-file'), editChart: $('edit-chart-link'), ghostSelect: $('ghost-select'), replayFile: $('replay-file'), rate: $('rate'), rateOutput: $('rate-output'), start: $('start-button'), pause: $('pause-button'), restart: $('restart-button'), chartTitle: $('chart-title'), chartDetails: $('chart-details'), ghostStatus: $('ghost-status'), visible: $('ghost-visible'), stage: $('stage'), laneButtons: $('lane-buttons'), raceState: $('race-state'), progress: $('progress-label'), keyHint: $('key-hint'), scoreGap: $('score-gap'), playerScore: $('player-score'), ghostScore: $('ghost-score'), comboGap: $('combo-gap'), combo: $('combo-value'), accuracy: $('accuracy-value'), mean: $('mean-value'), histogram: $('histogram'), sections: $('sections'), exportJson: $('export-json'), exportHtml: $('export-html'), notice: $('notice'), timelineTrack: $('timeline-track'), timeline: $('timeline-position'), positionReadout: $('position-readout'), rangeLabel: $('clip-range-label'), pointA: $('point-a'), pointB: $('point-b'), markA: $('mark-a'), markB: $('mark-b'), nudgeABack: $('nudge-a-back'), nudgeAForward: $('nudge-a-forward'), nudgeBBack: $('nudge-b-back'), nudgeBForward: $('nudge-b-forward'), clearClip: $('clear-clip'), loop: $('loop-enabled'), clipName: $('clip-name'), saveClip: $('save-clip'), savedClips: $('saved-clips'), loadSavedClip: $('load-saved-clip'), roundNumber: $('round-number'), roundStats: $('round-stats'), roundDelta: $('round-delta'), retrySong: $('retry-song'), retryClip: $('retry-clip'), exitLoop: $('exit-loop'), scoreHistoryLink: $('score-history-link'), returnLibrary: $('return-library'), audio: $('chart-audio'), audioRow: $('audio-row'), lyricsPanel: $('lyrics-panel'), lyricsVisible: $('lyrics-visible'), lyricsCurrent: $('lyrics-current'), lyricsNext: $('lyrics-next'), lyricsOffsetControls: $('lyrics-offset-controls'), lyricsOffset: $('lyrics-offset'), saveLyricsOffset: $('save-lyrics-offset')
    };
    if (!els.stage) return;
    const ctx = els.stage.getContext('2d');
    const sectionPractice = root.SectionPractice || (typeof require === 'function' ? require('../section_practice/state.js') : null);
    const practiceClock = root.PracticeSpeedClock || (typeof require === 'function' ? require('../practice_speed/clock.js') : null);
    const playlistParams = new URLSearchParams(root.location?.search || '');
    const playlistId = playlistParams.get('playlist_id') || '';
    const playlistIndex = Number(playlistParams.get('playlist_index'));
    let returnLibraryUrl = '';
    const libraryUrlParam = playlistParams.get('library_url') || '';
    if (libraryUrlParam) {
      try {
        const library = new URL(libraryUrlParam, root.location?.href || 'http://localhost/');
        if (['http:', 'https:'].includes(library.protocol)) returnLibraryUrl = library.href;
      } catch (_) {}
    }
    const playlist = {
      active: Boolean(playlistId), id: playlistId, index: Number.isInteger(playlistIndex) && playlistIndex >= 0 ? playlistIndex : 0,
      libraryUrl: playlistParams.get('library_url') || '', items: [], rows: [], currentItem: null,
      audioUrl: playlistParams.get('audio') || '', autoAdvance: false, ready: false, loading: false,
      switching: false, countdownTimer: 0, countdownRemaining: 0
    };
    const state = { chart: null, ghost: null, playerEvents: [], clock: -APPROACH_MS, timingOffsetMs: 0, keybindings: [...DEFAULT_KEY_LABELS], timingReady: false, starting: false, running: false, paused: false, done: false, lastFrame: 0, fileReplay: null, raf: 0, pressed: new Map(), completedResult: null, completedReplay: null, audioUrl: playlistParams.get('audio') || '', lyrics: { songId: '', lines: [], offsetMs: 0, request: 0 }, playlist, practice: { startMs: 0, endMs: 10000, playheadMs: 0, round: 0, previous: null, current: null, timer: 0, looping: true, stopAfterRound: false, audioStarted: false, audioAnchorPending: false, audioAnchorSeconds: 0, audioAnchorChartMs: 0, chartSlice: null } };
    let audioCtx;

    const playlistPanel = doc.createElement('section');
    playlistPanel.className = 'playlist-round-result';
    playlistPanel.hidden = true;
    playlistPanel.setAttribute('aria-live', 'polite');
    const playlistProgress = doc.createElement('p');
    const playlistStatus = doc.createElement('p');
    const playlistPreferenceLabel = doc.createElement('label');
    playlistPreferenceLabel.className = 'playlist-auto-advance';
    const playlistPreference = doc.createElement('input');
    playlistPreference.type = 'checkbox';
    playlistPreference.checked = false;
    playlistPreferenceLabel.append(playlistPreference, doc.createTextNode('完成后 5 秒倒计时自动续玩'));
    const playlistActions = doc.createElement('div');
    playlistActions.className = 'round-actions';
    const playlistNext = doc.createElement('button');
    playlistNext.type = 'button';
    const playlistExit = doc.createElement('button');
    playlistExit.type = 'button';
    const playlistCancel = doc.createElement('button');
    playlistCancel.type = 'button';
    playlistCancel.hidden = true;
    playlistActions.append(playlistNext, playlistExit, playlistCancel);
    playlistPanel.append(playlistProgress, playlistPreferenceLabel, playlistStatus, playlistActions);
    doc.getElementById('round-result')?.appendChild(playlistPanel);

    function notice(message = '', isError = false) { els.notice.textContent = message; els.notice.style.color = isError ? 'var(--red)' : 'var(--amber)'; }
    function showLibraryReturn(show) {
      if (!els.returnLibrary) return;
      if (returnLibraryUrl) els.returnLibrary.href = returnLibraryUrl;
      els.returnLibrary.hidden = !show || !returnLibraryUrl || state.playlist.active;
    }
    function showScoreHistory(result = null) {
      if (!els.scoreHistoryLink) return;
      els.scoreHistoryLink.hidden = !result;
      if (!result) return;
      const params = new URLSearchParams({
        song_id: result.song_id || result.chart?.title || result.chart_id,
        difficulty: result.chart?.difficulty || ''
      });
      els.scoreHistoryLink.href = `/score-history/?${params}`;
    }
    function setStatus(message, kind = '') { els.ghostStatus.textContent = message; els.ghostStatus.className = `status ${kind}`; }
    function playlistApiUrl(path) {
      const library = new URL(state.playlist.libraryUrl, root.location?.href || 'http://localhost/');
      if (!['http:', 'https:'].includes(library.protocol)) throw new Error('歌库地址无效，无法读取歌单资源。');
      return new URL(path, library.origin).toString();
    }
    function playlistAssetUrl(endpoint, path, chartIndex) {
      const url = new URL(playlistApiUrl(endpoint));
      url.searchParams.set('path', path);
      if (Number.isInteger(chartIndex)) url.searchParams.set('chart_index', String(chartIndex));
      return url.toString();
    }
    async function responseJson(url, message) {
      const response = await root.fetch(url, { cache: 'no-store' });
      if (!response.ok) throw new Error(`${message}（HTTP ${response.status}）。`);
      return response.json();
    }
    function playlistRowFor(item, rows) {
      return rows.find(row => row.chart_path === item.chart_path && (row.chart_index ?? null) === (item.chart_index ?? null));
    }
    function probePlaylistAudio(url) {
      if (els.audio.canPlayType && typeof doc.createElement('audio').load !== 'function') return Promise.resolve();
      return new Promise((resolve, reject) => {
        const probe = doc.createElement('audio');
        let settled = false;
        const finishProbe = error => {
          if (settled) return;
          settled = true;
          root.clearTimeout(timeout);
          probe.removeAttribute('src');
          probe.load();
          if (error) reject(error);
          else resolve();
        };
        const timeout = root.setTimeout(() => finishProbe(new Error('音频无法在播放器中解码，请检查音频文件。')), 15000);
        probe.preload = 'metadata';
        probe.addEventListener('loadedmetadata', () => finishProbe(), { once: true });
        probe.addEventListener('error', () => finishProbe(new Error('音频无法在播放器中解码，请检查音频文件。')), { once: true });
        probe.src = url;
        probe.load();
        if (probe.readyState >= 1) finishProbe();
      });
    }
    async function preflightPlaylistItem(item, rows) {
      const row = playlistRowFor(item, rows);
      if (!row || !row.audio_exists || !row.audio_path) throw new Error(`${item.title || '歌曲'} — ${item.difficulty || '未命名难度'} 缺少谱面或音频资源。`);
      const chartUrl = playlistAssetUrl('/api/chart', row.chart_path, row.chart_index);
      const audioUrl = playlistAssetUrl('/api/audio', row.audio_path);
      const [chartResponse, audioResponse] = await Promise.all([
        root.fetch(chartUrl, { cache: 'no-store' }),
        root.fetch(audioUrl, { headers: { Range: 'bytes=0-0' }, cache: 'no-store' })
      ]);
      if (!chartResponse.ok) throw new Error(`${item.title || '歌曲'} — ${item.difficulty || '未命名难度'} 的谱面资源不可用。`);
      if (!audioResponse.ok) throw new Error(`${item.title || '歌曲'} — ${item.difficulty || '未命名难度'} 的音频资源不可用。`);
      const chartText = await chartResponse.text();
      const parsed = parseOsu(chartText);
      const target = makeTarget(parsed);
      if (target.keys !== parsed.keys || !target.events.some(event => event.action === 'down')) throw new Error(`${item.title || '歌曲'} 的谱面无法开始游玩。`);
      await probePlaylistAudio(audioUrl);
      return { row, chartText, chartUrl, audioUrl };
    }
    function setPlaylistAudio(url) {
      state.playlist.audioUrl = url;
      state.audioUrl = url;
      els.audio.pause();
      els.audio.muted = false;
      els.audio.src = url;
      els.audio.load();
      els.audioRow.hidden = false;
    }
    function setStartAvailability() {
      if (state.playlist.active && (!state.playlist.ready || state.playlist.switching)) {
        els.start.disabled = true;
        return;
      }
      els.start.disabled = !state.timingReady || !state.chart || !state.ghost || state.running;
    }
    function playlistNextItem(items = state.playlist.items) {
      return items[state.playlist.index + 1] || null;
    }
    function cancelPlaylistCountdown(message = '') {
      if (state.playlist.countdownTimer) root.clearTimeout(state.playlist.countdownTimer);
      state.playlist.countdownTimer = 0;
      state.playlist.countdownRemaining = 0;
      playlistCancel.hidden = true;
      if (message) playlistStatus.textContent = message;
    }
    function renderPlaylistResult() {
      if (!state.playlist.active || !state.playlist.currentItem) {
        playlistPanel.hidden = true;
        return;
      }
      playlistPanel.hidden = false;
      const item = state.playlist.currentItem;
      const title = item.title || state.chart?.title || '歌曲';
      const difficulty = item.difficulty || state.chart?.difficulty || '';
      playlistProgress.textContent = `歌单进度 ${state.playlist.index + 1} / ${state.playlist.items.length} · ${title}${difficulty ? ` · ${difficulty}` : ''}`;
      playlistNext.textContent = '播放下一首';
      playlistNext.disabled = !state.done || !playlistNextItem() || state.playlist.switching;
      playlistExit.textContent = '退出歌单';
      playlistExit.disabled = state.playlist.switching;
      playlistCancel.textContent = '取消倒计时';
      if (!playlistNextItem()) {
        cancelPlaylistCountdown('已到歌单末尾。');
      } else if (!state.playlist.countdownTimer && !state.playlist.switching) {
        playlistStatus.textContent = state.playlist.autoAdvance ? '自动续玩已开启。' : '自动续玩已关闭，可手动播放下一首。';
      }
    }
    function schedulePlaylistCountdown() {
      if (!state.playlist.active || !state.done || state.playlist.switching || !state.playlist.autoAdvance || !playlistNextItem()) return;
      cancelPlaylistCountdown();
      state.playlist.countdownRemaining = 5;
      playlistCancel.hidden = false;
      const tick = () => {
        state.playlist.countdownTimer = 0;
        if (!state.playlist.active || state.playlist.switching) return;
        if (state.playlist.countdownRemaining <= 0) {
          playlistStatus.textContent = '正在准备下一首…';
          advancePlaylist();
          return;
        }
        playlistStatus.textContent = `自动续玩将在 ${state.playlist.countdownRemaining} 秒后开始。`;
        state.playlist.countdownRemaining -= 1;
        state.playlist.countdownTimer = root.setTimeout(tick, 1000);
      };
      tick();
    }
    async function loadPlaylistContext() {
      const [playlistData, libraryData, preferences] = await Promise.all([
        responseJson(playlistApiUrl(`/api/playlists/${encodeURIComponent(state.playlist.id)}`), '无法读取歌单'),
        responseJson(playlistApiUrl('/api/library'), '无法读取曲库'),
        responseJson(playlistApiUrl('/api/playlists'), '无法读取歌单设置')
      ]);
      const items = Array.isArray(playlistData.items) ? playlistData.items : [];
      const rows = Array.isArray(libraryData.rows) ? libraryData.rows : [];
      if (!items.length) throw new Error('歌单没有歌曲，请回到曲库添加谱面后重试。');
      if (state.playlist.index >= items.length) throw new Error('当前歌曲序号已超出歌单范围，请回到曲库重新启动。');
      state.playlist.items = items;
      state.playlist.rows = rows;
      state.playlist.currentItem = items[state.playlist.index];
      state.playlist.autoAdvance = preferences.auto_advance === true;
      playlistPreference.checked = state.playlist.autoAdvance;
      state.playlist.libraryUrl = state.playlist.libraryUrl || root.location.origin;
      renderPlaylistResult();
      const resources = await preflightPlaylistItem(state.playlist.currentItem, rows);
      setPlaylistAudio(resources.audioUrl);
      state.practice.looping = false;
      state.practice.stopAfterRound = false;
      els.loop.checked = false;
      els.loop.disabled = true;
      els.ghostSelect.value = 'target';
      const loaded = await loadChartText(resources.chartText, state.playlist.currentItem.title || resources.row.title || '歌单曲目', resources.chartUrl, { autoStart: false });
      if (!loaded) throw new Error('谱面无法载入，请检查曲库中的资源。');
      state.practice.looping = false;
      state.practice.stopAfterRound = false;
      els.loop.checked = false;
      els.loop.disabled = true;
      setClipRange(0, state.chart.duration_ms);
      setPlaylistAudio(resources.audioUrl);
      state.playlist.ready = true;
      setStartAvailability();
      renderPlaylistResult();
      if (playlistParams.get('autostart') === '1') {
        state.playlist.pendingAutostart = true;
        startPlaylistWhenReady();
      }
      loadLyrics(state.playlist.currentItem.song_id);
    }
    function startPlaylistWhenReady() {
      if (!state.playlist.pendingAutostart || !state.playlist.ready || !state.timingReady || state.playlist.switching) return;
      state.playlist.pendingAutostart = false;
      start();
    }
    async function persistPlaylistPreference() {
      const previous = state.playlist.autoAdvance;
      const enabled = playlistPreference.checked;
      if (!enabled) cancelPlaylistCountdown('自动续玩已关闭。');
      try {
        const response = await root.fetch(playlistApiUrl('/api/playlists/preferences'), {
          method: 'PATCH', headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ auto_advance: enabled })
        });
        if (!response.ok) throw new Error(`保存自动续玩设置失败（HTTP ${response.status}）。`);
        const preferences = await response.json();
        state.playlist.autoAdvance = preferences.auto_advance === true;
        playlistPreference.checked = state.playlist.autoAdvance;
        renderPlaylistResult();
        if (state.playlist.autoAdvance) schedulePlaylistCountdown();
      } catch (error) {
        state.playlist.autoAdvance = previous;
        playlistPreference.checked = previous;
        if (previous && state.done) schedulePlaylistCountdown();
        playlistStatus.textContent = error.message;
      }
    }
    async function advancePlaylist() {
      const nextIndex = state.playlist.index + 1;
      const item = state.playlist.items[nextIndex];
      if (!state.playlist.active || !state.done || !item || state.playlist.switching) return;
      cancelPlaylistCountdown();
      state.playlist.switching = true;
      state.playlist.ready = false;
      setStartAvailability();
      renderPlaylistResult();
      playlistStatus.textContent = '正在检查下一首的谱面和音频…';
      let failure = '';
      try {
        const resources = await preflightPlaylistItem(item, state.playlist.rows);
        state.playlist.ready = false;
        const loaded = await loadChartText(resources.chartText, item.title || resources.row.title || '歌单曲目', resources.chartUrl, { autoStart: false });
        if (!loaded) throw new Error('下一首谱面无法载入，请回到曲库检查资源。');
        state.playlist.index = nextIndex;
        state.playlist.currentItem = item;
        state.playlist.ready = true;
        state.practice.looping = false;
        state.practice.stopAfterRound = false;
        els.loop.checked = false;
        els.loop.disabled = true;
        setClipRange(0, state.chart.duration_ms);
        setPlaylistAudio(resources.audioUrl);
        setStartAvailability();
        renderPlaylistResult();
        loadLyrics(item.song_id);
      } catch (error) {
        failure = `下一首暂时无法播放：${error.message} 请回到曲库检查或移除该项目。`;
        state.playlist.pendingAutostart = false;
        state.playlist.ready = Boolean(state.chart && state.ghost);
        setStartAvailability();
        setStatus(failure, 'error');
        notice(failure, true);
      } finally {
        state.playlist.switching = false;
        setStartAvailability();
        renderPlaylistResult();
        if (failure) {
          state.playlist.pendingAutostart = false;
          playlistStatus.textContent = failure;
        } else {
          state.playlist.pendingAutostart = true;
          startPlaylistWhenReady();
        }
      }
    }
    function exitPlaylist() {
      cancelPlaylistCountdown();
      state.playlist.pendingAutostart = false;
      const library = new URL(state.playlist.libraryUrl, root.location?.href || 'http://localhost/');
      root.location.href = library.toString();
    }
    function formatScore(value) { return Math.round(value).toLocaleString(); }
    function signed(value) { return value == null ? '—' : `${value >= 0 ? '+' : ''}${Math.round(value)} ms`; }
    function rate() { return Number(els.rate.value); }
    function setAudioRate() {
      els.audio.playbackRate = rate();
      if ('preservesPitch' in els.audio) els.audio.preservesPitch = true;
      if ('mozPreservesPitch' in els.audio) els.audio.mozPreservesPitch = true;
      if ('webkitPreservesPitch' in els.audio) els.audio.webkitPreservesPitch = true;
    }
    function sampleWallTime(eventTime) {
      const now = root.performance?.now?.() ?? 0;
      return Number.isFinite(eventTime) && Math.abs(eventTime - now) < 60000 ? eventTime : now;
    }
    function chartTimeAt(wallTime) {
      if (state.paused || !state.lastFrame) return state.clock;
      if (state.practice.audioStarted && !state.practice.audioAnchorPending && !els.audio.paused && !els.audio.seeking) {
        const now = root.performance?.now?.() ?? wallTime;
        const audioTime = els.audio.currentTime + ((wallTime - now) * rate()) / 1000;
        return practiceClock.chartMsAtAudioTime(audioTime, state.practice.audioAnchorSeconds, state.practice.audioAnchorChartMs);
      }
      return practiceClock.chartMsAtWallTime(wallTime, state.lastFrame, state.clock, rate());
    }
    function anchorAudio(chartMs, audioSeconds = els.audio.currentTime) {
      state.practice.audioAnchorSeconds = audioSeconds;
      state.practice.audioAnchorChartMs = chartMs;
    }
    function rateLabel(value = rate()) { return `${Number(value).toFixed(2)}×`; }
    function formatTime(milliseconds) {
      const value = Math.max(0, Number(milliseconds) || 0);
      const minutes = Math.floor(value / 60000);
      const seconds = Math.floor(value / 1000) % 60;
      const tenths = Math.floor(value / 100) % 10;
      return `${String(minutes).padStart(2, '0')}:${String(seconds).padStart(2, '0')}.${tenths}`;
    }
    function lyricTimeMs() {
      if (state.practice.audioStarted && state.paused) {
        const audioSeconds = practiceClock.audioTimeAtChartMs(state.clock, state.practice.audioAnchorSeconds, state.practice.audioAnchorChartMs);
        if (Number.isFinite(audioSeconds)) return audioSeconds * 1000;
      }
      // Muted countdown playback also has a media clock, before audioStarted is set.
      if ((state.running || state.practice.audioStarted) && !els.audioRow.hidden && Number.isFinite(els.audio.currentTime)) return els.audio.currentTime * 1000;
      return state.clock + (state.chart?.origin_ms || 0);
    }
    function renderLyrics() {
      if (!els.lyricsPanel) return;
      const hasLyrics = state.lyrics.lines.length > 0;
      els.lyricsPanel.hidden = !hasLyrics;
      if (!hasLyrics) return;
      const time = lyricTimeMs();
      const { current, next } = lyricsAtTime(state.lyrics.lines, time, state.lyrics.offsetMs);
      els.lyricsCurrent.textContent = current ? current.text : '等待歌词…';
      els.lyricsNext.textContent = next ? `下一句：${next.text}` : '下一句：—';
      els.lyricsCurrent.hidden = !els.lyricsVisible.checked;
      els.lyricsNext.hidden = !els.lyricsVisible.checked;
      els.lyricsOffsetControls.hidden = !state.paused;
      els.lyricsOffset.value = String(state.lyrics.offsetMs);
    }
    async function loadLyrics(requestedSongId) {
      const songId = resolveLyricsSongId(requestedSongId, root.location?.search || '');
      const request = ++state.lyrics.request;
      state.lyrics.songId = songId;
      state.lyrics.lines = [];
      state.lyrics.offsetMs = 0;
      renderLyrics();
      if (!songId) return;
      try {
        const response = await root.fetch(`/api/lyrics?song_id=${encodeURIComponent(songId)}`, { cache: 'no-store' });
        if (!response.ok) throw new Error('读取歌词失败');
        const payload = await response.json();
        if (request !== state.lyrics.request) return;
        state.lyrics.lines = Array.isArray(payload.lines) ? payload.lines : [];
        state.lyrics.offsetMs = Number(payload.lyrics?.offset_ms) || 0;
        renderLyrics();
      } catch (_) {
        if (request === state.lyrics.request) renderLyrics();
      }
    }
    async function saveLyricsOffset() {
      if (!state.paused || !state.lyrics.songId) return;
      const offset = Number(els.lyricsOffset.value);
      if (!Number.isInteger(offset) || offset < -10000 || offset > 10000) { notice('歌词偏移必须是 −10000 至 +10000 的整数毫秒。', true); return; }
      try {
        const response = await root.fetch('/api/lyrics', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ song_id: state.lyrics.songId, offset_ms: offset }) });
        if (!response.ok) throw new Error('保存歌词偏移失败');
        state.lyrics.offsetMs = offset;
        notice(`已保存歌词偏移：${offset >= 0 ? '+' : ''}${offset} ms。`);
        renderLyrics();
      } catch (error) { notice(error.message, true); }
    }
    function readClipStore() {
      try {
        const saved = JSON.parse(root.localStorage.getItem(CLIP_STORAGE_KEY) || '{}');
        return { clips: saved.clips || {}, last: saved.last || {} };
      } catch (_) { return { clips: {}, last: {} }; }
    }
    function writeClipStore(store) {
      try { root.localStorage.setItem(CLIP_STORAGE_KEY, JSON.stringify(store)); return true; }
      catch (_) { return false; }
    }
    function clipsForCurrentChart() {
      if (!state.chart) return [];
      return readClipStore().clips[chartIdentity(state.chart)] || [];
    }
    function renderSavedClips(selectedId = '') {
      if (!state.chart || !els.savedClips) return;
      const clips = clipsForCurrentChart();
      els.savedClips.replaceChildren();
      if (!clips.length) {
        const empty = doc.createElement('option'); empty.value = ''; empty.textContent = '暂无保存的片段';
        els.savedClips.appendChild(empty);
        els.loadSavedClip.disabled = true;
        return;
      }
      for (const clip of clips) {
        const option = doc.createElement('option');
        option.value = clip.id;
        option.textContent = `${clip.name} · ${formatTime(clip.start_ms)}–${formatTime(clip.end_ms)} · ${Number(clip.rate).toFixed(2)}×`;
        els.savedClips.appendChild(option);
      }
      if (selectedId && clips.some(clip => clip.id === selectedId)) els.savedClips.value = selectedId;
      els.loadSavedClip.disabled = !els.savedClips.value;
    }
    function clearRoundResult() {
      state.practice.round = 0;
      state.practice.previous = null;
      state.practice.current = null;
      els.roundNumber.textContent = '尚未完成';
      els.roundStats.textContent = '完成一轮后显示片段判定。';
      els.roundDelta.textContent = '准确率、漏键与最高连击变化会与上一轮对照。';
      els.retrySong.disabled = true;
      els.retryClip.disabled = true;
      showScoreHistory();
      showLibraryReturn(false);
    }
    function renderTimeline() {
      if (!state.chart || !els.timeline) return;
      const duration = Math.max(1, state.chart.duration_ms);
      const start = state.practice.startMs;
      const end = state.practice.endMs;
      const position = Math.max(0, Math.min(duration, state.practice.playheadMs));
      els.timeline.max = String(duration);
      els.timeline.value = String(Math.min(duration, position));
      els.timeline.disabled = state.running && !state.paused;
      els.markA.disabled = state.running;
      els.markB.disabled = state.running;
      els.nudgeABack.disabled = state.running;
      els.nudgeAForward.disabled = state.running;
      els.nudgeBBack.disabled = state.running;
      els.nudgeBForward.disabled = state.running;
      els.clearClip.disabled = state.running;
      els.pointA.textContent = `A ${formatTime(start)}`;
      els.pointB.textContent = `B ${formatTime(end)}`;
      els.rangeLabel.textContent = `练习片段 ${formatTime(start)}–${formatTime(end)}`;
      els.positionReadout.textContent = `播放位置 ${formatTime(position)}`;
      els.timelineTrack.style.setProperty('--a', `${(start / duration) * 100}%`);
      els.timelineTrack.style.setProperty('--b', `${(end / duration) * 100}%`);
      els.savedClips.disabled = state.running || !clipsForCurrentChart().length;
      els.loadSavedClip.disabled = state.running || !els.savedClips.value || !clipsForCurrentChart().length;
      els.exitLoop.disabled = !state.practice.looping;
    }
    function resetClipRange() {
      const defaults = sectionPractice.clampRange(0, Math.min(10000, state.chart.duration_ms), state.chart.duration_ms);
      state.practice.startMs = defaults.start_ms;
      state.practice.endMs = defaults.end_ms;
      state.practice.playheadMs = defaults.start_ms;
      state.clock = defaults.start_ms - COUNTDOWN_MS;
      state.practice.chartSlice = null;
      state.practice.audioStarted = false;
      els.clipName.value = '难点片段';
      clearRoundResult();
      const store = readClipStore();
      const chartId = chartIdentity(state.chart);
      const lastId = store.last[chartId];
      const saved = (store.clips[chartId] || []).find(clip => clip.id === lastId);
      if (saved) restoreClip(saved, false);
      else renderSavedClips();
      els.loop.checked = state.practice.looping;
      const isSectionPracticeAudio = state.chart.sourceUrl && state.chart.sourceUrl.includes('loop-study.osu');
      if (isSectionPracticeAudio) {
        els.audio.src = '/section-practice/fixtures/loop-study.wav';
        els.audioRow.hidden = false;
      } else if (state.audioUrl) {
        els.audio.src = state.audioUrl;
        els.audio.load();
        els.audioRow.hidden = false;
      } else {
        els.audio.pause();
        els.audio.muted = false;
        els.audio.removeAttribute('src');
        els.audio.load();
        els.audioRow.hidden = true;
      }
      renderTimeline();
    }
    function clearJudgementAnalysis() {
      root.sessionStorage.removeItem(JUDGEMENT_ANALYSIS_KEY);
      const analysisButton = doc.getElementById('judgement-analysis');
      if (analysisButton) analysisButton.hidden = true;
    }
    function restoreJudgementAnalysisButton() {
      const analysisButton = doc.getElementById('judgement-analysis');
      if (!analysisButton) return;
      try {
        const stored = root.sessionStorage.getItem(JUDGEMENT_ANALYSIS_KEY);
        const run = stored ? JSON.parse(stored) : null;
        const valid = run?.schema_version === 1 && run.chart && Array.isArray(run.records);
        if (!valid && stored) root.sessionStorage.removeItem(JUDGEMENT_ANALYSIS_KEY);
        analysisButton.hidden = !valid;
      } catch (_) {
        root.sessionStorage.removeItem(JUDGEMENT_ANALYSIS_KEY);
        analysisButton.hidden = true;
      }
    }
    function clearChartHandoff() {
      const location = root.location;
      if (!location?.hash?.startsWith('#osu=')) return;
      const cleanUrl = `${location.pathname || '/'}${location.search || ''}`;
      if (root.history?.replaceState) root.history.replaceState(null, '', cleanUrl);
    }
    function setClipRange(start, end) {
      clearJudgementAnalysis();
      if (state.practice.timer) { clearTimeout(state.practice.timer); state.practice.timer = 0; els.start.disabled = false; }
      const range = sectionPractice.clampRange(start, end, state.chart.duration_ms);
      state.practice.startMs = range.start_ms;
      state.practice.endMs = range.end_ms;
      state.practice.playheadMs = range.start_ms;
      state.practice.chartSlice = null;
      state.practice.audioAnchorPending = false;
      state.done = false;
      state.playerEvents = [];
      state.completedResult = null;
      state.completedReplay = null;
      els.exportJson.disabled = true; els.exportHtml.disabled = true;
      els.rate.disabled = false;
      els.start.disabled = !state.chart || !state.ghost;
      if (!state.running) { state.clock = state.practice.startMs - COUNTDOWN_MS; els.raceState.textContent = '准备就绪'; }
      clearRoundResult();
      renderTimeline();
      renderLyrics();
      updateMetrics();
      draw();
    }
    function restoreClip(clip, remember = true) {
      setClipRange(clip.start_ms, clip.end_ms);
      els.clipName.value = clip.name || '难点片段';
      els.rate.value = String(nearestPracticeRate(clip.rate || 1));
      els.rateOutput.value = rateLabel();
      const store = readClipStore();
      const chartId = chartIdentity(state.chart);
      if (remember) { store.last[chartId] = clip.id; writeClipStore(store); }
      renderSavedClips(clip.id);
      notice(`已打开“${clip.name}”：${formatTime(clip.start_ms)}–${formatTime(clip.end_ms)}，速度 ${Number(clip.rate).toFixed(2)}×。`);
    }
    function selectedChartSlice() {
      if (state.practice.chartSlice) return state.practice.chartSlice;
      const start = state.practice.startMs;
      const end = state.practice.endMs;
      const objects = state.chart.objects.filter(object => object.time_ms >= start && object.time_ms < end).map(object => ({ ...object, time_ms: object.time_ms - start, end_time_ms: Math.max(object.time_ms, Math.min(object.end_time_ms, end)) - start }));
      state.practice.chartSlice = { ...state.chart, duration_ms: end - start, objects };
      return state.practice.chartSlice;
    }
    function eventsForClip(events) {
      const start = state.practice.startMs;
      const end = state.practice.endMs;
      return events.filter(event => event.time_ms >= start - HIT_WINDOW && event.time_ms <= end + HIT_WINDOW).map(event => ({ ...event, time_ms: event.time_ms - start }));
    }
    function liveClipAlign(events, throughMs) {
      const offset = events === state.ghost?.events ? 0 : state.timingOffsetMs;
      return align(selectedChartSlice(), eventsForClip(events), throughMs, offset);
    }

    function readKeybindings(value) {
      if (!Array.isArray(value) || value.length !== DEFAULT_KEY_LABELS.length) throw new Error('已保存的按键布局无效');
      const labels = value.map(key => typeof key === 'string' && key.length === 1 ? key.toUpperCase() : '');
      if (labels.some(key => !key) || new Set(labels).size !== labels.length) throw new Error('已保存的按键布局无效');
      return labels;
    }

    async function refreshPlayerSettings() {
      const response = await root.fetch('/api/settings', { cache: 'no-store' });
      if (!response.ok) throw new Error('读取玩家设置失败');
      const settings = await response.json();
      if (!Number.isFinite(settings.timing_offset_ms)) throw new Error('输入偏移设置无效');
      state.timingOffsetMs = settings.timing_offset_ms;
      state.keybindings = readKeybindings(settings.keybindings);
      if (state.chart) buildLanes();
      const label = doc.getElementById('timing-offset-label');
      if (label) label.textContent = `当前输入偏移：${state.timingOffsetMs >= 0 ? '+' : '−'}${Math.abs(state.timingOffsetMs).toFixed(1)} ms`;
      updateMetrics();
    }

    async function loadTimingSettings() {
      try {
        await refreshPlayerSettings();
      } catch (_) {
        state.timingOffsetMs = 0;
        state.keybindings = [...DEFAULT_KEY_LABELS];
        notice('无法读取已保存的玩家设置，本轮将使用默认键位和输入偏移 0 ms。', true);
      } finally {
        state.timingReady = true;
        const label = doc.getElementById('timing-offset-label');
        if (label) label.textContent = `当前输入偏移：${state.timingOffsetMs >= 0 ? '+' : '−'}${Math.abs(state.timingOffsetMs).toFixed(1)} ms`;
        if (state.chart) buildLanes();
        updateMetrics();
        setStartAvailability();
        startPlaylistWhenReady();
      }
    }

    function setChartText(text, label, sourceUrl = '') {
      const chart = parseOsu(text);
      chart.source = label;
      chart.sourceUrl = sourceUrl;
      chart.sourceText = text;
      state.chart = chart;
      state.playerEvents = [];
      state.done = false;
      state.completedReplay = null;
      if (els.editChart) els.editChart.href = `/editor/#osu=${encodeChart(text)}`;
      renderMeta();
    }

    async function loadChartText(text, label, sourceUrl = '', options = {}) {
      const preserveJudgementAnalysis = options.preserveJudgementAnalysis === true
        ? root.sessionStorage.getItem(JUDGEMENT_ANALYSIS_KEY)
        : null;
      resetRace();
      state.chart = null;
      state.ghost = null;
      els.start.disabled = true;
      setStatus('正在载入本地谱面…');
      try {
        setChartText(text, label, sourceUrl);
        await resolveGhost();
        applyRequestedPracticeRange();
        const queryAutostart = !state.playlist.active && new URLSearchParams(root.location?.search || '').get('autostart') === '1';
        if (options.autoStart ?? queryAutostart) start();
        const loaded = Boolean(state.chart && state.ghost);
        if (loaded && preserveJudgementAnalysis !== null) {
          root.sessionStorage.setItem(JUDGEMENT_ANALYSIS_KEY, preserveJudgementAnalysis);
          restoreJudgementAnalysisButton();
        }
        return loaded;
      } catch (error) {
        setStatus(error.message, 'error'); notice(error.message, true);
        return false;
      }
    }

    async function loadChart(source, label) {
      resetRace();
      state.chart = null;
      state.ghost = null;
      els.start.disabled = true;
      setStatus('正在载入本地谱面…');
      try {
        const response = await fetch(source);
        if (!response.ok) throw new Error(`无法载入谱面（HTTP ${response.status}）。`);
        if (String(source).includes('/section-practice/fixtures/loop-study.osu')) els.ghostSelect.value = 'target';
        setChartText(await response.text(), label, source);
        await resolveGhost();
        applyRequestedPracticeRange();
      } catch (error) { setStatus(error.message, 'error'); notice(error.message, true); }
    }

    function renderMeta() {
      if (!state.chart) return;
      els.chartTitle.textContent = `${state.chart.artist ? `${state.chart.artist} — ` : ''}${state.chart.title}`;
      els.chartDetails.textContent = `${state.chart.difficulty} · ${state.chart.keys}K · ${state.chart.objects.length} 个音符 · ${Math.ceil(state.chart.duration_ms / 1000)} 秒`;
      resetClipRange();
      buildLanes();
      resizeCanvas();
      updateMetrics();
      draw();
    }

    function applyRequestedPracticeRange() {
      if (!state.chart) return;
      const params = new URLSearchParams(root.location?.search || '');
      const startMs = Number(params.get('clipStart'));
      const endMs = Number(params.get('clipEnd'));
      if (!Number.isFinite(startMs) || !Number.isFinite(endMs) || endMs <= startMs) return;
      setClipRange(startMs, endMs);
      const positionMs = Number(params.get('position'));
      if (Number.isFinite(positionMs)) {
        state.practice.playheadMs = Math.max(state.practice.startMs, Math.min(state.practice.endMs, positionMs));
        state.clock = state.practice.playheadMs;
        renderTimeline();
        renderLyrics();
        draw();
      }
      els.clipName.value = '结算失误片段';
      notice(`已定位到谱面 ${formatTime(state.practice.playheadMs)}，建议片段 ${formatTime(state.practice.startMs)}–${formatTime(state.practice.endMs)}。`);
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
          if (!response.ok) throw new Error('样例回放缺失，请导入本地回放或选择完美目标线。');
          state.ghost = parseReplay(await response.text(), state.chart.origin_ms);
          state.ghost.name = '样例回放';
        }
        if (state.ghost.keys !== state.chart.keys) throw new Error(`当前谱面为 ${state.chart.keys}K，与回放轨道数不一致。`);
        const downs = state.ghost.events.filter(event => event.action === 'down');
        if (!downs.length) throw new Error('回放中没有可对照的按键事件。');
        setStatus(`${state.ghost.name} · ${downs.length} 次按键`, 'ok');
        setStartAvailability();
        els.exitLoop.disabled = !state.practice.looping;
        notice('片段已就绪。开始后可使用轨道按键或点击屏幕按键。');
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
      const keyLayoutSummary = doc.getElementById('key-layout-summary');
      if (keyLayoutSummary) keyLayoutSummary.textContent = `当前轨道按键：${labels.join(' · ')}`;
      labels.forEach((label, column) => {
        const button = doc.createElement('button');
        button.className = 'lane-button'; button.type = 'button'; button.textContent = label;
        button.setAttribute('aria-label', `第 ${column + 1} 轨（${label}）`);
        button.addEventListener('pointerdown', event => {
          event.preventDefault();
          const inputId = `pointer:${event.pointerId}`;
          button.setPointerCapture(event.pointerId);
          hit(column, event.timeStamp, inputId);
          button.classList.add('active');
        });
        button.addEventListener('pointerup', event => { release(`pointer:${event.pointerId}`, event.timeStamp); button.classList.remove('active'); });
        button.addEventListener('pointercancel', event => { release(`pointer:${event.pointerId}`, event.timeStamp); button.classList.remove('active'); });
        els.laneButtons.appendChild(button);
      });
    }
    function laneLabels(keys) { return Array.from({ length: keys }, (_, i) => state.keybindings[i] || String(i + 1)); }

    function normalizeKeyboardKey(key) {
      const label = typeof key === 'string' && key.length === 1 ? key.toUpperCase() : '';
      return SHIFTED_PUNCTUATION[label] || label;
    }

    function resetRace() {
      clearJudgementAnalysis();
      cancelAnimationFrame(state.raf);
      clearTimeout(state.practice.timer); state.practice.timer = 0;
      els.audio.pause();
      els.audio.muted = false;
      state.running = false; state.paused = false; state.done = false; state.clock = -APPROACH_MS; state.lastFrame = 0; state.playerEvents = [];
      state.completedReplay = null;
      state.pressed.clear();
      state.practice.audioStarted = false;
      state.practice.audioAnchorPending = false;
      els.pause.disabled = true; els.pause.textContent = '暂停'; els.restart.disabled = true; els.rate.disabled = false;
      setStartAvailability();
      els.raceState.textContent = '准备就绪'; els.exportJson.disabled = true; els.exportHtml.disabled = true;
      renderLyrics();
      renderTimeline();
      updateMetrics(); draw();
    }

    async function start(restart = false, playerSettings = null) {
      if (!state.timingReady) { notice('正在读取已保存的输入偏移，请稍候。'); return; }
      if (!state.chart || !state.ghost) return;
      if (state.playlist.active && state.playlist.switching) return;
      if (!restart && state.running) return;
      if (state.starting) return;
      const chartAtStart = state.chart;
      const ghostAtStart = state.ghost;
      if (state.playlist.active && state.done) cancelPlaylistCountdown('已取消自动续玩倒计时。');
      clearJudgementAnalysis();
      state.starting = true;
      if (playerSettings) {
        state.timingOffsetMs = playerSettings.timingOffsetMs;
        state.keybindings = [...playerSettings.keybindings];
        buildLanes();
        const label = doc.getElementById('timing-offset-label');
        if (label) label.textContent = `当前输入偏移：${state.timingOffsetMs >= 0 ? '+' : '−'}${Math.abs(state.timingOffsetMs).toFixed(1)} ms`;
        updateMetrics();
      } else {
        try {
          await refreshPlayerSettings();
        } catch (_) {
          notice('无法刷新玩家设置，将使用最近一次读取的布局。', true);
        }
      }
      state.starting = false;
      if (!state.chart || !state.ghost || state.chart !== chartAtStart || state.ghost !== ghostAtStart) return;
      if (state.playlist.active && state.playlist.switching) return;
      clearTimeout(state.practice.timer); state.practice.timer = 0;
      state.practice.stopAfterRound = false;
      beginRound();
    }
    function beginRound(withCountdown = true) {
      showScoreHistory();
      showLibraryReturn(false);
      state.playerEvents = [];
      state.pressed.clear();
      state.completedResult = null;
      state.completedReplay = null;
      clearJudgementAnalysis();
      els.exportJson.disabled = true; els.exportHtml.disabled = true;
      els.rate.disabled = true;
      state.practice.round++;
      state.practice.audioStarted = false;
      state.practice.audioAnchorPending = false;
      if (!els.audioRow.hidden) {
        els.audio.muted = true;
        setAudioRate();
        els.audio.play().catch(() => notice('浏览器未能播放样例音频，仍可继续练习。', true));
      }
      state.clock = state.practice.startMs - (withCountdown ? COUNTDOWN_MS : 0);
      state.practice.playheadMs = state.practice.startMs;
      state.lastFrame = root.performance?.now?.() ?? 0;
      state.running = true; state.paused = false; state.done = false;
      els.start.disabled = true; els.pause.disabled = false; els.pause.textContent = '暂停'; els.restart.disabled = false;
      els.raceState.textContent = withCountdown ? `第 ${state.practice.round} 轮 · 倒计时` : `第 ${state.practice.round} 轮练习中`;
      notice(withCountdown ? `第 ${state.practice.round} 轮即将开始。` : `第 ${state.practice.round} 轮立即开始。`); updateMetrics(); renderLyrics(); renderTimeline(); draw();
      cancelAnimationFrame(state.raf);
      state.raf = requestAnimationFrame(frame);
    }
    function togglePause() {
      if (!state.running) return;
      const now = root.performance?.now?.() ?? state.lastFrame;
      if (!state.paused) {
        if (state.practice.audioStarted && !state.practice.audioAnchorPending && !els.audio.paused && !els.audio.seeking) {
          state.clock = practiceClock.chartMsAtAudioTime(els.audio.currentTime, state.practice.audioAnchorSeconds, state.practice.audioAnchorChartMs);
        } else {
          state.clock = chartTimeAt(now);
        }
        state.practice.playheadMs = Math.max(state.practice.startMs, Math.min(state.practice.endMs, state.clock));
      }
      state.paused = !state.paused;
      els.pause.textContent = state.paused ? '继续' : '暂停';
      els.raceState.textContent = state.paused ? '已暂停' : `第 ${state.practice.round} 轮练习中`;
      if (state.paused) els.audio.pause();
      else if (state.practice.audioStarted) {
        if (!state.practice.audioAnchorPending) anchorAudio(state.clock);
        els.audio.play().catch(() => {});
      }
      state.lastFrame = now;
      if (!state.paused) state.raf = requestAnimationFrame(frame);
      renderLyrics();
      renderTimeline();
      draw();
    }
    function finish() {
      state.running = false; state.done = true; state.clock = state.practice.endMs + HIT_WINDOW * 2;
      els.audio.pause();
      els.audio.muted = false;
      state.practice.audioStarted = false;
      state.practice.audioAnchorPending = false;
      els.raceState.textContent = `第 ${state.practice.round} 轮完成`;
      els.pause.disabled = true; els.pause.textContent = '暂停'; els.start.disabled = state.practice.looping && !state.practice.stopAfterRound; els.rate.disabled = false;
      state.pressed.clear();
      const summary = sectionPractice.withComparison(
        sectionPractice.summarizeRound(state.chart, state.playerEvents, state.practice.startMs, state.practice.endMs, (chart, events) => align(chart, events, Infinity, state.timingOffsetMs)),
        state.practice.previous
      );
      state.practice.current = { ...summary, round: state.practice.round };
      state.practice.previous = summary;
      renderRoundResult(state.practice.current);
      showLibraryReturn(true);
      const clipChart = selectedChartSlice();
      const songId = resolveLyricsSongId(state.playlist.currentItem?.song_id, root.location?.search);
      state.completedResult = resultCard(clipChart, eventsForClip(state.playerEvents), eventsForClip(state.ghost.events), rate(), undefined, state.timingOffsetMs, songId);
      showScoreHistory();
      state.completedReplay = {
        chart: state.chart,
        ghost: state.ghost,
        fileReplay: state.fileReplay,
        audioUrl: state.audioUrl,
        playlistItem: state.playlist.currentItem,
        rate: rate(),
        startMs: state.practice.startMs,
        endMs: state.practice.endMs,
        playerSettings: {
          timingOffsetMs: state.timingOffsetMs,
          keybindings: [...state.keybindings]
        }
      };
      const hasRun = state.practice.current.total > 0;
      const hasAnalysis = clipChart.objects.length > 0;
      els.exportJson.disabled = !hasRun; els.exportHtml.disabled = !hasRun;
      const analysisButton = doc.getElementById('judgement-analysis');
      if (analysisButton) {
        analysisButton.hidden = !hasAnalysis;
        if (hasAnalysis) {
          try {
            const ledger = root.JudgementLedger;
            if (!ledger || typeof ledger.captureRun !== 'function') throw new Error('逐键记录模块尚未载入。');
            const alignment = align(clipChart, eventsForClip(state.playerEvents), Infinity, state.timingOffsetMs);
            const analysis = ledger.captureRun(clipChart, alignment, state.timingOffsetMs, state.chart.sourceText || '', state.practice.startMs, state.completedResult.played_at);
            analysis.chart.duration_ms = state.chart.duration_ms;
            analysis.clip.end_ms = state.practice.endMs;
            root.sessionStorage.setItem(JUDGEMENT_ANALYSIS_KEY, JSON.stringify(analysis));
          } catch (error) {
            analysisButton.hidden = true;
            notice(`无法保存本局逐键分析：${error.message}`, true);
          }
        }
      }
      els.retrySong.disabled = !hasRun;
      els.retryClip.disabled = !hasRun;
      updateMetrics(); renderTimeline(); draw();
      if (root.fetch) {
        const completedResult = state.completedResult;
        root.fetch('/api/results', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ play: completedResult }) })
          .then(response => { if (!response.ok) throw new Error('本地记录保存失败'); return response.json(); })
          .then(payload => {
            if (state.completedResult !== completedResult || state.running) return;
            showScoreHistory(payload?.play || completedResult);
            if (!state.practice.looping) notice('本轮完成，成绩已保存到本机记录。');
          })
          .catch(() => { if (!state.practice.looping) notice('本轮完成；本地记录不可用，仍可导出成绩卡。', true); });
      } else if (!state.practice.looping) {
        notice('本轮完成。可重练片段或导出成绩卡。');
      }
      if (state.practice.looping && !state.practice.stopAfterRound) {
        els.start.disabled = true;
        notice(`第 ${state.practice.round} 轮完成，正在返回片段起点。`);
        state.practice.timer = root.setTimeout(() => { state.practice.timer = 0; if (state.practice.looping && !state.practice.stopAfterRound) beginRound(false); }, 0);
      } else {
        els.start.disabled = false;
        state.practice.stopAfterRound = false;
      }
      if (state.playlist.active) {
        renderPlaylistResult();
        schedulePlaylistCountdown();
      }
    }
    function frame(timestamp) {
      if (!state.running || state.paused) return;
      state.clock = practiceClock.chartMsAtWallTime(timestamp, state.lastFrame || timestamp, state.clock, rate());
      state.lastFrame = timestamp;
      if (state.clock >= state.practice.startMs && els.raceState.textContent.includes('倒计时')) {
        els.raceState.textContent = `第 ${state.practice.round} 轮练习中`;
      }
      if (state.clock >= state.practice.startMs && !state.practice.audioStarted && !els.audioRow.hidden) {
        state.practice.audioStarted = true;
        state.practice.audioAnchorPending = true;
        const audioStartSeconds = practiceClock.audioTimeAtChartMs(
          state.practice.startMs,
          (state.chart.origin_ms || 0) / 1000,
          0
        );
        els.audio.currentTime = audioStartSeconds;
        anchorAudio(state.practice.startMs, audioStartSeconds);
        state.clock = state.practice.startMs;
        state.lastFrame = timestamp;
        els.audio.muted = true;
        setAudioRate();
        if (els.audio.paused) els.audio.play().catch(() => { notice('浏览器未能播放样例音频，仍可继续练习。', true); });
        if (!els.audio.seeking && Math.abs(els.audio.currentTime - audioStartSeconds) < 0.05) {
          state.practice.audioAnchorPending = false;
          els.audio.muted = false;
        }
      }
      if (state.practice.audioStarted && !state.practice.audioAnchorPending && !els.audio.paused && !els.audio.seeking) {
        const audioClock = practiceClock.chartMsAtAudioTime(els.audio.currentTime, state.practice.audioAnchorSeconds, state.practice.audioAnchorChartMs);
        if (Math.abs(audioClock - state.clock) > 22) state.clock = audioClock;
      }
      state.practice.playheadMs = Math.max(state.practice.startMs, Math.min(state.practice.endMs, state.clock));
      // Keep the round open for the full late-release window on holds ending at B.
      const doneAt = state.practice.endMs + HIT_WINDOW * 2;
      if (state.clock >= doneAt) { finish(); return; }
      updateMetrics(); renderLyrics(); renderTimeline(); draw();
      state.raf = requestAnimationFrame(frame);
    }
    function hit(column, eventTime = root.performance?.now?.(), inputId = null) {
      if (!state.running || state.paused || (inputId && state.pressed.has(inputId))) return;
      const timing = Math.round(chartTimeAt(sampleWallTime(eventTime)));
      if (timing < state.practice.startMs - HIT_WINDOW || timing > state.practice.endMs + HIT_WINDOW) return;
      state.playerEvents.push({ time_ms: timing, column, action: 'down' });
      if (inputId) state.pressed.set(inputId, column);
      state.playerEvents.sort((a, b) => a.time_ms - b.time_ms);
      beep(column);
      updateMetrics(); draw();
    }
    function release(inputId, eventTime = root.performance?.now?.()) {
      if (!state.pressed.has(inputId)) return;
      const column = state.pressed.get(inputId);
      state.pressed.delete(inputId);
      const timing = Math.round(state.paused ? state.clock : chartTimeAt(sampleWallTime(eventTime)));
      state.playerEvents.push({ time_ms: timing, column, action: 'up' });
      state.playerEvents.sort((a, b) => a.time_ms - b.time_ms);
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
    function scoreThrough(clock) { return clock < 0 ? -1 : Math.min(state.practice.endMs - state.practice.startMs + HIT_WINDOW, clock - state.practice.startMs); }
    function updateMetrics() {
      if (!state.chart || !state.ghost) return;
      if (!state.running && !state.done) {
        els.playerScore.textContent = '0'; els.ghostScore.textContent = '0';
        els.scoreGap.textContent = '—'; els.comboGap.textContent = '—'; els.combo.textContent = '0';
        els.accuracy.textContent = '—'; els.mean.textContent = '—';
        els.progress.textContent = '开始后仅统计所选片段';
        els.histogram.innerHTML = '<p class="empty">完成判定后查看偏差分布。</p>';
        els.sections.innerHTML = '<p class="empty">开始练习后显示片段判定。</p>';
        return;
      }
      const through = state.done ? Infinity : scoreThrough(state.clock);
      const player = liveClipAlign(state.playerEvents, through);
      const ghost = liveClipAlign(state.ghost.events, through);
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
      const total = selectedChartSlice().objects.length;
      const progressed = Math.max(0, Math.min(total, player.notes.length));
      els.progress.textContent = `${progressed} / ${total} 个片段音符已判定`;
      els.histogram.innerHTML = histogramHtml(player.histogram);
      els.sections.innerHTML = sectionsHtml(player.sections, ghost.sections);
      if (state.done) {
        const hasRun = state.playerEvents.some(event => event.action === 'down');
        els.exportJson.disabled = !hasRun; els.exportHtml.disabled = !hasRun;
      }
    }
    function renderRoundResult(result) {
      const delta = result.delta;
      els.roundNumber.textContent = `第 ${result.round} 轮`;
      els.roundStats.innerHTML = `<strong>练习成绩 · ${rateLabel()}</strong> · ${(result.accuracy * 100).toFixed(1)}% 准确率 · ${result.misses} 次漏键 · 最高 ${result.max_combo} 连击 · ${result.total} 个音符`;
      if (delta.accuracy === null) {
        els.roundDelta.textContent = '这是本次练习的第一轮，下一轮将与本轮比较。';
      } else {
        const accuracy = `${delta.accuracy >= 0 ? '+' : ''}${(delta.accuracy * 100).toFixed(1)} 个百分点`;
        const misses = `${delta.misses > 0 ? '+' : ''}${delta.misses} 次漏键`;
        const combo = `${delta.max_combo > 0 ? '+' : ''}${delta.max_combo} 连击`;
        const cls = value => value > 0 ? 'better' : value < 0 ? 'worse' : '';
        els.roundDelta.innerHTML = `较上一轮：准确率 <span class="${cls(delta.accuracy)}">${accuracy}</span> · 漏键 <span class="${cls(-delta.misses)}">${misses}</span> · 最高连击 <span class="${cls(delta.max_combo)}">${combo}</span>`;
      }
      els.retryClip.disabled = false;
    }
    function histogramHtml(hist) {
      const peak = Math.max(1, ...hist.map(bin => bin.count));
      if (!hist.some(bin => bin.count)) return '<p class="empty">完成判定后查看偏差分布。</p>';
      return hist.map((bin, index) => `<div class="hist-bar ${bin.lower_ms < 0 ? 'negative' : 'positive'}" title="${bin.lower_ms} 至 ${bin.lower_ms + 20} 毫秒：${bin.count} 次" style="height:${Math.max(3, (bin.count / peak) * 48)}px"><span class="hist-label">${index === 0 ? '−120' : index === 6 ? '0' : index === 12 ? '+120' : ''}</span></div>`).join('');
    }
    function sectionsHtml(playerSections, ghostSections) {
      return playerSections.map((section, index) => `<div class="section-row"><span>第 ${index + 1} 段</span><div class="section-bars"><i style="width:${(section.accuracy * 100).toFixed(1)}%"></i><i class="ghost" style="width:${(ghostSections[index].accuracy * 100).toFixed(1)}%"></i></div><strong>${(section.accuracy * 100).toFixed(0)} / ${(ghostSections[index].accuracy * 100).toFixed(0)}%</strong></div>`).join('');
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
        if (object.time_ms < state.practice.startMs || object.time_ms >= state.practice.endMs) continue;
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
          if (event.action !== 'down' || event.time_ms < state.practice.startMs || event.time_ms >= state.practice.endMs) continue;
          const diff = event.time_ms - chartClock;
          if (diff < -160 || diff > APPROACH_MS + 200) continue;
          const y = hitY - (diff / APPROACH_MS) * (height - 92);
          const x = laneLeft + event.column * laneWidth + laneWidth / 2;
          ctx.beginPath(); ctx.arc(x, y, Math.min(6, laneWidth * .12), 0, Math.PI * 2); ctx.fillStyle = '#65dcf5'; ctx.shadowColor = '#65dcf599'; ctx.shadowBlur = 10; ctx.fill(); ctx.shadowBlur = 0;
        }
      }
      const countIn = Math.ceil((state.practice.startMs - chartClock) / 1000);
      if (countIn > 0 && countIn <= 3 && chartClock < state.practice.startMs) {
        ctx.fillStyle = '#e7f3ff'; ctx.globalAlpha = .9; ctx.textAlign = 'center'; ctx.font = '700 38px system-ui'; ctx.fillText(String(countIn), width / 2, height / 2); ctx.globalAlpha = 1;
      }
    }
    function roundRect(context, x, y, w, h, r) {
      context.beginPath(); context.roundRect(x, y, w, h, r);
    }
    function exportResult(format) {
      if (!state.done || !state.chart || !state.ghost) return;
      const result = state.completedResult || resultCard(state.chart, state.playerEvents, state.ghost, rate(), undefined, state.timingOffsetMs, resolveLyricsSongId(state.playlist.currentItem?.song_id, root.location?.search));
      const json = JSON.stringify(result, null, 2);
      let blob, filename;
      if (format === 'json') { blob = new Blob([json], { type: 'application/json' }); filename = 'mania-section-practice.json'; }
      else {
        const safe = value => String(value).replace(/[&<>"']/g, char => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[char]);
        const gap = result.score_gap > 0 ? `+${result.score_gap.toLocaleString()}` : result.score_gap.toLocaleString();
        const rows = result.sections.map(section => `<tr><td>第 ${section.index} 段</td><td>${(section.player_accuracy * 100).toFixed(1)}%</td><td>${(section.ghost_accuracy * 100).toFixed(1)}%</td></tr>`).join('');
        const html = `<!doctype html><html lang="zh-CN"><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>ManiaForge 片段练习成绩</title><style>body{margin:0;background:#0c1018;color:#f1f5fb;font:16px system-ui,sans-serif;padding:32px}.card{max-width:620px;margin:auto;background:#141b27;border:1px solid #283447;border-radius:16px;padding:28px}h1{font-size:25px;margin:4px 0}p,small{color:#a2aec0}.stats{display:flex;gap:24px;margin:24px 0}.stats div{flex:1;background:#1b2534;padding:16px;border-radius:10px}.stats strong{display:block;font-size:24px;margin-top:5px;color:#83edc0}table{border-collapse:collapse;width:100%;margin-top:18px}td,th{text-align:left;padding:10px;border-bottom:1px solid #2a3647}th{color:#65dcf5;font-size:12px}</style><main class="card"><small>MANIAFORGE · 本地片段练习</small><h1>${safe(result.chart.title)} · ${safe(result.chart.difficulty)}</h1><p>${result.chart.keys}K · ${result.chart.objects} 个音符 · 速度 ${result.rate.toFixed(2)}×</p><div class="stats"><div><small>得分差 · 自己 − 对照</small><strong>${gap}</strong></div><div><small>我的准确率</small><strong>${(result.player.accuracy * 100).toFixed(1)}%</strong></div><div><small>最高连击</small><strong>${result.player.combo}</strong></div></div><table><thead><tr><th>谱段</th><th>自己</th><th>对照</th></tr></thead><tbody>${rows}</tbody></table><p>成绩由 ManiaForge 在本机生成，不会提交游戏成绩。</p><script type="application/json" id="race-data">${json.replace(/</g, '\\u003c')}</script></main></html>`;
        blob = new Blob([html], { type: 'text/html' }); filename = 'mania-section-practice-card.html';
      }
      const link = doc.createElement('a'); link.href = URL.createObjectURL(blob); link.download = filename; link.click(); URL.revokeObjectURL(link.href);
      notice(`已导出 ${filename}。`);
    }

    function saveCurrentClip() {
      if (!state.chart) return;
      const store = readClipStore();
      const chartId = chartIdentity(state.chart);
      const clips = store.clips[chartId] || [];
      const name = els.clipName.value.trim() || '难点片段';
      const selected = clips.find(clip => clip.id === els.savedClips.value);
      const clip = selected || { id: `clip-${Date.now()}`, created_at: new Date().toISOString() };
      Object.assign(clip, {
        chart_id: chartId,
        name,
        start_ms: state.practice.startMs,
        end_ms: state.practice.endMs,
        rate: rate()
      });
      if (!selected) clips.push(clip);
      store.clips[chartId] = clips;
      store.last[chartId] = clip.id;
      if (!writeClipStore(store)) { notice('无法在本机保存片段，请检查浏览器存储空间。', true); return; }
      renderSavedClips(clip.id);
      renderTimeline();
      notice(`已保存“${name}”，下次载入这张谱面时可继续练习。`);
    }
    function openSelectedClip() {
      const clip = clipsForCurrentChart().find(item => item.id === els.savedClips.value);
      if (clip) restoreClip(clip);
    }
    function markPoint(isStart) {
      if (!state.chart) return;
      const position = Number(els.timeline.value);
      setClipRange(isStart ? position : state.practice.startMs, isStart ? state.practice.endMs : position);
      notice(`已将当前位置设为 ${isStart ? 'A 起点' : 'B 终点'}：${formatTime(position)}。`);
    }
    function nudgeClipPoint(isStart, offsetMs) {
      if (!state.chart || state.running) return;
      const duration = state.chart.duration_ms;
      const minimumSpan = Math.min(250, duration);
      const start = state.practice.startMs;
      const end = state.practice.endMs;
      const nextStart = isStart ? Math.max(0, Math.min(end - minimumSpan, start + offsetMs)) : start;
      const nextEnd = isStart ? end : Math.max(start + minimumSpan, Math.min(duration, end + offsetMs));
      setClipRange(nextStart, nextEnd);
      notice(`${isStart ? 'A 起点' : 'B 终点'}已调整至 ${formatTime(isStart ? nextStart : nextEnd)}。`);
    }
    function clearClipRange() {
      if (!state.chart || state.running) return;
      state.practice.looping = false;
      state.practice.stopAfterRound = false;
      els.loop.checked = false;
      setClipRange(0, state.chart.duration_ms);
      notice('已清除片段范围，恢复整谱练习。');
    }
    function exitLoop() {
      state.practice.looping = false;
      els.loop.checked = false;
      els.exitLoop.disabled = true;
      if (state.practice.timer) {
        clearTimeout(state.practice.timer);
        state.practice.timer = 0;
        state.practice.stopAfterRound = false;
        els.start.disabled = false;
        notice('已退出循环，可重练当前片段。');
      } else if (state.running) {
        state.practice.stopAfterRound = true;
        notice('本轮结束后退出循环。');
      } else {
        state.practice.stopAfterRound = false;
        els.start.disabled = !state.chart || !state.ghost;
        notice('已关闭循环播放。');
      }
    }

    function retryCompletedSong() {
      const replay = state.completedReplay;
      if (!state.done || !replay || state.running || state.starting) return;
      if (state.practice.timer) { clearTimeout(state.practice.timer); state.practice.timer = 0; }
      if (state.playlist.active) cancelPlaylistCountdown('已取消自动续玩倒计时。');
      state.chart = replay.chart;
      state.ghost = replay.ghost;
      state.fileReplay = replay.fileReplay;
      state.audioUrl = replay.audioUrl;
      if (state.playlist.active) state.playlist.currentItem = replay.playlistItem;
      els.rate.value = String(nearestPracticeRate(replay.rate));
      els.rateOutput.value = rateLabel();
      state.practice.looping = false;
      state.practice.stopAfterRound = false;
      els.loop.checked = false;
      els.exitLoop.disabled = true;
      setClipRange(replay.startMs, replay.endMs);
      notice('正在重玩刚完成的歌曲和难度。');
      start(false, replay.playerSettings);
    }

    els.audio.addEventListener('seeked', () => {
      if (!state.practice.audioStarted || !state.practice.audioAnchorPending) return;
      const audioSeconds = els.audio.currentTime;
      const chartMs = practiceClock.chartMsAtAudioTime(audioSeconds, state.practice.audioAnchorSeconds, state.practice.audioAnchorChartMs);
      state.clock = chartMs;
      state.practice.playheadMs = Math.max(state.practice.startMs, Math.min(state.practice.endMs, chartMs));
      anchorAudio(chartMs, audioSeconds);
      state.practice.audioAnchorPending = false;
      els.audio.muted = false;
      if (els.audio.paused && !state.paused) els.audio.play().catch(() => {});
      state.lastFrame = root.performance?.now?.() ?? state.lastFrame;
      renderLyrics();
      renderTimeline();
      draw();
    });
    els.chartSelect.addEventListener('change', () => { state.fileReplay = null; els.chartFile.value = ''; if (!state.playlist.active) state.audioUrl = ''; loadChart(els.chartSelect.value, els.chartSelect.options[els.chartSelect.selectedIndex].text); });
    els.chartFile.addEventListener('change', async () => {
      const file = els.chartFile.files[0]; if (!file) return;
      state.fileReplay = null;
      if (!state.playlist.active) state.audioUrl = '';
      const text = await file.text();
      const loaded = await loadChartText(text, file.name);
      if (loaded) {
        const hash = `#osu=${encodeChart(text)}`;
        if (root.history?.replaceState) root.history.replaceState(null, '', hash);
        else if (root.location) root.location.hash = hash;
      }
    });
    els.ghostSelect.addEventListener('change', () => { resetRace(); state.fileReplay = null; els.replayFile.value = ''; resolveGhost(); });
    els.replayFile.addEventListener('change', async () => {
      const file = els.replayFile.files[0]; if (!file) return;
      resetRace(); state.ghost = null; els.start.disabled = true;
      try { state.fileReplay = { text: await file.text(), name: file.name }; await resolveGhost(); }
      catch (error) { setStatus(error.message, 'error'); notice(error.message, true); }
    });
    els.rate.addEventListener('change', () => { els.rateOutput.value = rateLabel(); });
    els.start.addEventListener('click', () => start());
    playlistNext.addEventListener('click', () => advancePlaylist());
    playlistExit.addEventListener('click', exitPlaylist);
    playlistCancel.addEventListener('click', () => cancelPlaylistCountdown('倒计时已取消，可手动播放下一首。'));
    playlistPreference.addEventListener('change', persistPlaylistPreference);
    els.pause.addEventListener('click', togglePause);
    els.restart.addEventListener('click', () => start(true));
    els.timeline.addEventListener('input', () => {
      const position = Number(els.timeline.value);
      state.practice.playheadMs = position;
      if (!state.running || state.paused) {
        if (state.done) {
          state.done = false; state.playerEvents = []; state.completedResult = null;
          clearJudgementAnalysis();
          state.practice.previous = null; state.practice.current = null; clearRoundResult();
          els.exportJson.disabled = true; els.exportHtml.disabled = true;
        }
        state.clock = position;
        if (state.running && state.paused && !els.audioRow.hidden) {
          const audioSeconds = state.practice.audioStarted
            ? practiceClock.audioTimeAtChartMs(position, state.practice.audioAnchorSeconds, state.practice.audioAnchorChartMs)
            : practiceClock.audioTimeAtChartMs(position, (state.chart.origin_ms || 0) / 1000, 0);
          state.practice.audioStarted = true;
          state.practice.audioAnchorPending = true;
          anchorAudio(position, audioSeconds);
          els.audio.currentTime = audioSeconds;
          if (!els.audio.seeking && Math.abs(els.audio.currentTime - audioSeconds) < 0.05) {
            state.practice.audioAnchorPending = false;
            anchorAudio(position, els.audio.currentTime);
          }
        }
        updateMetrics(); renderLyrics(); draw();
      }
      renderTimeline();
    });
    els.markA.addEventListener('click', () => markPoint(true));
    els.markB.addEventListener('click', () => markPoint(false));
    els.nudgeABack.addEventListener('click', () => nudgeClipPoint(true, -100));
    els.nudgeAForward.addEventListener('click', () => nudgeClipPoint(true, 100));
    els.nudgeBBack.addEventListener('click', () => nudgeClipPoint(false, -100));
    els.nudgeBForward.addEventListener('click', () => nudgeClipPoint(false, 100));
    els.clearClip.addEventListener('click', clearClipRange);
    els.loop.addEventListener('change', () => {
      state.practice.looping = els.loop.checked;
      state.practice.stopAfterRound = false;
      els.exitLoop.disabled = !state.practice.looping;
      if (!state.practice.looping && state.practice.timer) {
        clearTimeout(state.practice.timer); state.practice.timer = 0; els.start.disabled = false;
      }
      if (state.practice.looping && state.running) els.start.disabled = true;
      notice(state.practice.looping ? '循环播放已开启。' : '循环播放已关闭，本轮完成后停止。');
    });
    els.saveClip.addEventListener('click', saveCurrentClip);
    els.savedClips.addEventListener('change', () => { els.loadSavedClip.disabled = !els.savedClips.value; });
    els.loadSavedClip.addEventListener('click', openSelectedClip);
    els.retryClip.addEventListener('click', () => start(true));
    els.retrySong.addEventListener('click', retryCompletedSong);
    els.exitLoop.addEventListener('click', exitLoop);
    els.visible.addEventListener('change', draw);
    els.lyricsVisible.addEventListener('change', renderLyrics);
    els.saveLyricsOffset.addEventListener('click', saveLyricsOffset);
    els.exportJson.addEventListener('click', () => exportResult('json'));
    els.exportHtml.addEventListener('click', () => exportResult('html'));
    const analysisButton = doc.getElementById('judgement-analysis');
    if (analysisButton) analysisButton.addEventListener('click', () => { root.location.href = '/judgement-analysis/'; });
    doc.addEventListener('keydown', event => {
      if (event.repeat || event.ctrlKey || event.metaKey || event.altKey) return;
      if (event.target.closest?.('input, textarea, select, [contenteditable="true"]')) return;
      const label = normalizeKeyboardKey(event.key);
      const column = state.chart ? laneLabels(state.chart.keys).findIndex(key => key.toUpperCase() === label) : -1;
      if (column < 0) return;
      event.preventDefault();
      const inputId = `keyboard:${event.code || label}`;
      if (state.pressed.has(inputId)) return;
      hit(column, event.timeStamp, inputId);
      els.laneButtons.children[column]?.classList.add('active');
    });
    doc.addEventListener('keyup', event => {
      const label = normalizeKeyboardKey(event.key);
      release(`keyboard:${event.code || label}`, event.timeStamp);
      if (state.chart) { const column = laneLabels(state.chart.keys).findIndex(key => key.toUpperCase() === label); if (column >= 0) els.laneButtons.children[column]?.classList.remove('active'); }
    });
    root.addEventListener('resize', resizeCanvas);
    const requestedRate = Number(new URLSearchParams(root.location?.search || '').get('rate'));
    if (Number.isFinite(requestedRate) && requestedRate > 0) els.rate.value = String(nearestPracticeRate(requestedRate));
    els.rateOutput.value = rateLabel();
    els.start.disabled = true; els.exportJson.disabled = true; els.exportHtml.disabled = true; els.pause.disabled = true; els.restart.disabled = true;
    let handoff = null;
    try { handoff = decodeChart(root.location?.hash || ''); }
    catch (error) { setStatus(error.message, 'error'); notice(error.message, true); }
    if (state.playlist.active) {
      els.ghostSelect.value = 'target';
      loadPlaylistContext().catch(error => {
        const message = `歌单无法启动：${error.message}`;
        playlistPanel.hidden = false;
        playlistProgress.textContent = '歌单启动失败';
        playlistStatus.textContent = message;
        playlistNext.textContent = '播放下一首';
        playlistNext.disabled = true;
        playlistExit.textContent = '退出歌单';
        playlistExit.disabled = false;
        playlistCancel.hidden = true;
        setStatus(message, 'error');
        notice(message, true);
      });
    } else if (handoff !== null) {
      els.ghostSelect.value = 'target';
      loadChartText(handoff, 'Edited chart from Chart Editor', '', { preserveJudgementAnalysis: true })
        .then(loaded => { if (loaded) clearChartHandoff(); });
    } else {
      loadChart(els.chartSelect.value, els.chartSelect.options[els.chartSelect.selectedIndex].text);
    }
    loadLyrics();
    loadTimingSettings();
    resizeCanvas();
    return { state, start, hit, draw, updateMetrics };
  }

  return { parseOsu, parseReplay, makeTarget, align, chartIdentity, resultCard, encodeChart, decodeChart, resolveLyricsSongId, lyricsAtTime, mount };
});
