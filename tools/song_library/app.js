(function () {
  'use strict';

  const $ = id => document.getElementById(id);
  const elements = {
    rootForm: $('root-form'), rootPath: $('root-path'), rootList: $('root-list'), rescan: $('rescan-button'),
    search: $('search-input'), keyFilter: $('key-filter'), difficultyMin: $('difficulty-min'), difficultyMax: $('difficulty-max'),
    favoriteFilter: $('favorite-filter'), sort: $('sort-select'), clearFilters: $('clear-filters'), count: $('result-count'),
    status: $('library-status'), songs: $('song-list'), empty: $('selection-empty'), details: $('selection-details'),
    title: $('selected-title'), byline: $('selected-byline'), difficulty: $('selected-difficulty'), keys: $('selected-keys'),
    format: $('selected-format'), path: $('selected-path'), notices: $('selected-notices'), audio: $('audio-preview'),
    audioEmpty: $('audio-empty'), audioLabel: $('audio-label'), launch: $('launch-button'), launchHint: $('launch-hint'),
    previewToggle: $('preview-toggle'), previewVolume: $('preview-volume'), previewStatus: $('preview-status'),
    lyricsFile: $('lyrics-file'), lyricsChoose: $('lyrics-choose'), lyricsSave: $('lyrics-save'),
    lyricsRemove: $('lyrics-remove'), lyricsLabel: $('lyrics-label'), lyricsStatus: $('lyrics-status'), lyricsPreview: $('lyrics-preview'),
    lyricsOffset: $('lyrics-offset'), lyricsOffsetSave: $('lyrics-offset-save'),
    playerLink: $('player-link'), editorLink: $('editor-link'),
    playlistCount: $('playlist-count'), playlistCreate: $('playlist-create-form'), playlistName: $('playlist-name'),
    playlistSelect: $('playlist-select'), playlistRename: $('playlist-rename-form'), playlistRenameInput: $('playlist-rename'),
    playlistRenameButton: $('playlist-rename-button'), playlistAdd: $('playlist-add-button'), playlistStatus: $('playlist-status'),
    playlistMissing: $('playlist-missing'), playlistItems: $('playlist-items'), playlistStart: $('playlist-start-button')
  };

  const state = { roots: [], rows: [], selected: null, previewRow: null, previewStatus: 'idle', playerUrl: 'http://127.0.0.1:8765/', pendingLrc: null, playlists: [], favorites: new Set(), selectedPlaylistId: '', unavailablePlaylistCharts: new Map() };

  const preview = window.SongPreview.create(elements.audio, ({ status, playing }) => {
    state.previewStatus = status;
    elements.previewStatus.textContent = status;
    elements.previewToggle.textContent = playing ? '暂停试听'
      : status === '正在载入试听' ? '取消试听'
        : preview.canResume() ? '继续试听'
          : status === '试听片段播放完毕' ? '重新试听' : '试听片段';
    elements.previewToggle.disabled = !state.selected?.audio_exists || !state.selected?.audio_path;
  });
  preview.setVolume(elements.previewVolume.value);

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
    if (!response.ok) throw new Error(result.error || `请求失败（${response.status}）`);
    return result;
  }

  async function rescanLibrary() {
    await request('/api/rescan', { method: 'POST' });
    return request('/api/library');
  }

  function parseLrc(text) {
    let sourceOffset = 0;
    for (const match of text.matchAll(/\[offset:([+-]?\d+)\]/gi)) sourceOffset = Number(match[1]);
    const rows = [];
    const tagPattern = /\[(\d+):([0-5]\d)(?:[.:](\d{1,3}))?\]/g;
    for (const rawLine of text.replace(/^\uFEFF/, '').split(/\r?\n/)) {
      const line = rawLine.trim();
      const firstTag = line.match(/^\[\d+:[0-5]\d(?:[.:]\d{1,3})?\]/);
      if (!firstTag) continue;
      const tags = line.match(/^(?:\[\d+:[0-5]\d(?:[.:]\d{1,3})?\])+/)[0];
      const lyric = line.slice(tags.length).trim();
      if (!lyric) continue;
      for (const match of tags.matchAll(tagPattern)) {
        const fraction = match[3] || '';
        const milliseconds = Number(fraction.padEnd(3, '0'));
        rows.push({ time: (Number(match[1]) * 60 + Number(match[2])) * 1000 + milliseconds + sourceOffset, text: lyric });
      }
    }
    return rows.sort((a, b) => a.time - b.time);
  }

  function formatTime(milliseconds) {
    const time = Math.max(0, milliseconds);
    const minutes = Math.floor(time / 60000);
    const seconds = Math.floor(time / 1000) % 60;
    const hundredths = Math.floor(time % 1000 / 10);
    return `${String(minutes).padStart(2, '0')}:${String(seconds).padStart(2, '0')}.${String(hundredths).padStart(2, '0')}`;
  }

  function renderLyrics(record) {
    const lines = record ? parseLrc(record.lrc_text) : [];
    elements.lyricsPreview.replaceChildren();
    for (const line of lines.slice(0, 12)) {
      const item = node('li', 'lyrics-preview-line');
      item.append(node('time', '', formatTime(line.time)), node('span', '', line.text));
      elements.lyricsPreview.append(item);
    }
    elements.lyricsLabel.textContent = record ? `${lines.length} 句` : '未导入';
    const hasSavedLyrics = Boolean(state.selected?.lyrics);
    elements.lyricsRemove.hidden = !hasSavedLyrics;
    elements.lyricsRemove.disabled = !hasSavedLyrics;
    const offsetMs = record?.offset_ms ?? state.selected?.lyrics?.offset_ms ?? 0;
    elements.lyricsOffset.value = String(offsetMs);
    const canAdjustOffset = hasSavedLyrics && state.pendingLrc === null;
    elements.lyricsOffset.disabled = !canAdjustOffset;
    elements.lyricsOffsetSave.disabled = !canAdjustOffset;
    if (!record) elements.lyricsStatus.textContent = '可选择 LRC 文件导入。歌词保存在本机设置中，不会修改谱面。';
  }

  async function loadLyrics(row) {
    elements.lyricsPreview.replaceChildren();
    elements.lyricsLabel.textContent = '读取中…';
    elements.lyricsStatus.textContent = '正在读取这首歌保存的歌词…';
    try {
      const url = new URL('/api/lyrics', window.location.href);
      url.searchParams.set('song_id', row.song_id);
      const result = await request(url);
      if (state.selected !== row || state.pendingLrc !== null) return;
      row.lyrics = result.lyrics;
      renderLyrics(row.lyrics);
    } catch (error) {
      if (state.selected !== row) return;
      elements.lyricsLabel.textContent = '读取失败';
      elements.lyricsStatus.textContent = error.message;
      elements.lyricsStatus.classList.add('error');
    }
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

  function scoreHistoryUrl(row) {
    const url = new URL('/score-history/', state.playerUrl);
    url.searchParams.set('song_id', row.song_id);
    url.searchParams.set('difficulty', row.difficulty);
    return url.toString();
  }

  function formatScore(value) {
    const score = Number(value);
    return value != null && Number.isFinite(score) ? Math.round(score).toLocaleString('zh-CN') : '—';
  }

  function scoreDisplay(row, className = 'score-preview') {
    const summary = row.score_summary || {};
    const display = node('div', className);
    if (!summary.best && !summary.recent) {
      display.append(node('span', 'score-empty', '暂无成绩'));
    } else {
      display.append(
        node('span', 'score-best', `最佳 ${formatScore(summary.best?.score)}`),
        node('span', 'score-recent', `最近 ${formatScore(summary.recent?.score)}`)
      );
    }
    const history = node('a', 'score-history-link', '成绩历史');
    history.href = scoreHistoryUrl(row);
    display.append(history);
    return display;
  }

  function selectedScoreDisplay(row) {
    let display = elements.details.querySelector('.selected-score-summary');
    if (!display) {
      display = scoreDisplay(row, 'selected-score-summary');
      elements.difficulty.closest('.metadata-pills').after(display);
    } else {
      display.replaceWith(scoreDisplay(row, 'selected-score-summary'));
    }
  }

  function playlistItemRow(item) {
    return state.rows.find(row => row.chart_path === item.chart_path && (row.chart_index ?? null) === (item.chart_index ?? null));
  }

  function sameChart(left, right) {
    return left?.chart_path === right?.chart_path && (left?.chart_index ?? null) === (right?.chart_index ?? null);
  }

  function playlistChartKey(item) {
    return `${item.chart_path}\n${item.chart_index ?? ''}`;
  }

  function selectedPlaylist() {
    return state.playlists.find(playlist => String(playlist.id) === state.selectedPlaylistId) || null;
  }

  function playlistEndpoint(playlistId, suffix = '') {
    return `/api/playlists/${encodeURIComponent(playlistId)}${suffix}`;
  }

  async function refreshPlaylists(message = '') {
    const snapshot = await request('/api/playlists');
    state.playlists = Array.isArray(snapshot.playlists) ? snapshot.playlists : [];
    state.favorites = new Set(Array.isArray(snapshot.favorites) ? snapshot.favorites : []);
    state.selectedPlaylistId = state.playlists.some(playlist => String(playlist.id) === state.selectedPlaylistId)
      ? state.selectedPlaylistId : String(state.playlists[0]?.id || '');
    renderSongs();
    renderPlaylists();
    if (message) elements.playlistStatus.textContent = message;
  }

  function renderPlaylists() {
    const previous = state.selectedPlaylistId;
    elements.playlistSelect.replaceChildren();
    if (!state.playlists.length) {
      elements.playlistSelect.append(new Option('暂无歌单', ''));
    } else {
      for (const playlist of state.playlists) {
        elements.playlistSelect.append(new Option(playlist.name, String(playlist.id)));
      }
      elements.playlistSelect.value = previous;
    }
    const playlist = selectedPlaylist();
    const items = Array.isArray(playlist?.items) ? playlist.items : [];
    elements.playlistCount.textContent = `${state.playlists.length} 个`;
    elements.playlistRenameInput.value = playlist?.name || '';
    elements.playlistRenameInput.disabled = !playlist;
    elements.playlistRenameButton.disabled = !playlist;
    elements.playlistAdd.disabled = !playlist || !state.selected;
    elements.playlistItems.replaceChildren();
    elements.playlistMissing.replaceChildren();
    const missing = [];

    for (const [index, item] of items.entries()) {
      const row = playlistItemRow(item);
      const checkError = state.unavailablePlaylistCharts.get(playlistChartKey(item));
      const resourceIssue = checkError || (!row ? '找不到谱面文件' : !row.audio_path ? '谱面未指定音频文件' : !row.audio_exists ? '缺少音频文件' : '');
      if (resourceIssue) missing.push({ item, index, row, resourceIssue });
      const entry = node('li', `playlist-item${resourceIssue ? ' missing' : ''}`);
      const label = node('div', 'playlist-item-label');
      label.append(node('strong', '', `${index + 1}. ${item.title || row?.title || '歌曲'}`));
      label.append(node('span', '', `${item.difficulty || row?.difficulty || '未命名难度'} · ${resourceIssue || '资源可用'}`));
      const actions = node('div', 'playlist-item-actions');
      const up = node('button', 'quiet-button', '上移');
      up.type = 'button';
      up.disabled = index === 0;
      up.setAttribute('aria-label', `将第 ${index + 1} 项上移`);
      up.addEventListener('click', () => movePlaylistItem(index, -1));
      const down = node('button', 'quiet-button', '下移');
      down.type = 'button';
      down.disabled = index === items.length - 1;
      down.setAttribute('aria-label', `将第 ${index + 1} 项下移`);
      down.addEventListener('click', () => movePlaylistItem(index, 1));
      const remove = node('button', 'quiet-button', '移除');
      remove.type = 'button';
      remove.addEventListener('click', () => removePlaylistItem(item));
      actions.append(up, down, remove);
      entry.append(label, actions);
      elements.playlistItems.append(entry);
    }

    elements.playlistMissing.hidden = !missing.length;
    if (missing.length) {
      elements.playlistMissing.append(node('strong', '', '启动前需要处理这些资源：'));
      for (const { item, resourceIssue } of missing) {
        const warning = node('div', 'playlist-missing-row');
        const name = node('span', '', `${item.title || '歌曲'} — ${item.difficulty || '未命名难度'}（${resourceIssue}）`);
        const remove = node('button', 'quiet-button', '从歌单移除');
        remove.type = 'button';
        remove.addEventListener('click', () => removePlaylistItem(item));
        warning.append(name, remove);
        elements.playlistMissing.append(warning);
      }
    }
    elements.playlistStart.disabled = !playlist || !items.length || missing.length > 0;
    if (!playlist) elements.playlistStatus.textContent = '创建歌单后，选择谱面并加入游玩顺序。';
    else if (missing.length) elements.playlistStatus.textContent = '歌单有不可用资源；请移除对应项目后再开始。';
    else if (!items.length) elements.playlistStatus.textContent = '选择一张难度谱面，再加入当前歌单。';
    else elements.playlistStatus.textContent = `共 ${items.length} 张谱面，按列表顺序连续游玩。`;
  }

  async function toggleFavorite(songId) {
    const favorite = !state.favorites.has(songId);
    try {
      await request('/api/favorites', {
        method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ song_id: songId, favorite })
      });
      await refreshPlaylists(favorite ? '已收藏歌曲。' : '已取消收藏。');
    } catch (error) { showStatus(error.message, true); }
  }

  async function addSelectedToPlaylist() {
    const playlist = selectedPlaylist();
    const row = state.selected;
    if (!playlist || !row) return;
    elements.playlistAdd.disabled = true;
    try {
      await request(`${playlistEndpoint(playlist.id)}/items`, {
        method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ song_id: row.song_id, chart_path: row.chart_path, title: row.title, artist: row.artist, difficulty: row.difficulty, format: row.format, chart_index: row.chart_index, audio_path: row.audio_path, audio_exists: row.audio_exists })
      });
      await refreshPlaylists(`已将「${row.title} — ${row.difficulty}」加入歌单。`);
    } catch (error) { elements.playlistStatus.textContent = error.message; }
    finally { elements.playlistAdd.disabled = !selectedPlaylist() || !state.selected; }
  }

  async function removePlaylistItem(item) {
    const playlist = selectedPlaylist();
    if (!playlist) return;
    try {
      await request(`${playlistEndpoint(playlist.id)}/items`, {
        method: 'DELETE', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ chart_path: item.chart_path, chart_index: item.chart_index })
      });
      await refreshPlaylists('已从歌单移除该谱面。');
    } catch (error) { elements.playlistStatus.textContent = error.message; }
  }

  async function movePlaylistItem(index, delta) {
    const playlist = selectedPlaylist();
    if (!playlist) return;
    try {
      await request(`${playlistEndpoint(playlist.id)}/items/order`, {
        method: 'PATCH', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ from_index: index, to_index: index + delta })
      });
      await refreshPlaylists('已调整歌单顺序。');
    } catch (error) { elements.playlistStatus.textContent = error.message; }
  }

  function renderRoots() {
    elements.rootList.replaceChildren();
    if (!state.roots.length) {
      const empty = node('li', 'root-empty', '尚未添加文件夹。添加谱面目录以建立曲库。');
      elements.rootList.append(empty);
      return;
    }
    for (const root of state.roots) {
      const item = node('li', `root-item${root.exists ? '' : ' missing'}`);
      const info = node('div', 'root-info');
      info.append(node('code', '', root.path));
      info.append(node('span', 'root-state', root.exists ? '可用' : '未找到目录'));
      const remove = node('button', 'quiet-button', '移除');
      remove.type = 'button';
      remove.setAttribute('aria-label', `从曲库移除 ${root.path}`);
      remove.addEventListener('click', async () => {
        try {
          await request('/api/roots', {
            method: 'DELETE', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ path: root.path })
          });
          const snapshot = await request('/api/library');
          applySnapshot(snapshot, `已从曲库移除目录：${root.path}`);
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
    const favoriteFilter = elements.favoriteFilter.value;
    const query = elements.search.value.trim().toLocaleLowerCase();
    const field = elements.sort.value;
    const minDifficulty = elements.difficultyMin.value === '' ? null : elements.difficultyMin.valueAsNumber;
    const maxDifficulty = elements.difficultyMax.value === '' ? null : elements.difficultyMax.valueAsNumber;
    const hasDifficultyRange = minDifficulty !== null || maxDifficulty !== null;
    const songs = [];
    for (const rows of groups.values()) {
      if (favoriteFilter === 'favorites' && !state.favorites.has(rows[0].song_id)) continue;
      const matching = rows.filter(row => {
        const od = row.overall_difficulty;
        const matchesDifficulty = !hasDifficultyRange || (Number.isFinite(od)
          && (minDifficulty === null || od >= minDifficulty)
          && (maxDifficulty === null || od <= maxDifficulty));
        return matchesDifficulty && (key === 'all' || String(row.keys ?? 'unknown') === key)
          && (!query || rowText(row).includes(query));
      });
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
    elements.keyFilter.replaceChildren(new Option('全部键数', 'all'));
    for (const key of keys) elements.keyFilter.add(new Option(`${key} 键`, String(key)));
    if ([...elements.keyFilter.options].some(option => option.value === previous)) elements.keyFilter.value = previous;
  }

  function startPreview(row) {
    if (!sameChart(state.selected, row)) selectRow(row);
    if (!row.audio_exists || !row.audio_path) {
      state.previewRow = null;
      elements.previewStatus.textContent = '此难度没有可试听音频。';
      elements.previewToggle.disabled = true;
      return;
    }
    if (sameChart(state.previewRow, row) && ['正在载入试听', '正在试听'].includes(state.previewStatus)) return;
    state.previewRow = row;
    preview.play(sourceUrl('/api/audio', row.audio_path), row.preview_time_ms);
  }

  function selectRow(row) {
    if (!sameChart(state.selected, row)) {
      preview.stop(true);
      state.previewRow = null;
    }
    state.selected = row;
    renderPlaylists();
    state.pendingLrc = null;
    elements.lyricsFile.value = '';
    elements.lyricsSave.disabled = true;
    elements.lyricsRemove.hidden = true;
    elements.lyricsRemove.disabled = true;
    elements.lyricsOffset.value = '0';
    elements.lyricsOffset.disabled = true;
    elements.lyricsOffsetSave.disabled = true;
    elements.lyricsStatus.classList.remove('error');
    elements.empty.hidden = true;
    elements.details.hidden = false;
    elements.title.textContent = row.title || '未命名歌曲';
    elements.byline.textContent = [row.artist, row.mapper ? `谱师：${row.mapper}` : ''].filter(Boolean).join(' · ');
    elements.difficulty.textContent = row.difficulty || '未命名难度';
    elements.keys.textContent = row.keys ? `${row.keys} 键` : '键数未知';
    elements.format.textContent = String(row.format || '').toUpperCase();
    elements.path.textContent = row.chart_path;
    selectedScoreDisplay(row);

    elements.notices.replaceChildren();
    for (const warning of row.warnings || []) {
      const notice = node('p', 'notice-line', warning);
      elements.notices.append(notice);
    }

    elements.audio.hidden = !row.audio_exists || !row.audio_path;
    elements.audioEmpty.hidden = elements.audio.hidden;
    elements.audioLabel.textContent = row.audio_exists && row.audio_path ? row.audio_path.split(/[\\/]/).pop() : '没有可用音频';
    elements.previewToggle.disabled = !row.audio_exists || !row.audio_path;

    elements.launch.disabled = true;
    elements.launch.textContent = '正在准备谱面…';
    elements.launchHint.textContent = '正在从源文件准备可游玩的谱面…';
    elements.launchHint.classList.remove('error');
    loadLyrics(row);
    fetch(chartUrl(row))
      .then(async response => {
        if (!response.ok) {
          let body = {};
          try { body = await response.json(); } catch (_) {}
          throw new Error(body.error || `无法准备谱面（${response.status}）`);
        }
        return response.text();
      })
      .then(text => {
        if (state.selected !== row) return;
        row.playerText = text;
        elements.launch.disabled = false;
        elements.launch.textContent = '在 Ghost Race 中游玩';
        elements.launchHint.textContent = row.format === 'osu' ? '将在 Ghost Race 中打开此谱面。' : '将谱面转换为 osu!mania 格式后在 Ghost Race 中打开。';
      })
      .catch(error => {
        if (state.selected !== row) return;
        elements.launch.disabled = true;
        elements.launch.textContent = '无法打开谱面';
        elements.launchHint.textContent = error.message;
        elements.launchHint.classList.add('error');
      });

    for (const button of elements.songs.querySelectorAll('.difficulty-select[data-chart-path]')) {
      const chartIndex = button.dataset.chartIndex ? Number(button.dataset.chartIndex) : null;
      button.classList.toggle('selected', button.dataset.chartPath === row.chart_path && chartIndex === (row.chart_index ?? null));
    }
  }

  function renderSongs() {
    const songs = groupedRows();
    elements.songs.replaceChildren();
    const chartCount = songs.reduce((total, group) => total + group.rows.length, 0);
    elements.count.textContent = `${songs.length} 首歌曲 · ${chartCount} 张谱面`;
    if (!songs.length) {
      const empty = node('div', 'empty-state', state.rows.length ? '没有符合筛选条件的歌曲。' : '尚未索引谱面。添加目录或重新扫描以查找支持的谱面。');
      elements.songs.append(empty);
      return;
    }
    for (const group of songs) {
      const card = node('article', 'song-card');
      const heading = node('div', 'song-heading');
      const title = node('h3', '', group.song.title || '未命名歌曲');
      const artist = node('p', 'muted', group.song.artist || '艺术家未知');
      const summary = node('div', 'song-title-block');
      summary.append(title, artist);
      const favorite = state.favorites.has(group.song.song_id);
      const favoriteButton = node('button', `favorite-toggle${favorite ? ' is-favorite' : ''}`, favorite ? '★ 已收藏' : '☆ 收藏');
      favoriteButton.type = 'button';
      favoriteButton.setAttribute('aria-pressed', String(favorite));
      favoriteButton.setAttribute('aria-label', favorite ? `取消收藏 ${group.song.title}` : `收藏 ${group.song.title}`);
      favoriteButton.addEventListener('click', () => toggleFavorite(group.song.song_id));
      heading.append(summary, favoriteButton);
      card.append(heading);
      const difficulties = node('div', 'difficulty-list');
      for (const row of group.rows) {
        const entry = node('div', 'difficulty-entry');
        const item = node('div', 'difficulty-row');
        const select = node('button', 'difficulty-select', '');
        select.type = 'button';
        select.dataset.chartPath = row.chart_path;
        select.dataset.chartIndex = row.chart_index == null ? '' : String(row.chart_index);
        select.setAttribute('aria-label', `选择 ${row.difficulty}，${row.keys ? `${row.keys} 键` : '键数未知'}`);
        const labels = node('span', 'difficulty-main');
        const odLabel = Number.isFinite(row.overall_difficulty) ? `OD ${row.overall_difficulty}` : '';
        labels.append(node('strong', '', row.difficulty || '未命名难度'), node('small', '', [row.keys ? `${row.keys} 键` : '? 键', odLabel, row.mapper || '谱师未知', String(row.format || '').toUpperCase()].filter(Boolean).join(' · ')));
        select.append(labels);
        select.classList.toggle('selected', sameChart(state.selected, row));
        select.addEventListener('click', () => selectRow(row));
        item.append(select);
        const previewButton = node('button', 'preview-trigger', '试听');
        previewButton.type = 'button';
        previewButton.dataset.chartPath = row.chart_path;
        previewButton.dataset.chartIndex = row.chart_index == null ? '' : String(row.chart_index);
        previewButton.disabled = !row.audio_exists || !row.audio_path;
        previewButton.setAttribute('aria-label', `试听 ${row.title || '未命名歌曲'} · ${row.difficulty || '未命名难度'}`);
        previewButton.addEventListener('click', () => startPreview(row));
        item.append(previewButton);
        if (row.audio_exists) item.append(node('span', 'availability audio-available', '有音频'));
        else item.append(node('span', 'availability audio-missing', '无音频'));
        if ((row.warnings || []).length) item.append(node('span', 'availability has-notice', `${row.warnings.length} 条提示`));
        entry.addEventListener('mouseenter', () => startPreview(row));
        entry.append(item, scoreDisplay(row));
        difficulties.append(entry);
      }
      card.append(difficulties);
      elements.songs.append(card);
    }
  }

  function applySnapshot(snapshot, message = '') {
    state.roots = Array.isArray(snapshot.roots) ? snapshot.roots : [];
    state.rows = Array.isArray(snapshot.rows) ? snapshot.rows : [];
    state.unavailablePlaylistCharts.clear();
    const selected = state.selected && state.rows.find(row => sameChart(row, state.selected));
    if (state.selected && !selected) {
      preview.stop(true);
      state.previewRow = null;
      state.selected = null;
      elements.details.hidden = true;
      elements.empty.hidden = false;
    } else if (selected) {
      state.selected = selected;
    }
    renderRoots();
    renderKeyFilter();
    renderSongs();
    if (selected) {
      selectRow(state.selected);
    } else {
      renderPlaylists();
    }
    const missing = state.roots.filter(root => !root.exists).length;
    showStatus(message || (missing ? `${missing} 个目录不可用。重新连接或移动后请重新扫描。` : '曲库已更新。'));
  }

  async function refresh(message = '') {
    elements.rescan.disabled = true;
    elements.rescan.textContent = '正在扫描…';
    try { applySnapshot(await rescanLibrary(), message || '目录扫描完成。'); }
    catch (error) { showStatus(error.message, true); }
    finally { elements.rescan.disabled = false; elements.rescan.textContent = '重新扫描目录'; }
  }

  function encodeChart(text) {
    const bytes = new TextEncoder().encode(text);
    let binary = '';
    for (let offset = 0; offset < bytes.length; offset += 0x8000) {
      binary += String.fromCharCode(...bytes.subarray(offset, offset + 0x8000));
    }
    return btoa(binary).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/g, '');
  }

  function playerTarget(row, playerText, playlistId = '') {
    const url = new URL(state.playerUrl);
    url.searchParams.set('song_id', row.song_id);
    if (row.audio_exists && row.audio_path) url.searchParams.set('audio', sourceUrl('/api/audio', row.audio_path));
    url.searchParams.set('library_url', window.location.origin);
    if (playlistId) {
      url.searchParams.set('playlist_id', playlistId);
      url.searchParams.set('playlist_index', '0');
      url.searchParams.set('autostart', '1');
    }
    return `${url.toString()}#osu=${encodeChart(playerText)}`;
  }

  async function verifyPlaylistItem(item, row) {
    if (!row || !row.audio_exists || !row.audio_path) {
      throw new Error(`${item.title || '歌曲'} — ${item.difficulty || '未命名难度'} 缺少谱面或音频资源`);
    }
    const chartResponse = await fetch(chartUrl(row), { cache: 'no-store' });
    if (!chartResponse.ok) {
      throw new Error(`${item.title || '歌曲'} — ${item.difficulty || '未命名难度'} 的谱面不可用`);
    }
    const audioUrl = sourceUrl('/api/audio', row.audio_path);
    const audioResponse = await fetch(audioUrl, { headers: { Range: 'bytes=0-0' }, cache: 'no-store' });
    if (!audioResponse.ok) {
      throw new Error(`${item.title || '歌曲'} — ${item.difficulty || '未命名难度'} 的音频不可用`);
    }
    return { playerText: await chartResponse.text(), audioUrl };
  }

  async function startPlaylist() {
    const playlist = selectedPlaylist();
    if (!playlist) return;
    const opened = window.open('about:blank', '_blank');
    if (!opened) {
      elements.playlistStatus.textContent = '请允许此本地页面打开弹出窗口，以启动歌单。';
      return;
    }
    opened.opener = null;
    elements.playlistStart.disabled = true;
    elements.playlistStatus.textContent = '正在检查歌单资源…';
    let failureMessage = '';
    try {
      applySnapshot(await rescanLibrary());
      const current = selectedPlaylist();
      const items = Array.isArray(current?.items) ? current.items : [];
      const unavailable = items.filter(item => {
        const row = playlistItemRow(item);
        return !row || !row.audio_exists || !row.audio_path;
      });
      if (unavailable.length || !items.length) {
        opened.close();
        renderPlaylists();
        return;
      }
      const first = playlistItemRow(items[0]);
      let firstResources;
      let failedCount = 0;
      for (const item of items) {
        const row = playlistItemRow(item);
        try {
          const resources = await verifyPlaylistItem(item, row);
          if (sameChart(item, items[0])) firstResources = resources;
        } catch (error) {
          state.unavailablePlaylistCharts.set(playlistChartKey(item), error.message);
          failedCount += 1;
          continue;
        }
        state.unavailablePlaylistCharts.delete(playlistChartKey(item));
      }
      if (failedCount) {
        opened.close();
        renderPlaylists();
        failureMessage = `${failedCount} 项歌单资源无法读取，请查看缺失资源列表中的具体原因并移除对应项目。`;
        return;
      }
      preview.stop(true);
      state.previewRow = null;
      opened.location = playerTarget(first, firstResources.playerText, String(current.id));
      elements.playlistStatus.textContent = `正在启动「${current.name}」。`;
    } catch (error) {
      opened.close();
      failureMessage = `歌单启动失败：${error.message}`;
    } finally {
      renderPlaylists();
      if (failureMessage) elements.playlistStatus.textContent = failureMessage;
    }
  }

  elements.rootForm.addEventListener('submit', async event => {
    event.preventDefault();
    const path = elements.rootPath.value.trim();
    if (!path) return;
    const submit = elements.rootForm.querySelector('button[type="submit"]');
    submit.disabled = true;
    try {
      await request('/api/roots', {
        method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ path })
      });
      applySnapshot(await request('/api/library'), `已添加目录：${path}`);
      elements.rootPath.value = '';
    } catch (error) { showStatus(error.message, true); }
    finally { submit.disabled = false; }
  });

  elements.rescan.addEventListener('click', () => refresh());
  elements.previewToggle.addEventListener('click', () => {
    if (preview.isPlaying() || state.previewStatus === '正在载入试听') preview.pause();
    else if (preview.canResume()) preview.resume();
    else if (state.selected) startPreview(state.selected);
  });
  elements.previewVolume.addEventListener('input', () => preview.setVolume(elements.previewVolume.value));
  elements.search.addEventListener('input', renderSongs);
  elements.keyFilter.addEventListener('change', renderSongs);
  elements.difficultyMin.addEventListener('input', renderSongs);
  elements.difficultyMax.addEventListener('input', renderSongs);
  elements.favoriteFilter.addEventListener('change', renderSongs);
  elements.sort.addEventListener('change', renderSongs);
  elements.clearFilters.addEventListener('click', () => {
    elements.search.value = '';
    elements.keyFilter.value = 'all';
    elements.difficultyMin.value = '';
    elements.difficultyMax.value = '';
    elements.favoriteFilter.value = 'all';
    renderSongs();
    elements.search.focus();
  });
  elements.playlistSelect.addEventListener('change', () => {
    state.selectedPlaylistId = elements.playlistSelect.value;
    renderPlaylists();
  });
  elements.playlistCreate.addEventListener('submit', async event => {
    event.preventDefault();
    const submit = elements.playlistCreate.querySelector('button[type="submit"]');
    submit.disabled = true;
    try {
      const playlist = await request('/api/playlists', {
        method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ name: elements.playlistName.value })
      });
      state.selectedPlaylistId = String(playlist.id);
      elements.playlistName.value = '';
      await refreshPlaylists(`已创建歌单「${playlist.name}」。`);
    } catch (error) { elements.playlistStatus.textContent = error.message; }
    finally { submit.disabled = false; }
  });
  elements.playlistRename.addEventListener('submit', async event => {
    event.preventDefault();
    const playlist = selectedPlaylist();
    if (!playlist) return;
    elements.playlistRenameButton.disabled = true;
    try {
      const renamed = await request(playlistEndpoint(playlist.id), {
        method: 'PATCH', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ name: elements.playlistRenameInput.value })
      });
      await refreshPlaylists(`已将歌单重命名为「${renamed.name}」。`);
    } catch (error) { elements.playlistStatus.textContent = error.message; }
    finally { elements.playlistRenameButton.disabled = !selectedPlaylist(); }
  });
  elements.playlistAdd.addEventListener('click', () => addSelectedToPlaylist());
  elements.playlistStart.addEventListener('click', () => startPlaylist());
  elements.lyricsChoose.addEventListener('click', () => elements.lyricsFile.click());
  elements.lyricsFile.addEventListener('change', async () => {
    const file = elements.lyricsFile.files?.[0];
    const row = state.selected;
    if (!file || !row) return;
    try {
      const text = await file.text();
      if (state.selected !== row) return;
      const lines = parseLrc(text);
      if (!lines.length) throw new Error('文件中没有有效的 LRC 时间标签和歌词。');
      state.pendingLrc = text;
      renderLyrics({ lrc_text: text });
      elements.lyricsStatus.classList.remove('error');
      elements.lyricsStatus.textContent = `已读取 ${file.name}，共 ${lines.length} 句；点击“导入并保存”完成导入。`;
      elements.lyricsSave.disabled = false;
    } catch (error) {
      if (state.selected !== row) return;
      state.pendingLrc = null;
      elements.lyricsLabel.textContent = '文件无效';
      elements.lyricsStatus.textContent = error.message;
      elements.lyricsStatus.classList.add('error');
      elements.lyricsSave.disabled = true;
    }
  });
  elements.lyricsSave.addEventListener('click', async () => {
    const row = state.selected;
    if (!row || state.pendingLrc == null) return;
    elements.lyricsSave.disabled = true;
    elements.lyricsStatus.classList.remove('error');
    elements.lyricsStatus.textContent = '正在保存歌词…';
    try {
      const result = await request('/api/lyrics', {
        method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ song_id: row.song_id, lrc_text: state.pendingLrc })
      });
      if (state.selected !== row) return;
      row.lyrics = result.lyrics;
      state.pendingLrc = null;
      elements.lyricsFile.value = '';
      renderLyrics(row.lyrics);
      elements.lyricsStatus.textContent = `已导入并保存 ${parseLrc(row.lyrics.lrc_text).length} 句歌词。`;
    } catch (error) {
      if (state.selected !== row) return;
      elements.lyricsStatus.textContent = error.message;
      elements.lyricsStatus.classList.add('error');
      elements.lyricsSave.disabled = false;
    }
  });
  elements.lyricsRemove.addEventListener('click', async () => {
    const row = state.selected;
    if (!row) return;
    elements.lyricsRemove.disabled = true;
    elements.lyricsStatus.classList.remove('error');
    elements.lyricsStatus.textContent = '正在移除歌词…';
    try {
      await request('/api/lyrics', {
        method: 'DELETE', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ song_id: row.song_id })
      });
      if (state.selected !== row) return;
      row.lyrics = null;
      state.pendingLrc = null;
      renderLyrics(null);
      elements.lyricsFile.value = '';
      elements.lyricsStatus.textContent = '已移除这首歌的同步歌词。';
    } catch (error) {
      if (state.selected !== row) return;
      elements.lyricsStatus.textContent = error.message;
      elements.lyricsStatus.classList.add('error');
    } finally {
      if (state.selected === row) elements.lyricsRemove.disabled = false;
    }
  });
  elements.lyricsOffsetSave.addEventListener('click', async () => {
    const row = state.selected;
    const offsetMs = Number(elements.lyricsOffset.value);
    if (!row?.lyrics || state.pendingLrc !== null) return;
    if (!Number.isInteger(offsetMs) || offsetMs < -10000 || offsetMs > 10000) {
      elements.lyricsStatus.textContent = '歌词偏移必须是 −10000 至 +10000 的整数毫秒。';
      elements.lyricsStatus.classList.add('error');
      return;
    }
    elements.lyricsOffset.disabled = true;
    elements.lyricsOffsetSave.disabled = true;
    elements.lyricsStatus.classList.remove('error');
    elements.lyricsStatus.textContent = '正在保存歌词偏移…';
    try {
      const result = await request('/api/lyrics', {
        method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ song_id: row.song_id, offset_ms: offsetMs })
      });
      if (state.selected !== row) return;
      row.lyrics = result.lyrics;
      renderLyrics(row.lyrics);
      elements.lyricsStatus.textContent = `已为这首歌保存 ${offsetMs >= 0 ? '+' : ''}${offsetMs} ms 偏移。`;
    } catch (error) {
      if (state.selected !== row) return;
      elements.lyricsStatus.textContent = error.message;
      elements.lyricsStatus.classList.add('error');
    } finally {
      if (state.selected === row) {
        elements.lyricsOffset.disabled = !row.lyrics;
        elements.lyricsOffsetSave.disabled = !row.lyrics;
      }
    }
  });
  elements.audio.addEventListener('error', () => {
    elements.audioLabel.textContent = '此浏览器无法播放该音频格式。';
  });
  elements.launch.addEventListener('click', () => {
    if (!state.selected?.playerText) return;
    preview.stop(true);
    state.previewRow = null;
    const url = new URL(state.playerUrl);
    url.searchParams.set('song_id', state.selected.song_id);
    url.searchParams.set('library_url', window.location.origin);
    if (state.selected.audio_exists && state.selected.audio_path) {
      url.searchParams.set('audio', sourceUrl('/api/audio', state.selected.audio_path));
    }
    const target = `${url.toString()}#osu=${encodeChart(state.selected.playerText)}`;
    const opened = window.open(target, '_blank', 'noopener');
    if (!opened) {
      elements.launchHint.textContent = '请允许此本地页面打开弹出窗口，以启动游戏。';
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
      await refreshPlaylists();
    } catch (error) { showStatus(error.message, true); }
  }

  start();
})();
