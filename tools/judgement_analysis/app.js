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
      const bar = element('span', `hist-bar${bin.lower_ms < 0 ? ' negative' : ' positive'}`);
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
    axis.append(element('span', '', '+120 ms'));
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

  function renderPhrase(phrase, run) {
    const records = run.records
      .filter(record => Number(record.time_ms) >= phrase.start_ms && Number(record.time_ms) < phrase.end_ms)
      .sort((left, right) => left.time_ms - right.time_ms);
    const card = element('details', 'phrase-card');
    const heading = element('div', 'phrase-heading');
    heading.append(element('h3', '', `第 ${phrase.index + 1} 段`));
    heading.append(element('span', '', `${root.JudgementAnalysis.formatTime(phrase.start_ms)}–${root.JudgementAnalysis.formatTime(phrase.end_ms)}`));
    const overview = element('summary', 'phrase-overview');
    overview.append(heading);

    const counts = element('div', 'phrase-counts');
    [
      ['早击', phrase.early, 'early'],
      ['晚击', phrase.late, 'late'],
      ['样本数', phrase.samples, 'samples'],
      ['漏击', phrase.misses, 'miss']
    ].forEach(([label, count, className]) => {
      const stat = element('div', `phrase-count ${className}`);
      stat.append(element('span', '', label));
      stat.append(element('strong', '', String(count)));
      counts.append(stat);
    });
    overview.append(counts);
    overview.append(element('span', 'phrase-expand-hint', '点击查看本段记录与偏差分布'));
    card.append(overview);

    const detail = element('div', 'phrase-detail');
    detail.append(renderPhraseHistogram(phrase.errors_ms, phrase.index));
    if (phrase.samples === 0) {
      detail.append(element('p', 'empty-state phrase-no-samples', '本段没有有效击打样本；漏击只计数，不记录命中偏差。'));
    }
    const samples = element('ol', 'phrase-records');
    records.forEach(record => {
      const miss = record.judgment === 'miss';
      const label = miss ? '漏击 · 无命中偏差' : root.JudgementAnalysis.formatError(record.error_ms);
      const kind = miss ? 'miss' : Number(record.error_ms) < 0 ? 'early' : Number(record.error_ms) > 0 ? 'late' : 'neutral';
      const item = element('li', `phrase-record ${kind}`);
      item.append(element('time', '', root.JudgementAnalysis.formatTime(record.time_ms)));
      item.append(element('span', '', `第 ${Number(record.column) + 1} 轨`));
      item.append(element('strong', '', label));
      samples.append(item);
    });
    if (records.length) detail.append(samples);
    else detail.append(element('p', 'empty-state', '本段没有有效击打记录。'));
    card.append(detail);
    return card;
  }

  function renderPhraseHistogram(errors, phraseIndex) {
    const bins = Array.from({ length: 15 }, (_, index) => ({ index, count: 0 }));
    errors.forEach(errorMs => {
      if (errorMs == null || !Number.isFinite(Number(errorMs))) return;
      const value = Number(errorMs);
      const index = value === 0
        ? 7
        : value < 0
          ? value < -120 ? 0 : 1 + Math.floor((value + 120) / 20)
          : value > 120 ? 14 : 8 + Math.ceil(value / 20) - 1;
      bins[index].count++;
    });
    const maximum = Math.max(1, ...bins.map(bin => bin.count));
    const chart = element('div', 'phrase-histogram');
    chart.setAttribute('role', 'img');
    chart.setAttribute('aria-label', `第 ${phraseIndex + 1} 段的击打偏差分布，提前为负，0 毫秒为准点，晚击为正；漏击不计入`);
    bins.forEach(bin => {
      const direction = bin.index < 7 ? 'early' : bin.index === 7 ? 'neutral' : 'late';
      const bar = element('span', `phrase-histogram-bar ${direction}`);
      const range = bin.index === 7
        ? '0 ms'
        : bin.index === 0
          ? '< −120 ms'
          : bin.index < 7
            ? `${-140 + bin.index * 20} 至 ${-120 + bin.index * 20} ms`
            : bin.index === 14
              ? '> +120 ms'
              : `+${(bin.index - 8) * 20} 至 +${(bin.index - 7) * 20} ms`;
      bar.title = `${range}：${bin.count} 次`;
      bar.style.height = `${bin.count ? Math.max(6, bin.count / maximum * 100) : 0}%`;
      chart.append(bar);
    });
    const axis = element('div', 'phrase-histogram-axis');
    axis.append(element('span', '', '提前 < −120 ms'));
    axis.append(element('span', '', '0 ms'));
    axis.append(element('span', '', '滞后 > +120 ms'));
    const wrapper = element('div', 'phrase-distribution');
    wrapper.append(element('p', 'phrase-detail-title', '击打偏差分布（每 20 ms 一档，0 ms 单列）'));
    wrapper.append(chart, axis);
    return wrapper;
  }

  function renderSongTimeline(run) {
    const timeline = $('song-timeline');
    const duration = Number(run.chart.duration_ms);
    if (!Number.isFinite(duration) || duration <= 0 || !run.records.length) {
      timeline.append(element('p', 'empty-state', '本局没有可定位的判定记录。'));
      return;
    }

    const ruler = element('div', 'timeline-ruler');
    const track = element('div', 'timeline-track');
    const labels = element('div', 'timeline-labels');
    track.setAttribute('role', 'group');
    track.setAttribute('aria-label', '歌曲判定时间轴，点击标记打开对应练习片段');
    labels.setAttribute('role', 'list');
    labels.setAttribute('aria-label', '按谱面时间排列的判定偏差标签');
    for (const fraction of [0, 0.25, 0.5, 0.75, 1]) {
      const tick = element('span', 'timeline-tick', root.JudgementAnalysis.formatTime(duration * fraction));
      tick.style.left = `${fraction * 100}%`;
      ruler.append(tick);
    }

    run.records.forEach(record => {
      const timeMs = Number(record.time_ms);
      if (!Number.isFinite(timeMs) || timeMs < 0) return;
      const position = Math.min(100, (timeMs / duration) * 100);
      const label = record.judgment === 'miss'
        ? `漏击，无命中偏差`
        : root.JudgementAnalysis.formatError(record.error_ms);
      const kind = record.judgment === 'miss' ? 'is-miss' : record.error_ms < 0 ? 'is-early' : record.error_ms > 0 ? 'is-late' : 'is-neutral';
      const href = root.JudgementAnalysis.practiceUrl(run, record);
      const marker = element('a', `timeline-marker ${kind}`);
      marker.href = href;
      marker.target = '_blank';
      marker.rel = 'noopener';
      marker.style.left = `${position}%`;
      if (position === 0) marker.classList.add('at-start');
      if (position === 100) marker.classList.add('at-end');
      marker.title = `${root.JudgementAnalysis.formatTime(timeMs)} · 第 ${record.column + 1} 轨 · ${label}`;
      marker.setAttribute('aria-label', `${marker.title}。定位并练习`);
      marker.setAttribute('data-label', `${root.JudgementAnalysis.formatTime(timeMs)} · ${label}`);
      track.append(marker);

      const eventLabel = element('a', `timeline-event ${kind}`, `${root.JudgementAnalysis.formatTime(timeMs)} · ${label}`);
      eventLabel.href = href;
      eventLabel.target = '_blank';
      eventLabel.rel = 'noopener';
      eventLabel.setAttribute('role', 'listitem');
      eventLabel.setAttribute('aria-label', `${marker.title}。定位并练习`);
      labels.append(eventLabel);
    });

    timeline.append(ruler, track, labels);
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

    const phraseGrid = $('phrase-summary');
    const review = root.HitTimingReview.summarizeRun(run);
    if (review.sections.length) review.sections.forEach(section => phraseGrid.append(renderPhrase(section, run)));
    else phraseGrid.append(element('p', 'empty-state', '本局没有可汇总的乐段判定。'));
    renderSongTimeline(run);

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
