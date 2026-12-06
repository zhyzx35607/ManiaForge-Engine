(function (root) {
  'use strict';
  const doc = root.document;
  const $ = id => doc.getElementById(id);
  const els = {
    browseForm: $('browse-form'), folderPath: $('folder-path'), breadcrumbs: $('breadcrumbs'), search: $('chart-search'), browserList: $('browser-list'), chartCount: $('chart-count'), browseNote: $('browse-note'),
    sessionName: $('session-name'), savedSessions: $('saved-sessions'), save: $('save-button'), saveStatus: $('save-status'), setlistList: $('setlist-list'), setlistCount: $('setlist-count'), play: $('play-button'),
    playback: $('playback-panel'), playbackTitle: $('playback-title'), playbackStatus: $('playback-status'), progress: $('progress-label'), progressFill: $('progress-fill'), player: $('player-frame'), notice: $('notice')
  };
  const state = { path: '', entries: [], setlists: [], charts: [], activeIndex: -1, completed: 0, playing: false, runId: 0 };
  const api = (path, params = {}) => {
    const url = new URL(path, root.location.href);
    for (const [key, value] of Object.entries(params)) if (value !== '' && value != null) url.searchParams.set(key, value);
    return fetch(url);
  };
  const pathName = path => String(path || '').replace(/[\\/]+$/, '').split(/[\\/]/).pop() || path || 'Chart';
  const titleOf = chart => chart.title || pathName(chart.path);
  const isPlayable = chart => /\.osu$/i.test(chart.path || '');
  const escapeError = error => error instanceof Error ? error.message : String(error);

  function setStatus(message, kind = '') {
    els.saveStatus.textContent = message;
    els.saveStatus.className = `save-status ${kind}`;
  }

  async function jsonResponse(response) {
    const body = await response.json().catch(() => ({}));
    if (!response.ok) throw new Error(body.error || `Request failed (${response.status}).`);
    return body;
  }

  function setNotice(message = '') { els.notice.textContent = message; }

  function addEntry(chart) {
    if (!chart || !chart.path) return;
    state.charts.push({
      path: chart.path,
      title: chart.title || pathName(chart.path),
      artist: chart.artist || '',
      difficulty: chart.difficulty || '',
      rate: Number(chart.rate) || 1,
      missing: Boolean(chart.missing)
    });
    renderSetlist();
    setNotice(`${titleOf(chart)} added to the setlist.`);
  }

  async function browse(path = '') {
    els.browserList.replaceChildren(makeMessage('Loading charts…'));
    try {
      const data = await jsonResponse(await api('/api/browse', { path }));
      state.path = data.path || path;
      state.entries = Array.isArray(data.entries) ? data.entries : [];
      els.folderPath.value = state.path;
      const chartCount = state.entries.filter(entry => entry.type === 'chart').length;
      els.chartCount.textContent = `${chartCount} chart${chartCount === 1 ? '' : 's'}`;
      els.browseNote.textContent = state.path ? `Browsing ${state.path}. Add a chart with the button beside it.` : 'Choose a local folder to view its charts. Files are read only.';
      renderBreadcrumbs(data.parents || []);
      renderBrowser();
    } catch (error) {
      state.entries = [];
      els.chartCount.textContent = '—';
      els.breadcrumbs.replaceChildren();
      els.browserList.replaceChildren(makeMessage(escapeError(error), true));
      els.browseNote.textContent = 'Enter a folder path on this device, then choose Open folder.';
    }
  }

  function makeMessage(message, isError = false) {
    const p = doc.createElement('p');
    p.className = `empty${isError ? ' error' : ''}`;
    p.textContent = message;
    return p;
  }

  function renderBreadcrumbs(parents) {
    els.breadcrumbs.replaceChildren();
    if (!state.path) return;
    const parentPaths = Array.isArray(parents) ? parents : parents ? [parents] : [];
    const crumbs = parentPaths.map(parent => typeof parent === 'string' ? { name: pathName(parent), path: parent } : parent);
    crumbs.forEach((crumb, index) => {
      if (index) {
        const separator = doc.createElement('span'); separator.className = 'crumb-separator'; separator.textContent = '›'; els.breadcrumbs.append(separator);
      }
      const button = doc.createElement('button');
      button.type = 'button'; button.className = 'crumb'; button.textContent = crumb.name || pathName(crumb.path);
      button.title = crumb.path || '';
      button.addEventListener('click', () => browse(crumb.path || ''));
      els.breadcrumbs.append(button);
    });
    if (crumbs.length) {
      const separator = doc.createElement('span'); separator.className = 'crumb-separator'; separator.textContent = '›'; els.breadcrumbs.append(separator);
    }
    const current = doc.createElement('span'); current.className = 'current-crumb'; current.textContent = pathName(state.path); current.title = state.path; els.breadcrumbs.append(current);
  }

  function renderBrowser() {
    const query = els.search.value.trim().toLocaleLowerCase();
    const entries = state.entries.filter(entry => !query || `${entry.name || ''} ${entry.title || ''} ${entry.artist || ''} ${entry.difficulty || ''}`.toLocaleLowerCase().includes(query));
    els.browserList.replaceChildren();
    if (!entries.length) {
      els.browserList.append(makeMessage(query ? 'No matching charts in this folder.' : 'No chart files or subfolders found here.'));
      return;
    }
    entries.forEach(entry => {
      const isDirectory = entry.type === 'directory';
      const row = doc.createElement('div'); row.className = `browser-entry${isDirectory ? ' directory' : ''}`;
      const icon = doc.createElement('span'); icon.className = 'entry-icon'; icon.setAttribute('aria-hidden', 'true'); icon.textContent = isDirectory ? '▰' : '♪';
      const copy = doc.createElement('div'); copy.className = 'entry-copy';
      const title = doc.createElement('strong'); title.className = 'entry-title'; title.textContent = isDirectory ? (entry.name || pathName(entry.path)) : (entry.title || entry.name || pathName(entry.path));
      const detail = doc.createElement('span'); detail.className = 'entry-detail';
      detail.textContent = isDirectory ? (entry.path || '') : [entry.artist, entry.difficulty, entry.keys ? `${entry.keys}K` : '', entry.format].filter(Boolean).join(' · ');
      copy.append(title, detail);
      const action = doc.createElement('button'); action.type = 'button';
      if (isDirectory) {
        action.textContent = 'Open'; action.addEventListener('click', () => browse(entry.path));
      } else {
        const unreadable = Array.isArray(entry.warnings) && entry.warnings.some(warning => /unreadable/i.test(warning));
        const unsupported = !isPlayable(entry);
        action.textContent = unreadable ? 'Check chart' : unsupported ? 'osu! only' : 'Add'; action.disabled = unreadable || unsupported;
        action.title = unreadable ? entry.warnings.join(' ') : unsupported ? 'The practice viewer currently plays osu!mania .osu charts only.' : `Add ${title.textContent}`;
        if (unsupported) detail.textContent = `${detail.textContent ? `${detail.textContent} · ` : ''}practice viewer supports .osu only`;
        else action.addEventListener('click', () => addEntry(entry));
      }
      row.append(icon, copy, action); els.browserList.append(row);
    });
  }

  function renderSetlist() {
    els.setlistList.replaceChildren();
    els.setlistCount.textContent = `${state.charts.length} chart${state.charts.length === 1 ? '' : 's'}`;
    els.play.disabled = !state.charts.length || state.charts.some(chart => chart.missing || !isPlayable(chart));
    if (!state.charts.length) {
      els.setlistList.append(makeMessage('Add charts from the browser to build your setlist.'));
      return;
    }
    state.charts.forEach((chart, index) => {
      const row = doc.createElement('article'); row.className = `setlist-item${chart.missing ? ' missing' : ''}`;
      const order = doc.createElement('div'); order.className = 'order-controls';
      const up = doc.createElement('button'); up.type = 'button'; up.textContent = '↑'; up.setAttribute('aria-label', `Move ${titleOf(chart)} up`); up.disabled = index === 0;
      up.addEventListener('click', () => moveChart(index, -1));
      const down = doc.createElement('button'); down.type = 'button'; down.textContent = '↓'; down.setAttribute('aria-label', `Move ${titleOf(chart)} down`); down.disabled = index === state.charts.length - 1;
      down.addEventListener('click', () => moveChart(index, 1));
      order.append(up, down);

      const copy = doc.createElement('div'); copy.className = 'setlist-copy';
      const heading = doc.createElement('div'); heading.className = 'setlist-title';
      const seq = doc.createElement('span'); seq.className = 'sequence'; seq.textContent = String(index + 1).padStart(2, '0');
      const title = doc.createElement('strong'); title.textContent = titleOf(chart); title.title = chart.path || '';
      heading.append(seq, title);
      const detail = doc.createElement('span'); detail.className = 'setlist-detail';
      detail.textContent = [chart.artist, chart.difficulty, chart.path].filter(Boolean).join(' · ');
      copy.append(heading, detail);
      if (chart.missing) {
        const missing = doc.createElement('span'); missing.className = 'missing-label'; missing.textContent = 'File missing · restore it or remove this chart'; copy.append(missing);
      } else if (!isPlayable(chart)) {
        const unsupported = doc.createElement('span'); unsupported.className = 'unsupported-label'; unsupported.textContent = 'Practice viewer supports osu!mania .osu charts only'; copy.append(unsupported);
      }

      const speed = doc.createElement('label'); speed.className = 'speed';
      const speedLabel = doc.createElement('span'); speedLabel.textContent = 'Practice speed';
      const select = doc.createElement('select'); select.setAttribute('aria-label', `Practice speed for ${titleOf(chart)}`);
      for (let rate = 0.5; rate <= 2.0001; rate += 0.05) {
        const option = doc.createElement('option'); option.value = rate.toFixed(2); option.textContent = `${rate.toFixed(2)}×`;
        select.append(option);
      }
      select.value = normalizeRate(chart.rate).toFixed(2);
      select.addEventListener('change', () => { chart.rate = Number(select.value); });
      speed.append(speedLabel, select);

      const actions = doc.createElement('div'); actions.className = 'item-actions';
      const remove = doc.createElement('button'); remove.type = 'button'; remove.textContent = 'Remove'; remove.setAttribute('aria-label', `Remove ${titleOf(chart)}`);
      remove.addEventListener('click', () => { state.charts.splice(index, 1); renderSetlist(); });
      actions.append(remove);
      row.append(order, copy, speed, actions); els.setlistList.append(row);
    });
  }

  function normalizeRate(value) { return Math.max(0.5, Math.min(2, Math.round((Number(value) || 1) * 20) / 20)); }

  function moveChart(index, delta) {
    const target = index + delta;
    if (target < 0 || target >= state.charts.length) return;
    [state.charts[index], state.charts[target]] = [state.charts[target], state.charts[index]];
    renderSetlist();
  }

  async function refreshSavedSessions(selectName = '') {
    const data = await jsonResponse(await api('/api/setlists'));
    state.setlists = Array.isArray(data.setlists) ? data.setlists : [];
    els.savedSessions.replaceChildren();
    const placeholder = doc.createElement('option'); placeholder.value = ''; placeholder.textContent = 'Choose a saved session…'; els.savedSessions.append(placeholder);
    state.setlists.forEach(setlist => {
      const option = doc.createElement('option'); option.value = setlist.name; option.textContent = setlist.name; els.savedSessions.append(option);
    });
    if (selectName) els.savedSessions.value = selectName;
  }

  async function loadSetlist(name) {
    if (!name) return;
    setStatus(`Loading ${name}…`);
    try {
      const data = await jsonResponse(await api('/api/setlist', { name }));
      const setlist = data.setlist || {};
      els.sessionName.value = setlist.name || name;
      state.charts = Array.isArray(setlist.charts) ? setlist.charts.map(chart => ({
        path: chart.path,
        title: chart.title || pathName(chart.path),
        artist: chart.artist || '',
        difficulty: chart.difficulty || '',
        rate: normalizeRate(chart.rate),
        missing: Boolean(chart.missing)
      })) : [];
      renderSetlist();
      const missing = state.charts.filter(chart => chart.missing).length;
      setStatus(missing ? `Loaded ${name}; ${missing} file${missing === 1 ? ' is' : 's are'} missing.` : `${name} loaded.`, missing ? 'error' : 'ok');
    } catch (error) { setStatus(escapeError(error), 'error'); }
  }

  async function saveSetlist() {
    const name = els.sessionName.value.trim();
    if (!name) { setStatus('Enter a session name before saving.', 'error'); els.sessionName.focus(); return; }
    if (!state.charts.length) { setStatus('Add at least one chart before saving.', 'error'); return; }
    setStatus('Saving session…');
    try {
      const response = await fetch(new URL('/api/setlist', root.location.href), {
        method: 'PUT', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ name, charts: state.charts.map(chart => ({ path: chart.path, title: chart.title, artist: chart.artist, difficulty: chart.difficulty, rate: normalizeRate(chart.rate) })) })
      });
      await jsonResponse(response);
      await refreshSavedSessions(name);
      setStatus(`Saved “${name}” on this device.`, 'ok');
    } catch (error) { setStatus(escapeError(error), 'error'); }
  }

  function encodeChart(text) {
    const bytes = new TextEncoder().encode(text);
    let binary = '';
    for (let offset = 0; offset < bytes.length; offset += 0x8000) binary += String.fromCharCode(...bytes.subarray(offset, offset + 0x8000));
    return btoa(binary).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/g, '');
  }

  function updateProgress() {
    const total = state.charts.length;
    els.progress.textContent = `${state.completed} / ${total} charts played`;
    const partial = state.activeIndex >= state.completed && state.playing ? 0.35 : 0;
    els.progressFill.style.width = `${total ? Math.min(100, ((state.completed + partial) / total) * 100) : 0}%`;
  }

  async function playChart(index) {
    const chart = state.charts[index];
    if (!chart) return;
    if (chart.missing) {
      els.playbackStatus.textContent = `Chart ${index + 1} is missing: ${chart.path}. Restore the file or remove it to continue.`;
      return;
    }
    state.activeIndex = index;
    state.playing = true;
    const runId = ++state.runId;
    els.playback.hidden = false;
    els.playbackTitle.textContent = `${els.sessionName.value.trim() || 'Practice session'} · chart ${index + 1} of ${state.charts.length}`;
    els.playbackStatus.textContent = `Loading ${titleOf(chart)} at ${normalizeRate(chart.rate).toFixed(2)}×…`;
    updateProgress();
    els.playback.scrollIntoView({ behavior: 'smooth', block: 'start' });
    try {
      const data = await jsonResponse(await api('/api/chart', { path: chart.path }));
      if (runId !== state.runId) return;
      const rate = normalizeRate(chart.rate).toFixed(2);
      els.player.src = `/player/?rate=${rate}&autostart=1&setlistIndex=${index + 1}&run=${runId}#osu=${encodeChart(data.text)}`;
      els.playbackStatus.textContent = `Playing ${titleOf(chart)} · ${rate}×. The next chart starts when this one finishes.`;
      updateProgress();
    } catch (error) {
      state.playing = false;
      els.playbackStatus.textContent = `Could not load ${titleOf(chart)}: ${escapeError(error)}`;
      updateProgress();
    }
  }

  function startPlayback() {
    if (!state.charts.length) return;
    const missing = state.charts.findIndex(chart => chart.missing || !isPlayable(chart));
    if (missing >= 0) {
      const chart = state.charts[missing];
      setNotice(chart.missing
        ? `Resolve or remove the missing chart at position ${missing + 1} before playing this setlist.`
        : `Chart ${missing + 1} uses an unsupported format. The practice viewer currently plays osu!mania .osu charts only.`);
      return;
    }
    state.completed = 0;
    state.activeIndex = 0;
    state.playing = true;
    setNotice('');
    playChart(0);
  }

  function onPlayerMessage(event) {
    if (event.origin !== root.location.origin || event.source !== els.player.contentWindow || !event.data || event.data.type !== 'ghost-race-chart-complete' || !state.playing) return;
    if (String(event.data.run) !== String(state.runId) || Number(event.data.setlistIndex) !== state.activeIndex + 1) return;
    state.completed = Math.max(state.completed, state.activeIndex + 1);
    updateProgress();
    const next = state.activeIndex + 1;
    if (next >= state.charts.length) {
      state.playing = false;
      els.playbackTitle.textContent = `${els.sessionName.value.trim() || 'Practice session'} complete`;
      els.playbackStatus.textContent = `Setlist complete · ${state.charts.length} chart${state.charts.length === 1 ? '' : 's'} played.`;
      updateProgress();
      return;
    }
    if (state.charts[next].missing || !isPlayable(state.charts[next])) {
      state.playing = false;
      els.playbackTitle.textContent = `Paused at chart ${next + 1}`;
      els.playbackStatus.textContent = state.charts[next].missing
        ? `Chart ${next + 1} is missing: ${state.charts[next].path}. Restore the file or remove this chart to continue.`
        : `Chart ${next + 1} cannot play: ${state.charts[next].path}. The viewer supports osu!mania .osu charts only.`;
      updateProgress();
      return;
    }
    playChart(next);
  }

  els.player.addEventListener('load', () => {
    if (state.playing) els.player.focus();
  });

  els.browseForm.addEventListener('submit', event => { event.preventDefault(); browse(els.folderPath.value.trim()); });
  els.search.addEventListener('input', renderBrowser);
  els.savedSessions.addEventListener('change', () => loadSetlist(els.savedSessions.value));
  els.save.addEventListener('click', saveSetlist);
  els.play.addEventListener('click', startPlayback);
  root.addEventListener('message', onPlayerMessage);

  renderSetlist();
  refreshSavedSessions().then(() => {
    const sample = state.setlists.find(setlist => setlist.sample || /sample/i.test(setlist.name));
    if (sample) { els.savedSessions.value = sample.name; loadSetlist(sample.name); }
  }).catch(error => setStatus(escapeError(error), 'error'));
  browse('');
})(typeof globalThis !== 'undefined' ? globalThis : this);
