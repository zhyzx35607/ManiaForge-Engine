(function () {
  'use strict';

  const $ = id => document.getElementById(id);
  const elements = {
    rootForm: $('root-form'), rootPath: $('root-path'), rootList: $('root-list'), rescan: $('rescan-button'),
    search: $('search-input'), keyFilter: $('key-filter'), sort: $('sort-select'), count: $('result-count'),
    status: $('library-status'), songs: $('song-list'), empty: $('selection-empty'), details: $('selection-details'),
    title: $('selected-title'), byline: $('selected-byline'), difficulty: $('selected-difficulty'), keys: $('selected-keys'),
    format: $('selected-format'), path: $('selected-path'), notices: $('selected-notices'), audio: $('audio-preview'),
    audioEmpty: $('audio-empty'), audioLabel: $('audio-label'), launch: $('launch-button'), launchHint: $('launch-hint'),
    playerLink: $('player-link'), editorLink: $('editor-link')
  };

  const state = { roots: [], rows: [], selected: null, playerUrl: 'http://127.0.0.1:8765/' };

  function node(tag, className, text) {
    const element = document.createElement(tag);
    if (className) element.className = className;
    if (text != null) element.textContent = text;
    return element;
  }

  async function request(url, options = {}) {
    const response = await fetch(url, options);
    let result;
    try { result = await response.json(); }
    catch (_) { result = {}; }
    if (!response.ok) throw new Error(result.error || `Request failed (${response.status}).`);
    return result;
  }

  function showStatus(message, isError = false) {
    elements.status.textContent = message;
    elements.status.classList.toggle('error', isError);
  }

  function sourceUrl(endpoint, path) {
    const url = new URL(endpoint, window.location.href);
    url.searchParams.set('path', path);
    return url.toString();
  }

  function chartUrl(row) {
    const url = new URL(sourceUrl('/api/chart', row.chart_path));
    if (Number.isInteger(row.chart_index)) url.searchParams.set('chart_index', String(row.chart_index));
    return url.toString();
  }

  function renderRoots() {
    elements.rootList.replaceChildren();
    if (!state.roots.length) {
      const empty = node('li', 'root-empty', 'No folders added yet. Add a chart folder to build your library.');
      elements.rootList.append(empty);
      return;
    }
    for (const root of state.roots) {
      const item = node('li', `root-item${root.exists ? '' : ' missing'}`);
      const info = node('div', 'root-info');
      info.append(node('code', '', root.path));
      info.append(node('span', 'root-state', root.exists ? 'Available' : 'Folder not found'));
      const remove = node('button', 'quiet-button', 'Remove');
      remove.type = 'button';
      remove.setAttribute('aria-label', `Remove ${root.path} from the library`);
      remove.addEventListener('click', async () => {
        try {
          const snapshot = await request('/api/roots', {
            method: 'DELETE', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ path: root.path })
          });
          applySnapshot(snapshot, `Removed folder from the library: ${root.path}`);
        } catch (error) { showStatus(error.message, true); }
      });
      item.append(info, remove);
      elements.rootList.append(item);
    }
  }

  function rowText(row) {
    return [row.title, row.artist, row.mapper, row.difficulty, row.format].filter(Boolean).join(' ').toLocaleLowerCase();
  }

  function groupedRows() {
    const groups = new Map();
    for (const row of state.rows) {
      if (!groups.has(row.song_id)) groups.set(row.song_id, []);
      groups.get(row.song_id).push(row);
    }
    const key = elements.keyFilter.value;
    const query = elements.search.value.trim().toLocaleLowerCase();
    const field = elements.sort.value;
    const songs = [];
    for (const rows of groups.values()) {
      const matching = rows.filter(row => (key === 'all' || String(row.keys ?? 'unknown') === key) && (!query || rowText(row).includes(query)));
      if (!matching.length) continue;
      matching.sort((a, b) => a.difficulty.localeCompare(b.difficulty, undefined, { numeric: true, sensitivity: 'base' }));
      songs.push({ rows: matching, song: matching[0] });
    }
    const value = ({ title: song => song.song.title, artist: song => song.song.artist, mapper: song => song.song.mapper || '', difficulty: song => song.rows[0].difficulty, keys: song => Math.min(...song.rows.map(row => row.keys || 99)) })[field];
    songs.sort((a, b) => {
      const left = value(a), right = value(b);
      const order = field === 'keys' ? left - right : left.localeCompare(right, undefined, { numeric: true, sensitivity: 'base' });
      return order || a.song.title.localeCompare(b.song.title);
    });
    return songs;
  }

  function renderKeyFilter() {
    const previous = elements.keyFilter.value;
    const keys = [...new Set(state.rows.map(row => row.keys).filter(Number.isInteger))].sort((a, b) => a - b);
    elements.keyFilter.replaceChildren(new Option('All keys', 'all'));
    for (const key of keys) elements.keyFilter.add(new Option(`${key}K`, String(key)));
    if ([...elements.keyFilter.options].some(option => option.value === previous)) elements.keyFilter.value = previous;
  }

  function selectRow(row) {
    state.selected = row;
    elements.empty.hidden = true;
    elements.details.hidden = false;
    elements.title.textContent = row.title || 'Untitled song';
    elements.byline.textContent = [row.artist, row.mapper ? `Mapped by ${row.mapper}` : ''].filter(Boolean).join(' · ');
    elements.difficulty.textContent = row.difficulty || 'Unlabelled difficulty';
    elements.keys.textContent = row.keys ? `${row.keys}K` : 'Key count unknown';
    elements.format.textContent = String(row.format || '').toUpperCase();
    elements.path.textContent = row.chart_path;

    elements.notices.replaceChildren();
    for (const warning of row.warnings || []) {
      const notice = node('p', 'notice-line', warning);
      elements.notices.append(notice);
    }

    elements.audio.pause();
    elements.audio.removeAttribute('src');
    elements.audio.hidden = !row.audio_exists || !row.audio_path;
    elements.audioEmpty.hidden = elements.audio.hidden;
    elements.audioLabel.textContent = row.audio_exists && row.audio_path ? row.audio_path.split(/[\\/]/).pop() : 'No audio available';
    if (!elements.audio.hidden) {
      elements.audio.src = sourceUrl('/api/audio', row.audio_path);
      elements.audio.load();
    }

    elements.launch.disabled = true;
    elements.launch.textContent = 'Preparing chart…';
    elements.launchHint.textContent = 'Preparing a player-ready chart from its source file…';
    elements.launchHint.classList.remove('error');
    fetch(chartUrl(row))
      .then(async response => {
        if (!response.ok) {
          let body = {};
          try { body = await response.json(); } catch (_) {}
          throw new Error(body.error || `Could not prepare chart (${response.status}).`);
        }
        return response.text();
      })
      .then(text => {
        if (state.selected !== row) return;
        row.playerText = text;
        elements.launch.disabled = false;
        elements.launch.textContent = 'Play in Ghost Race';
        elements.launchHint.textContent = row.format === 'osu' ? 'Opens this chart in Ghost Race.' : 'Converts this chart to osu!mania, then opens it in Ghost Race.';
      })
      .catch(error => {
        if (state.selected !== row) return;
        elements.launch.disabled = true;
        elements.launch.textContent = 'Cannot launch chart';
        elements.launchHint.textContent = error.message;
        elements.launchHint.classList.add('error');
      });

    for (const button of elements.songs.querySelectorAll('[data-chart-path]')) {
      button.classList.toggle('selected', button.dataset.chartPath === row.chart_path);
    }
  }

  function renderSongs() {
    const songs = groupedRows();
    elements.songs.replaceChildren();
    elements.count.textContent = `${songs.length} song${songs.length === 1 ? '' : 's'}`;
    if (!songs.length) {
      const empty = node('div', 'empty-state', state.rows.length ? 'No songs match these filters.' : 'No charts indexed yet. Add a folder or rescan to look for supported charts.');
      elements.songs.append(empty);
      return;
    }
    for (const group of songs) {
      const card = node('article', 'song-card');
      const heading = node('div', 'song-heading');
      const title = node('h3', '', group.song.title || 'Untitled song');
      const artist = node('p', 'muted', group.song.artist || 'Artist unknown');
      heading.append(title, artist);
      card.append(heading);
      const difficulties = node('div', 'difficulty-list');
      for (const row of group.rows) {
        const item = node('div', 'difficulty-row');
        const select = node('button', 'difficulty-select', '');
        select.type = 'button';
        select.dataset.chartPath = row.chart_path;
        select.setAttribute('aria-label', `Select ${row.difficulty}, ${row.keys ? `${row.keys} key` : 'unknown keys'}`);
        const labels = node('span', 'difficulty-main');
        labels.append(node('strong', '', row.difficulty || 'Unlabelled'), node('small', '', `${row.keys ? `${row.keys}K` : '?K'} · ${row.mapper || 'Mapper unknown'} · ${String(row.format || '').toUpperCase()}`));
        select.append(labels);
        select.classList.toggle('selected', state.selected?.chart_path === row.chart_path);
        select.addEventListener('click', () => selectRow(row));
        item.append(select);
        if (row.audio_exists) item.append(node('span', 'availability audio-available', 'Audio'));
        else item.append(node('span', 'availability audio-missing', 'No audio'));
        if ((row.warnings || []).length) item.append(node('span', 'availability has-notice', `${row.warnings.length} notice${row.warnings.length === 1 ? '' : 's'}`));
        difficulties.append(item);
      }
      card.append(difficulties);
      elements.songs.append(card);
    }
  }

  function applySnapshot(snapshot, message = '') {
    state.roots = Array.isArray(snapshot.roots) ? snapshot.roots : [];
    state.rows = Array.isArray(snapshot.rows) ? snapshot.rows : [];
    renderRoots();
    renderKeyFilter();
    renderSongs();
    if (state.selected && !state.rows.some(row => row.chart_path === state.selected.chart_path)) {
      state.selected = null;
      elements.audio.pause();
      elements.audio.removeAttribute('src');
      elements.details.hidden = true;
      elements.empty.hidden = false;
    } else if (state.selected) {
      state.selected = state.rows.find(row => row.chart_path === state.selected.chart_path);
      selectRow(state.selected);
    }
    const missing = state.roots.filter(root => !root.exists).length;
    showStatus(message || (missing ? `${missing} folder${missing === 1 ? '' : 's'} unavailable. Rescan after reconnecting or moving them.` : 'Library is up to date.'));
  }

  async function refresh(message = '') {
    elements.rescan.disabled = true;
    elements.rescan.textContent = 'Scanning…';
    try { applySnapshot(await request('/api/rescan', { method: 'POST' }), message || 'Folders rescanned.'); }
    catch (error) { showStatus(error.message, true); }
    finally { elements.rescan.disabled = false; elements.rescan.textContent = 'Rescan folders'; }
  }

  function encodeChart(text) {
    const bytes = new TextEncoder().encode(text);
    let binary = '';
    for (let offset = 0; offset < bytes.length; offset += 0x8000) {
      binary += String.fromCharCode(...bytes.subarray(offset, offset + 0x8000));
    }
    return btoa(binary).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/g, '');
  }

  elements.rootForm.addEventListener('submit', async event => {
    event.preventDefault();
    const path = elements.rootPath.value.trim();
    if (!path) return;
    const submit = elements.rootForm.querySelector('button[type="submit"]');
    submit.disabled = true;
    try {
      applySnapshot(await request('/api/roots', {
        method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ path })
      }), `Added folder: ${path}`);
      elements.rootPath.value = '';
    } catch (error) { showStatus(error.message, true); }
    finally { submit.disabled = false; }
  });

  elements.rescan.addEventListener('click', () => refresh());
  elements.search.addEventListener('input', renderSongs);
  elements.keyFilter.addEventListener('change', renderSongs);
  elements.sort.addEventListener('change', renderSongs);
  elements.audio.addEventListener('error', () => {
    elements.audioLabel.textContent = 'This browser could not play the source audio format.';
  });
  elements.launch.addEventListener('click', () => {
    if (!state.selected?.playerText) return;
    const target = `${state.playerUrl}#osu=${encodeChart(state.selected.playerText)}`;
    const opened = window.open(target, '_blank', 'noopener');
    if (!opened) {
      elements.launchHint.textContent = 'Allow pop-ups for this local page to open the player.';
      elements.launchHint.classList.add('error');
    }
  });

  async function start() {
    try {
      const [config, snapshot] = await Promise.all([request('/api/config'), request('/api/library')]);
      state.playerUrl = config.player_url || state.playerUrl;
      elements.playerLink.href = state.playerUrl;
      elements.editorLink.href = new URL('/editor/', state.playerUrl).toString();
      applySnapshot(snapshot);
    } catch (error) { showStatus(error.message, true); }
  }

  start();
})();
