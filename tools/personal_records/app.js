(function (root, factory) {
  const api = factory(root);
  if (typeof module === 'object' && module.exports) module.exports = api;
  if (root) root.PersonalRecordsView = api;
  if (root && root.document) api.mount(root.document);
})(typeof globalThis !== 'undefined' ? globalThis : this, function (root) {
  'use strict';

  function chartOf(play) { return play.chart || {}; }
  function valueOf(play, key) { return play[key] ?? play.player?.[key]; }
  function accuracyPercent(value) {
    const number = Number(value);
    return Number.isFinite(number) ? (number <= 1 ? number * 100 : number) : 0;
  }
  function scoreOf(play) { return Number(valueOf(play, 'score')) || 0; }
  function dateOf(play) {
    const parsed = Date.parse(play.played_at || play.timestamp || play.date || '');
    return Number.isFinite(parsed) ? parsed : 0;
  }
  function chartLabel(play) {
    const chart = chartOf(play);
    return [chart.artist, chart.title || play.title || play.chart_id || 'Unknown chart'].filter(Boolean).join(' · ');
  }
  function rateOf(play) { return Number(play.rate ?? play.playback_rate ?? 1); }
  function modeOf(play) { return String(play.score_mode || play.scoring_mode || 'default'); }
  function difficultyOf(play) { return String(chartOf(play).difficulty || play.difficulty || 'Unknown'); }
  function identityOf(play) {
    return String(play.chart_id || play.chart_hash || [chartOf(play).artist, chartOf(play).title, difficultyOf(play)].filter(Boolean).join('|'));
  }
  function groupKey(play) {
    return JSON.stringify([identityOf(play), difficultyOf(play), rateOf(play), modeOf(play)]);
  }
  function escapeHtml(value) {
    return String(value ?? '').replace(/[&<>"']/g, character => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[character]);
  }
  function formatScore(value) { return Math.round(Number(value) || 0).toLocaleString(); }
  function formatAccuracy(value) { return `${accuracyPercent(value).toFixed(2)}%`; }
  function formatDate(value) {
    if (!value) return 'Unknown date';
    return new Date(value).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' });
  }
  function rateLabel(rate) { return `${rate.toFixed(2).replace(/0+$/, '').replace(/\.$/, '')}×`; }
  function modeLabel(mode) { return mode.replace(/-v\d+$/, '').replace(/[-_]/g, ' '); }

  function groupRecords(records) {
    const groups = new Map();
    for (const record of records) {
      const key = groupKey(record);
      if (!groups.has(key)) groups.set(key, { key, plays: [] });
      groups.get(key).plays.push(record);
    }
    return Array.from(groups.values(), group => {
      group.plays.sort((a, b) => dateOf(a) - dateOf(b));
      const bestScore = Math.max(...group.plays.map(scoreOf));
      const bestAccuracy = Math.max(...group.plays.map(play => accuracyPercent(valueOf(play, 'accuracy'))));
      return { ...group, bestScore, bestAccuracy, latest: group.plays[group.plays.length - 1] };
    }).sort((a, b) => b.bestScore - a.bestScore || chartLabel(a.latest).localeCompare(chartLabel(b.latest)));
  }

  function svgNode(doc, name, attributes = {}) {
    const element = doc.createElementNS('http://www.w3.org/2000/svg', name);
    for (const [key, value] of Object.entries(attributes)) element.setAttribute(key, String(value));
    return element;
  }

  function makeTrendSvg(doc, plays, className = 'trend-chart') {
    const width = 720;
    const height = 250;
    const pad = { left: 54, right: 18, top: 22, bottom: 42 };
    const values = plays.map(play => accuracyPercent(valueOf(play, 'accuracy')));
    const low = Math.max(0, Math.floor(Math.min(...values) - 2));
    const high = Math.min(100, Math.ceil(Math.max(...values) + 2));
    const range = Math.max(1, high - low);
    const x = index => plays.length < 2 ? (width - pad.left - pad.right) / 2 + pad.left : pad.left + (index / (plays.length - 1)) * (width - pad.left - pad.right);
    const y = value => pad.top + ((high - value) / range) * (height - pad.top - pad.bottom);
    const svg = svgNode(doc, 'svg', { class: className, viewBox: `0 0 ${width} ${height}`, role: 'img', 'aria-label': `Accuracy trend across ${plays.length} plays, from ${formatAccuracy(values[0])} to ${formatAccuracy(values[values.length - 1])}` });
    for (let step = 0; step <= 2; step++) {
      const value = high - range * step / 2;
      const lineY = y(value);
      svg.append(svgNode(doc, 'line', { x1: pad.left, y1: lineY, x2: width - pad.right, y2: lineY, class: 'grid-line' }));
      const label = svgNode(doc, 'text', { x: pad.left - 10, y: lineY + 4, class: 'axis-label', 'text-anchor': 'end' });
      label.textContent = `${value.toFixed(1)}%`;
      svg.append(label);
    }
    const path = svgNode(doc, 'polyline', { points: plays.map((_, index) => `${x(index)},${y(values[index])}`).join(' '), class: 'trend-line' });
    svg.append(path);
    plays.forEach((play, index) => {
      const point = svgNode(doc, 'circle', { cx: x(index), cy: y(values[index]), r: plays.length > 18 ? 3 : 4.5, class: 'trend-point' });
      const tooltip = svgNode(doc, 'title');
      tooltip.textContent = `${formatDate(dateOf(play))}: ${formatAccuracy(valueOf(play, 'accuracy'))}`;
      point.append(tooltip);
      svg.append(point);
    });
    const first = svgNode(doc, 'text', { x: pad.left, y: height - 12, class: 'axis-label' });
    first.textContent = new Date(dateOf(plays[0])).toLocaleDateString();
    const last = svgNode(doc, 'text', { x: width - pad.right, y: height - 12, class: 'axis-label', 'text-anchor': 'end' });
    last.textContent = new Date(dateOf(plays[plays.length - 1])).toLocaleDateString();
    svg.append(first, last);
    return svg;
  }

  function mount(doc) {
    const $ = id => doc.getElementById(id);
    const els = { search: $('search'), importFile: $('import-file'), count: $('record-count'), table: $('leaderboard-body'), heading: $('progress-heading'), content: $('progress-content'), export: $('export-card'), notice: $('notice') };
    if (!els.table) return;
    let records = [];
    let groups = [];
    let selectedKey = null;

    function notice(message = '', error = false) {
      els.notice.textContent = message;
      els.notice.classList.toggle('error', error);
    }

    function matchingGroups() {
      const query = els.search.value.trim().toLocaleLowerCase();
      if (!query) return groups;
      return groups.filter(group => {
        const play = group.latest;
        return [chartLabel(play), identityOf(play), difficultyOf(play), modeOf(play), rateLabel(rateOf(play))].join(' ').toLocaleLowerCase().includes(query);
      });
    }

    function renderLeaderboard() {
      const matches = matchingGroups();
      els.count.textContent = `${records.length} ${records.length === 1 ? 'play' : 'plays'} · ${matches.length} chart groups`;
      els.table.replaceChildren();
      if (!matches.length) {
        const row = doc.createElement('tr');
        const cell = doc.createElement('td');
        cell.colSpan = 5;
        cell.className = 'empty';
        cell.textContent = records.length ? 'No charts match your search.' : 'Completed plays will appear here automatically.';
        row.append(cell);
        els.table.append(row);
        return;
      }
      for (const group of matches) {
        const row = doc.createElement('tr');
        row.className = group.key === selectedKey ? 'selected' : '';
        row.tabIndex = 0;
        row.setAttribute('aria-label', `${chartLabel(group.latest)}, ${difficultyOf(group.latest)}, rate ${rateLabel(rateOf(group.latest))}, ${modeLabel(modeOf(group.latest))}`);
        const chart = doc.createElement('td');
        const select = doc.createElement('button');
        select.className = 'chart-link';
        select.type = 'button';
        select.textContent = chartOf(group.latest).title || group.latest.title || identityOf(group.latest);
        chart.append(select);
        const detail = doc.createElement('span');
        detail.className = 'chart-detail';
        detail.textContent = `${chartOf(group.latest).artist ? `${chartOf(group.latest).artist} · ` : ''}${difficultyOf(group.latest)}`;
        chart.append(detail);
        const mode = doc.createElement('td');
        mode.innerHTML = `<span class="mode-tag">${escapeHtml(modeLabel(modeOf(group.latest)))}</span><span class="chart-detail">${escapeHtml(rateLabel(rateOf(group.latest)))}</span>`;
        const score = doc.createElement('td');
        score.innerHTML = `<strong>${escapeHtml(formatScore(group.bestScore))}</strong><span class="best-label">SCORE PB</span>`;
        const accuracy = doc.createElement('td');
        accuracy.innerHTML = `<strong>${escapeHtml(formatAccuracy(group.bestAccuracy))}</strong><span class="best-label">BEST ACC.</span>`;
        const plays = doc.createElement('td');
        plays.textContent = String(group.plays.length);
        row.append(chart, mode, score, accuracy, plays);
        const selectGroup = () => { selectedKey = group.key; renderLeaderboard(); renderProgress(); };
        select.addEventListener('click', selectGroup);
        row.addEventListener('click', event => { if (event.target !== select) selectGroup(); });
        row.addEventListener('keydown', event => { if (event.key === 'Enter' || event.key === ' ') { event.preventDefault(); selectGroup(); } });
        els.table.append(row);
      }
    }

    function renderProgress() {
      const group = groups.find(item => item.key === selectedKey);
      if (!group) {
        els.heading.textContent = 'Choose a chart';
        els.content.innerHTML = '<p class="empty">Select a chart from your leaderboard to see its accuracy trend and recent improvement.</p>';
        els.export.disabled = true;
        return;
      }
      const plays = group.plays;
      const first = accuracyPercent(valueOf(plays[0], 'accuracy'));
      const latest = accuracyPercent(valueOf(plays[plays.length - 1], 'accuracy'));
      const previous = plays.length > 1 ? accuracyPercent(valueOf(plays[plays.length - 2], 'accuracy')) : first;
      const totalChange = latest - first;
      const recentChange = latest - previous;
      const title = chartOf(group.latest).title || group.latest.title || 'Untitled chart';
      els.heading.textContent = title;
      els.content.replaceChildren();
      const subtitle = doc.createElement('p');
      subtitle.className = 'detail-line';
      subtitle.textContent = `${chartOf(group.latest).artist ? `${chartOf(group.latest).artist} · ` : ''}${difficultyOf(group.latest)} · ${rateLabel(rateOf(group.latest))} · ${modeLabel(modeOf(group.latest))} · Chart ${identityOf(group.latest)}`;
      const metrics = doc.createElement('div');
      metrics.className = 'summary-grid';
      const summary = [
        ['Personal best score', formatScore(group.bestScore), 'score'],
        ['Best accuracy', formatAccuracy(group.bestAccuracy), 'accuracy'],
        ['Recent change', `${recentChange >= 0 ? '+' : ''}${recentChange.toFixed(2)} pp`, recentChange >= 0 ? 'positive' : 'negative'],
        ['Since first play', `${totalChange >= 0 ? '+' : ''}${totalChange.toFixed(2)} pp`, totalChange >= 0 ? 'positive' : 'negative']
      ];
      for (const [label, value, kind] of summary) {
        const card = doc.createElement('div');
        card.className = 'summary-card';
        const small = doc.createElement('span'); small.textContent = label;
        const strong = doc.createElement('strong'); strong.className = kind; strong.textContent = value;
        card.append(small, strong); metrics.append(card);
      }
      const chartWrap = doc.createElement('div');
      chartWrap.className = 'trend-wrap';
      const chartTitle = doc.createElement('div');
      chartTitle.className = 'section-head chart-title';
      chartTitle.innerHTML = `<h3>Accuracy over time</h3><span>${plays.length} ${plays.length === 1 ? 'play' : 'plays'} · oldest to newest</span>`;
      chartWrap.append(chartTitle, makeTrendSvg(doc, plays));
      const history = doc.createElement('div');
      history.className = 'history';
      const historyTitle = doc.createElement('div');
      historyTitle.className = 'section-head chart-title';
      historyTitle.innerHTML = '<h3>Recent plays</h3><span>personal bests are marked</span>';
      const list = doc.createElement('ol');
      list.className = 'history-list';
      const bestPlay = plays.reduce((best, play) => scoreOf(play) > scoreOf(best) ? play : best, plays[0]);
      for (const play of plays.slice().reverse().slice(0, 12)) {
        const item = doc.createElement('li');
        const score = doc.createElement('strong'); score.textContent = formatScore(scoreOf(play));
        const accuracy = doc.createElement('span'); accuracy.textContent = formatAccuracy(valueOf(play, 'accuracy'));
        const combo = doc.createElement('span'); combo.textContent = `${Number(valueOf(play, 'combo')) || 0} combo`;
        const date = doc.createElement('time'); date.textContent = formatDate(dateOf(play)); date.dateTime = new Date(dateOf(play)).toISOString();
        item.append(score, accuracy, combo, date);
        if (play === bestPlay) { const badge = doc.createElement('span'); badge.className = 'pb-badge'; badge.textContent = 'SCORE PB'; item.append(badge); }
        list.append(item);
      }
      history.append(historyTitle, list);
      els.content.append(subtitle, metrics, chartWrap, history);
      els.export.disabled = false;
      els.export.onclick = () => exportCard(group, makeTrendSvg(doc, plays, 'trend-chart').outerHTML, summary);
    }

    function exportCard(group, svg, summary) {
      const play = group.latest;
      const title = chartOf(play).title || play.title || 'Personal record';
      const rows = group.plays.slice().reverse().slice(0, 12).map(record => `<tr><td>${escapeHtml(formatDate(dateOf(record)))}</td><td>${escapeHtml(formatScore(scoreOf(record)))}</td><td>${escapeHtml(formatAccuracy(valueOf(record, 'accuracy')))}</td><td>${escapeHtml(`${Number(valueOf(record, 'combo')) || 0}`)}</td></tr>`).join('');
      const metrics = summary.map(([label, value]) => `<div class="metric"><span>${escapeHtml(label)}</span><strong>${escapeHtml(value)}</strong></div>`).join('');
      const html = `<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>${escapeHtml(title)} · Personal Records</title><style>
        :root{color-scheme:dark;font-family:Inter,ui-sans-serif,system-ui,sans-serif;background:#091019;color:#edf4f3}body{margin:0;padding:32px;background:radial-gradient(ellipse at 15% 0,#143638 0,transparent 40%),#091019}.card{max-width:820px;margin:auto;padding:28px;border:1px solid #29434a;border-radius:22px;background:#101b25;box-shadow:0 18px 54px #0007}.eyebrow{color:#5ee0bb;font-size:11px;font-weight:800;letter-spacing:.15em;text-transform:uppercase}h1{margin:8px 0;font-size:clamp(25px,5vw,40px)}.detail{color:#a7b7bf}.metrics{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:10px;margin:24px 0}.metric{padding:15px;border:1px solid #29434a;border-radius:12px;background:#13232b}.metric span{display:block;color:#9aadb5;font-size:13px}.metric strong{display:block;margin-top:8px;font-size:23px}.trend-chart{display:block;width:100%;height:auto;margin:12px 0 26px}.grid-line{stroke:#29434a;stroke-dasharray:4 6}.axis-label{fill:#9aadb5;font-size:12px}.trend-line{fill:none;stroke:#5ee0bb;stroke-width:3}.trend-point{fill:#5ee0bb;stroke:#101b25;stroke-width:2}table{width:100%;border-collapse:collapse}th,td{text-align:left;padding:11px;border-bottom:1px solid #29434a}th{color:#a7b7bf;font-size:12px;text-transform:uppercase;letter-spacing:.08em}footer{margin-top:24px;color:#9aadb5;font-size:12px}@media(max-width:520px){body{padding:12px}.card{padding:18px}.metrics{gap:6px}.metric{padding:11px}td,th{padding:8px;font-size:12px}}
        </style><body><main class="card"><span class="eyebrow">MANIAFORGE · PERSONAL RECORD</span><h1>${escapeHtml(title)}</h1><p class="detail">${escapeHtml(chartOf(play).artist ? `${chartOf(play).artist} · ` : '')}${escapeHtml(difficultyOf(play))} · ${escapeHtml(rateLabel(rateOf(play)))} · ${escapeHtml(modeLabel(modeOf(play)))}</p><div class="metrics">${metrics}</div><h2>Accuracy over time</h2>${svg}<h2>Recent plays</h2><table><thead><tr><th>Played</th><th>Score</th><th>Accuracy</th><th>Combo</th></tr></thead><tbody>${rows}</tbody></table><footer>Personal progress saved on this device · ManiaForge open source</footer></main></body></html>`;
      const link = doc.createElement('a');
      const downloadUrl = URL.createObjectURL(new Blob([html], { type: 'text/html;charset=utf-8' }));
      link.href = downloadUrl;
      link.download = `${title.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '') || 'personal-record'}-progress.html`;
      doc.body.append(link); link.click(); link.remove();
      setTimeout(() => URL.revokeObjectURL(downloadUrl), 1000);
      notice('Progress card exported as a standalone HTML file.');
    }

    function setRecords(nextRecords) {
      records = Array.isArray(nextRecords) ? nextRecords : [];
      groups = groupRecords(records);
      if (!groups.some(group => group.key === selectedKey)) selectedKey = groups[0]?.key || null;
      renderLeaderboard(); renderProgress();
    }

    async function loadRecords() {
      try {
        const response = await fetch('/api/records');
        if (!response.ok) throw new Error(`Could not load records (${response.status}).`);
        const payload = await response.json();
        setRecords(Array.isArray(payload) ? payload : payload.records || []);
        notice();
      } catch (error) {
        setRecords([]);
        notice(`${error.message} Start the Personal Records local server to view saved plays.`, true);
      }
    }

    async function importFile(file) {
      if (!file) return;
      try {
        const parsed = JSON.parse(await file.text());
        const plays = Array.isArray(parsed) ? parsed : Array.isArray(parsed.plays) ? parsed.plays : Array.isArray(parsed.records) ? parsed.records : [parsed];
        const response = await fetch('/api/import', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ plays }) });
        const result = await response.json();
        if (!response.ok) throw new Error(result.error || `Import failed (${response.status}).`);
        await loadRecords();
        notice(`Imported ${result.imported ?? plays.length} ${result.imported === 1 ? 'play' : 'plays'}.`);
      } catch (error) { notice(error.message || 'Could not import this result file.', true); }
      finally { els.importFile.value = ''; }
    }

    els.search.addEventListener('input', renderLeaderboard);
    els.importFile.addEventListener('change', () => importFile(els.importFile.files[0]));
    loadRecords();
    return { setRecords, groupRecords };
  }

  return { mount, groupRecords, groupKey, makeTrendSvg };
});
