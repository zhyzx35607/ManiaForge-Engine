(function (root) {
  'use strict';

  const STORAGE_KEY = 'maniaforge.judgement-analysis.v1';
  const $ = id => root.document.getElementById(id);

  function element(tag, className, text) {
    const node = root.document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined) node.textContent = text;
    return node;
  }

  function renderLane(lane, maximum) {
    const article = element('article', 'lane-card');
    const heading = element('div', 'lane-heading');
    heading.append(element('h3', '', `第 ${lane.column + 1} 轨`));
    heading.append(element('span', 'lane-total', `${lane.hits + lane.misses} 音符`));
    article.append(heading);

    const histogram = element('div', 'histogram');
    histogram.setAttribute('role', 'img');
    histogram.setAttribute('aria-label', `第 ${lane.column + 1} 轨提前与滞后偏差直方图`);
    lane.histogram.forEach(bin => {
      const bar = element('span', `hist-bar${bin.lower_ms < 0 ? ' negative' : bin.lower_ms > 0 ? ' positive' : ' zero'}`);
      const upperMs = bin.lower_ms === 100 ? 120 : bin.lower_ms + 19;
      const label = `${bin.lower_ms > 0 ? '+' : ''}${bin.lower_ms} 至 ${upperMs} ms，共 ${bin.count} 次`;
      bar.title = label;
      bar.setAttribute('aria-label', label);
      bar.style.height = `${bin.count ? Math.max(6, bin.count / maximum * 100) : 0}%`;
      histogram.append(bar);
    });
    article.append(histogram);
    const axis = element('div', 'histogram-axis');
    axis.append(element('span', '', '−120 ms'));
    axis.append(element('span', '', '0'));
    axis.append(element('span', '', '+100 ms'));
    article.append(axis);

    const counts = element('div', 'lane-counts');
    [
      ['提前', lane.early, 'early'],
      ['滞后', lane.late, 'late'],
      ['命中', lane.hits, 'hit'],
      ['漏击', lane.misses, 'miss']
    ].forEach(([label, count, className]) => {
      const stat = element('div', `count ${className}`);
      stat.append(element('span', '', label));
      stat.append(element('strong', '', String(count)));
      counts.append(stat);
    });
    article.append(counts);
    return article;
  }

  function renderFailure(run, record) {
    const item = element('li', `error-item is-${record.judgment}`);
    const link = element('a', 'error-link');
    link.href = root.JudgementAnalysis.practiceUrl(run, record);
    link.target = '_blank';
    link.rel = 'noopener';

    const location = element('span', 'error-location');
    location.append(element('strong', '', root.JudgementAnalysis.formatTime(record.time_ms)));
    location.append(element('span', '', `第 ${record.column + 1} 轨`));
    link.append(location);

    const result = element('span', 'error-result');
    result.append(element('strong', '', root.JudgementAnalysis.judgmentLabel(record.judgment)));
    result.append(element('span', '', root.JudgementAnalysis.formatError(record.error_ms)));
    link.append(result);
    link.append(element('span', 'error-action', '定位并练习 ↗'));
    item.append(link);
    return item;
  }

  function render() {
    const status = $('status');
    let run;
    try {
      const stored = root.sessionStorage.getItem(STORAGE_KEY);
      if (!stored) throw new Error('当前会话没有逐键记录。请完成一轮练习，再从结算入口打开分析。');
      run = JSON.parse(stored);
      if (run.schema_version !== 1 || !run.chart || !Array.isArray(run.records)) throw new Error('逐键记录格式不受支持。');
    } catch (error) {
      status.textContent = error.message;
      $('chart-title').textContent = '暂无本局数据';
      return;
    }

    const summary = root.JudgementAnalysis.analyzeRun(run);
    $('chart-title').textContent = `${run.chart.artist ? `${run.chart.artist} — ` : ''}${run.chart.title} · ${run.chart.difficulty}`;
    $('chart-details').textContent = `${run.chart.keys}K · ${summary.total} 个音符 · ${run.played_at ? new Date(run.played_at).toLocaleString('zh-CN') : '本局练习'}`;
    const offset = Number(run.timing_offset_ms) || 0;
    $('timing-offset').textContent = `${offset >= 0 ? '+' : '−'}${Math.abs(offset).toFixed(1)} ms`;

    const allCounts = summary.lanes.flatMap(lane => lane.histogram.map(bin => bin.count));
    const maximum = Math.max(1, ...allCounts);
    const laneGrid = $('lane-analysis');
    summary.lanes.forEach(lane => laneGrid.append(renderLane(lane, maximum)));

    const failures = run.records
      .filter(record => record.judgment !== 'great')
      .sort((left, right) => left.time_ms - right.time_ms);
    const errorList = $('error-list');
    failures.forEach(record => errorList.append(renderFailure(run, record)));
    if (!failures.length) {
      errorList.hidden = true;
      $('empty-state').hidden = false;
      $('empty-state').textContent = '这局所有音符均为 Great 判定。';
    }
    status.textContent = `${summary.hits} 次命中，${summary.misses} 次漏击。偏差已扣除本局显示的输入偏移，提前为负数，滞后为正数。`;
  }

  if (root.document) render();
})(typeof globalThis !== 'undefined' ? globalThis : this);
