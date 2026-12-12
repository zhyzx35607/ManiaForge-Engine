(function (root, factory) {
  const api = factory(root);
  if (typeof module === 'object' && module.exports) module.exports = api;
  if (root) root.ScoreHistoryView = api;
  if (root && root.document) api.mount(root.document);
})(typeof globalThis !== 'undefined' ? globalThis : this, function (root) {
  'use strict';

  const number = value => Number.isFinite(Number(value)) ? Number(value) : 0;

  function formatScore(value) {
    return Math.round(number(value)).toLocaleString('zh-CN');
  }

  function formatAccuracy(value) {
    const accuracy = number(value);
    return `${(accuracy <= 1 ? accuracy * 100 : accuracy).toFixed(2)}%`;
  }

  function dateValue(value) {
    const parsed = Date.parse(value || '');
    return Number.isFinite(parsed) ? parsed : 0;
  }

  function formatDate(value) {
    const timestamp = dateValue(value);
    return timestamp ? new Date(timestamp).toLocaleString('zh-CN', { dateStyle: 'medium', timeStyle: 'short' }) : '未知时间';
  }

  function escapeHtml(value) {
    return String(value ?? '').replace(/[&<>"']/g, character => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[character]);
  }

  function songTitle(record) {
    return record.chart_title || record.title || record.chart_id || '未命名歌曲';
  }

  function songId(record) {
    return String(record.song_id || record.chart_id || songTitle(record));
  }

  function chartDifficulty(record) {
    return record.chart?.difficulty || record.difficulty || '未知难度';
  }

  function svgNode(doc, name, attributes) {
    const element = doc.createElementNS('http://www.w3.org/2000/svg', name);
    for (const [key, value] of Object.entries(attributes)) element.setAttribute(key, String(value));
    return element;
  }

  function makeTrend(doc, records) {
    if (!records.length) return null;
    const ordered = records.slice().sort((left, right) => dateValue(left.played_at) - dateValue(right.played_at));
    let best = 0;
    const points = ordered.map(record => {
      best = Math.max(best, number(record.score));
      return { played_at: record.played_at, score: best };
    });
    const width = 760;
    const height = 230;
    const pad = { left: 72, right: 20, top: 20, bottom: 36 };
    const max = Math.max(1, ...points.map(point => point.score));
    const x = index => points.length < 2 ? (width - pad.left - pad.right) / 2 + pad.left : pad.left + index / (points.length - 1) * (width - pad.left - pad.right);
    const y = score => height - pad.bottom - score / max * (height - pad.top - pad.bottom);
    const svg = svgNode(doc, 'svg', { viewBox: `0 0 ${width} ${height}`, role: 'img', 'aria-label': '个人最高分变化曲线' });
    for (let step = 0; step <= 2; step++) {
      const score = Math.round(max * (1 - step / 2));
      const lineY = y(score);
      svg.append(svgNode(doc, 'line', { x1: pad.left, y1: lineY, x2: width - pad.right, y2: lineY, class: 'grid-line' }));
      const label = svgNode(doc, 'text', { x: pad.left - 10, y: lineY + 4, class: 'axis-label', 'text-anchor': 'end' });
      label.textContent = formatScore(score);
      svg.append(label);
    }
    const polyline = svgNode(doc, 'polyline', { points: points.map((point, index) => `${x(index)},${y(point.score)}`).join(' '), class: 'trend-line' });
    svg.append(polyline);
    points.forEach((point, index) => {
      const circle = svgNode(doc, 'circle', { cx: x(index), cy: y(point.score), r: points.length > 24 ? 3 : 4.5, class: 'trend-point' });
      const title = svgNode(doc, 'title', {});
      title.textContent = `${formatDate(point.played_at)} · ${formatScore(point.score)}`;
      circle.append(title);
      svg.append(circle);
    });
    const first = svgNode(doc, 'text', { x: pad.left, y: height - 10, class: 'axis-label' });
    first.textContent = new Date(dateValue(points[0].played_at)).toLocaleDateString('zh-CN');
    const last = svgNode(doc, 'text', { x: width - pad.right, y: height - 10, class: 'axis-label', 'text-anchor': 'end' });
    last.textContent = new Date(dateValue(points[points.length - 1].played_at)).toLocaleDateString('zh-CN');
    svg.append(first, last);
    return svg;
  }

  function mount(doc) {
    const $ = id => doc.getElementById(id);
    const els = {
      song: $('song-filter'), difficulty: $('difficulty-filter'), from: $('from-filter'), to: $('to-filter'),
      refresh: $('refresh-button'), bestScore: $('best-score'), bestDetail: $('best-detail'),
      recentScore: $('recent-score'), recentDetail: $('recent-detail'), count: $('play-count'),
      trend: $('trend-content'), trendRange: $('trend-range'), body: $('history-body'),
      recordCount: $('record-count'), notice: $('notice')
    };
    if (!els.body) return;
    let records = [];

    function showNotice(message, error = false) {
      els.notice.textContent = message;
      els.notice.classList.toggle('error', error);
    }

    function queryUrl(endpoint) {
      const params = new URLSearchParams();
      if (els.song.value) params.set('song_id', els.song.value);
      if (els.difficulty.value) params.set('difficulty', els.difficulty.value);
      if (els.from.value) params.set('from', els.from.value);
      if (els.to.value) params.set('to', els.to.value);
      const query = params.toString();
      return query ? `${endpoint}?${query}` : endpoint;
    }

    function historyRecords(result) {
      return Array.isArray(result) ? result : Array.isArray(result?.records) ? result.records : [];
    }

    const initialQuery = new URLSearchParams(root.location?.search || '');
    let initialFiltersPending = true;

    async function request(url) {
      const response = await root.fetch(url);
      const result = await response.json();
      if (!response.ok) throw new Error(result.error || `请求失败（${response.status}）`);
      return result;
    }

    function fillSongs(source = catalogRecords) {
      const selected = initialFiltersPending ? initialQuery.get('song_id') || '' : els.song.value;
      const songs = new Map();
      for (const record of source) {
        const id = songId(record);
        if (!songs.has(id)) songs.set(id, songTitle(record));
      }
      els.song.replaceChildren(new Option('全部歌曲', ''));
      for (const [id, title] of [...songs].sort((left, right) => left[1].localeCompare(right[1], 'zh-CN'))) {
        els.song.append(new Option(title, id));
      }
      if (songs.has(selected)) els.song.value = selected;
    }

    function fillDifficulties(source = catalogRecords) {
      const selected = initialFiltersPending ? initialQuery.get('difficulty') || '' : els.difficulty.value;
      const matches = source.filter(record => !els.song.value || songId(record) === els.song.value);
      const difficulties = [...new Set(matches.map(record => String(chartDifficulty(record))))].sort((a, b) => a.localeCompare(b, 'zh-CN'));
      els.difficulty.replaceChildren(new Option('全部难度', ''));
      for (const difficulty of difficulties) els.difficulty.append(new Option(difficulty, difficulty));
      if (difficulties.includes(selected)) els.difficulty.value = selected;
    }

    function renderRows() {
      const visible = records.slice().sort((left, right) => dateValue(right.played_at) - dateValue(left.played_at));
      els.recordCount.textContent = `${visible.length} 条记录`;
      els.count.textContent = String(visible.length);
      if (!visible.length) {
        els.body.innerHTML = '<tr><td colspan="5" class="empty">当前筛选没有成绩记录。</td></tr>';
      } else {
        els.body.innerHTML = visible.map(record => `<tr><td><strong>${escapeHtml(songTitle(record))}</strong><small>${escapeHtml(chartDifficulty(record))}</small></td><td class="score">${formatScore(record.score)}</td><td>${formatAccuracy(record.accuracy)}</td><td>${formatScore(record.combo)}x</td><td>${escapeHtml(formatDate(record.played_at))}</td></tr>`).join('');
      }
      return visible;
    }

    function renderSummary(summary, visible) {
      const best = summary?.best;
      const recent = summary?.recent;
      const bestRecord = best && typeof best === 'object' ? best : visible.reduce((current, record) => !current || number(record.score) > number(current.score) ? record : current, null);
      const recentRecord = recent && typeof recent === 'object' ? recent : visible[0];
      const bestValue = bestRecord ? (bestRecord.score ?? best) : best;
      const recentValue = recentRecord ? (recentRecord.score ?? recent) : recent;
      els.bestScore.textContent = bestValue == null ? '—' : formatScore(bestValue);
      els.bestDetail.textContent = bestRecord?.played_at ? formatDate(bestRecord.played_at) : bestRecord ? '当前筛选最佳成绩' : '暂无成绩';
      els.recentScore.textContent = recentValue == null ? '—' : formatScore(recentValue);
      els.recentDetail.textContent = recentRecord?.played_at ? formatDate(recentRecord.played_at) : recentRecord ? '当前筛选最近成绩' : '暂无成绩';
      const trendRecords = Array.isArray(summary?.trend) && summary.trend.length ? summary.trend : visible;
      const chart = makeTrend(doc, trendRecords);
      els.trend.replaceChildren();
      if (chart) {
        els.trend.append(chart);
        els.trendRange.textContent = `${visible.length} 次游玩`;
      } else {
        const empty = doc.createElement('p');
        empty.className = 'empty';
        empty.textContent = '当前筛选没有足够的成绩记录。';
        els.trend.append(empty);
        els.trendRange.textContent = '';
      }
    }

    let loadSequence = 0;

    async function loadCurrent() {
      const sequence = ++loadSequence;
      els.refresh.disabled = true;
      showNotice('正在读取筛选成绩…');
      try {
        const [result, summary] = await Promise.all([
          request(queryUrl('api/history')),
          request(queryUrl('api/summary')).catch(() => ({}))
        ]);
        if (sequence !== loadSequence) return;
        records = historyRecords(result);
        const visible = renderRows();
        renderSummary(summary, visible);
        showNotice(`已读取 ${records.length} 条筛选成绩`);
      } catch (error) {
        if (sequence !== loadSequence) return;
        records = [];
        renderRows();
        renderSummary({}, []);
        showNotice(error.message, true);
      } finally {
        if (sequence === loadSequence) els.refresh.disabled = false;
      }
    }

    async function refresh() {
      const sequence = ++loadSequence;
      els.refresh.disabled = true;
      showNotice('正在刷新成绩历史…');
      try {
        const result = await request('api/history');
        if (sequence !== loadSequence) return;
        catalogRecords = historyRecords(result);
        fillSongs();
        fillDifficulties();
        initialFiltersPending = false;
        await loadCurrent();
      } catch (error) {
        if (sequence !== loadSequence) return;
        records = [];
        renderRows();
        renderSummary({}, []);
        showNotice(error.message, true);
      } finally {
        if (sequence === loadSequence) els.refresh.disabled = false;
      }
    }

    for (const control of [els.song, els.difficulty, els.from, els.to]) {
      control.addEventListener('change', () => {
        if (control === els.song) fillDifficulties(catalogRecords);
        loadCurrent();
      });
    }
    els.refresh.addEventListener('click', refresh);
    let catalogRecords = [];
    for (const [key, control] of [['from', els.from], ['to', els.to]]) {
      const value = initialQuery.get(key) || '';
      if (/^\d{4}-\d{2}-\d{2}$/.test(value)) control.value = value;
    }
    refresh();
  }

  return { mount, formatScore, formatAccuracy, formatDate, makeTrend };
});
