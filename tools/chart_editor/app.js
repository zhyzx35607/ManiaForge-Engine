(function (root, factory) {
  const api = factory(root);
  if (typeof module === 'object' && module.exports) module.exports = api;
  if (root) root.ChartEditor = api;
  if (root && root.document) api.mount(root.document);
})(typeof globalThis !== 'undefined' ? globalThis : this, function (root) {
  'use strict';

  function copyNotes(notes) {
    return JSON.parse(JSON.stringify(notes));
  }

  function createController(model, onChange = () => {}) {
    const state = { chart: null, selectedId: null, undoStack: [] };
    let transaction = null;
    let generatedId = 0;

    function changed() {
      onChange(state);
    }

    function saveUndoPoint() {
      if (!transaction && state.chart) state.undoStack.push(copyNotes(state.chart.notes));
    }

    function noteById(id) {
      return state.chart?.notes.find(note => note.id === id) || null;
    }

    function loadChart(sourceText) {
      state.chart = model.parse(sourceText);
      state.selectedId = null;
      state.undoStack = [];
      transaction = null;
      changed();
      return state.chart;
    }

    function addNote(lane, startMs, endMs = null) {
      if (!state.chart) throw new Error('Load a chart before adding notes.');
      if (!Number.isInteger(lane) || lane < 0 || lane >= state.chart.keys) throw new Error('Select one of the four lanes.');
      const start = Math.max(0, Math.round(startMs));
      const end = endMs == null ? null : Math.max(start + 1, Math.round(endMs));
      saveUndoPoint();
      const note = {
        id: `edited-${++generatedId}`,
        lane,
        startMs: start,
        endMs: end,
        raw: null,
        sourceLineIndex: null,
        original: null
      };
      state.chart.notes.push(note);
      state.chart.notes.sort((first, second) => first.startMs - second.startMs || first.lane - second.lane);
      state.selectedId = note.id;
      changed();
      return note;
    }

    function moveNote(id, lane, startMs) {
      if (!state.chart) return false;
      const note = noteById(id);
      if (!note || !Number.isInteger(lane) || lane < 0 || lane >= state.chart.keys) return false;
      saveUndoPoint();
      const duration = note.endMs == null ? null : note.endMs - note.startMs;
      note.lane = lane;
      note.startMs = Math.max(0, Math.round(startMs));
      note.endMs = duration == null ? null : note.startMs + Math.max(1, duration);
      state.chart.notes.sort((first, second) => first.startMs - second.startMs || first.lane - second.lane);
      changed();
      return true;
    }

    function setHoldEnd(id, endMs) {
      const note = noteById(id);
      if (!note || note.endMs == null) return false;
      saveUndoPoint();
      note.endMs = Math.max(note.startMs + 1, Math.round(endMs));
      changed();
      return true;
    }

    function deleteNote(id = state.selectedId) {
      if (!state.chart) return false;
      const index = state.chart.notes.findIndex(note => note.id === id);
      if (index < 0) return false;
      saveUndoPoint();
      state.chart.notes.splice(index, 1);
      state.selectedId = null;
      changed();
      return true;
    }

    function selectNote(id) {
      state.selectedId = id;
      changed();
    }

    function beginEdit() {
      if (state.chart && !transaction) transaction = copyNotes(state.chart.notes);
    }

    function endEdit() {
      if (!transaction || !state.chart) return;
      if (JSON.stringify(transaction) !== JSON.stringify(state.chart.notes)) state.undoStack.push(transaction);
      transaction = null;
      changed();
    }

    function undo() {
      if (!state.chart || !state.undoStack.length) return false;
      state.chart.notes = state.undoStack.pop();
      state.selectedId = null;
      transaction = null;
      changed();
      return true;
    }

    function serialize() {
      if (!state.chart) throw new Error('Load a chart before exporting.');
      return model.serialize(state.chart);
    }

    return {
      state,
      loadChart,
      addNote,
      addTap: (lane, startMs) => addNote(lane, startMs),
      addHold: (lane, startMs, endMs) => addNote(lane, startMs, endMs),
      moveNote,
      setHoldEnd,
      deleteNote,
      selectNote,
      beginEdit,
      endEdit,
      undo,
      serialize,
      exportText: serialize,
      getChart: () => state.chart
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

  function decodeChart(encoded) {
    const base64 = encoded.replace(/-/g, '+').replace(/_/g, '/');
    const binary = atob(base64 + '='.repeat((4 - base64.length % 4) % 4));
    const bytes = new Uint8Array(binary.length);
    for (let index = 0; index < binary.length; index++) bytes[index] = binary.charCodeAt(index);
    return new TextDecoder().decode(bytes);
  }

  function mount(doc) {
    const $ = id => doc.getElementById(id);
    const els = {
      chartFile: $('chart-file'), audioFile: $('audio-file'), chartTitle: $('chart-title'), chartDetails: $('chart-details'),
      undo: $('undo-button'), export: $('export-button'), player: $('player-button'), selectTool: $('select-tool'),
      tapTool: $('tap-tool'), holdTool: $('hold-tool'), delete: $('delete-button'), snap: $('snap-toggle'),
      subdivision: $('subdivision-select'), playheadLabel: $('playhead-label'), scroll: $('timeline-scroll'),
      spacer: $('timeline-spacer'), canvas: $('timeline'), status: $('editor-status'), audioName: $('audio-name'),
      sectionStart: $('section-start'), sectionEnd: $('section-end'), setStart: $('set-start-button'), setEnd: $('set-end-button'),
      playSection: $('play-section-button'), stopAudio: $('stop-audio-button'), audio: $('audio')
    };
    if (!els.canvas || !root.ManiaChartEditorModel) return null;

    const model = root.ManiaChartEditorModel;
    const pxPerMs = 0.19;
    const headerHeight = 36;
    const rulerWidth = 54;
    const controller = createController(model, render);
    activeController = controller;
    let selectedTool = 'select';
    let pendingHold = null;
    let dragging = null;
    let audioUrl = null;
    let sectionEndMs = null;
    let animationFrame = 0;

    function chart() { return controller.state.chart; }
    function noteLabel(note) { return `Lane ${note.lane + 1} at ${(note.startMs / 1000).toFixed(3)} seconds`; }
    function chartBounds() {
      const notes = chart()?.notes || [];
      let first = 0;
      let last = 0;
      for (const note of notes) {
        first = Math.min(first, note.startMs);
        last = Math.max(last, note.endMs ?? note.startMs);
      }
      const redPoints = chart()?.timingPoints.filter(point => point.uninherited && point.beatLength > 0) || [];
      const beatLength = redPoints[0]?.beatLength || 500;
      return { first, last: Math.max(last + beatLength * 2, first + 4000), beatLength };
    }

    function timeToY(timeMs, bounds = chartBounds()) {
      return headerHeight + (timeMs - bounds.first) * pxPerMs;
    }

    function snapTime(timeMs) {
      if (!els.snap.checked || !chart()) return Math.max(0, Math.round(timeMs));
      return Math.max(0, model.snapTime(timeMs, chart(), Number(els.subdivision.value)));
    }

    function setStatus(message, isError = false) {
      els.status.textContent = message;
      els.status.classList.toggle('error', isError);
    }

    function render() {
      const current = chart();
      els.undo.disabled = !controller.state.undoStack.length;
      els.delete.disabled = !controller.state.selectedId;
      els.export.disabled = !current;
      els.player.disabled = !current;
      if (current) {
        const metadata = current.metadata;
        els.chartTitle.textContent = [metadata.artist, metadata.title].filter(Boolean).join(' — ') || 'Untitled Mania chart';
        els.chartDetails.textContent = `${metadata.version || 'Mania'} · 4K · ${current.notes.length} notes${current.audioFilename ? ` · audio ${current.audioFilename}` : ''}`;
        const bounds = chartBounds();
        els.spacer.style.height = `${Math.max(els.scroll.clientHeight + 1, timeToY(bounds.last, bounds) + 30)}px`;
      } else {
        els.spacer.style.height = `${Math.max(els.scroll.clientHeight + 1, 900)}px`;
      }
      resizeCanvas();
    }

    function resizeCanvas() {
      const bounds = chartBounds();
      const rect = els.canvas.getBoundingClientRect();
      if (!rect.width || !rect.height) return;
      const ratio = Math.max(1, root.devicePixelRatio || 1);
      const width = Math.round(rect.width * ratio);
      const height = Math.round(rect.height * ratio);
      if (els.canvas.width !== width || els.canvas.height !== height) {
        els.canvas.width = width;
        els.canvas.height = height;
      }
      const ctx = els.canvas.getContext('2d');
      ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
      ctx.clearRect(0, 0, rect.width, rect.height);
      ctx.fillStyle = '#0d151f';
      ctx.fillRect(0, 0, rect.width, rect.height);
      drawLaneBackground(ctx, rect.width, rect.height);
      drawGrid(ctx, rect.width, rect.height, bounds);
      drawNotes(ctx, rect.width, rect.height, bounds);
      drawPlayhead(ctx, rect.width, rect.height, bounds);
    }

    function laneWidth(width) { return (width - rulerWidth) / 4; }

    function drawLaneBackground(ctx, width, height) {
      const eachLane = laneWidth(width);
      ctx.fillStyle = '#121d2a';
      ctx.fillRect(rulerWidth, 0, width - rulerWidth, headerHeight);
      ctx.fillStyle = '#0b131d';
      ctx.fillRect(0, 0, rulerWidth, height);
      for (let lane = 0; lane < 4; lane++) {
        const x = rulerWidth + lane * eachLane;
        ctx.fillStyle = lane % 2 ? '#101a26' : '#0e1823';
        ctx.fillRect(x, headerHeight, eachLane, height - headerHeight);
        ctx.strokeStyle = '#26394c';
        ctx.beginPath();
        ctx.moveTo(x, 0);
        ctx.lineTo(x, height);
        ctx.stroke();
        ctx.fillStyle = '#b8c8d9';
        ctx.font = '700 10px Inter, system-ui, sans-serif';
        ctx.textAlign = 'center';
        ctx.textBaseline = 'middle';
        ctx.fillText(`LANE ${lane + 1}`, x + eachLane / 2, headerHeight / 2);
      }
      ctx.strokeStyle = '#35495d';
      ctx.beginPath();
      ctx.moveTo(rulerWidth, 0);
      ctx.lineTo(rulerWidth, height);
      ctx.stroke();
      ctx.fillStyle = '#71849b';
      ctx.font = '700 8px Inter, system-ui, sans-serif';
      ctx.textAlign = 'center';
      ctx.fillText('TIME', rulerWidth / 2, headerHeight / 2);
    }

    function activeTimingPoint(timeMs, bounds) {
      const points = chart()?.timingPoints.filter(point => point.uninherited && point.beatLength > 0) || [];
      let active = null;
      for (const point of points) {
        if (point.timeMs <= timeMs) active = point;
        else break;
      }
      return active || points[0] || { timeMs: bounds.first, beatLength: bounds.beatLength };
    }

    function drawGrid(ctx, width, height, bounds) {
      const scrollTop = els.scroll.scrollTop;
      const viewStart = bounds.first + Math.max(0, scrollTop - headerHeight) / pxPerMs;
      const viewEnd = viewStart + height / pxPerMs;
      const firstSecond = Math.ceil(viewStart / 1000) * 1000;
      for (let timeMs = firstSecond; timeMs <= viewEnd; timeMs += 1000) {
        const y = timeToY(timeMs, bounds) - scrollTop;
        ctx.strokeStyle = '#58708788';
        ctx.lineWidth = 1;
        ctx.beginPath();
        ctx.moveTo(rulerWidth, Math.round(y) + 0.5);
        ctx.lineTo(width, Math.round(y) + 0.5);
        ctx.stroke();
        ctx.fillStyle = '#9bacc0';
        ctx.font = '10px Inter, system-ui, sans-serif';
        ctx.textAlign = 'center';
        ctx.textBaseline = 'bottom';
        ctx.fillText(`${(timeMs / 1000).toFixed(0)}s`, rulerWidth / 2, y - 2);
      }

      if (!chart()) return;
      const subdivisions = Number(els.subdivision.value);
      let timeMs = model.snapTime(viewStart, chart(), subdivisions);
      if (timeMs < viewStart - 1) {
        const point = activeTimingPoint(viewStart, bounds);
        timeMs += point.beatLength / subdivisions;
      }
      let count = 0;
      while (timeMs <= viewEnd && count++ < 5000) {
        const point = activeTimingPoint(timeMs, bounds);
        const interval = point.beatLength / subdivisions;
        const y = timeToY(timeMs, bounds) - scrollTop;
        if (y >= headerHeight && y < height) {
          const beatPosition = (timeMs - point.timeMs) / point.beatLength;
          const isBeat = Math.abs(beatPosition - Math.round(beatPosition)) < 0.01;
          ctx.strokeStyle = isBeat ? '#49627c99' : '#34485e66';
          ctx.lineWidth = 1;
          ctx.beginPath();
          ctx.moveTo(rulerWidth, Math.round(y) + 0.5);
          ctx.lineTo(width, Math.round(y) + 0.5);
          ctx.stroke();
        }
        const next = model.snapTime(timeMs + interval, chart(), subdivisions);
        timeMs = next > timeMs ? next : timeMs + Math.max(1, interval);
      }
    }

    function drawNotes(ctx, width, height, bounds) {
      const eachLane = laneWidth(width);
      const scrollTop = els.scroll.scrollTop;
      for (const note of chart()?.notes || []) {
        const x = rulerWidth + note.lane * eachLane + eachLane / 2;
        const y = timeToY(note.startMs, bounds) - scrollTop;
        const selected = note.id === controller.state.selectedId;
        if (note.endMs != null) {
          const endY = timeToY(note.endMs, bounds) - scrollTop;
          const top = Math.min(y, endY);
          const bottom = Math.max(y, endY);
          ctx.fillStyle = selected ? '#a6efd0' : '#43b99c';
          ctx.strokeStyle = selected ? '#e0fff1' : '#80e2c1';
          ctx.lineWidth = selected ? 2 : 1;
          roundedRect(ctx, x - Math.min(15, eachLane * .23), top, Math.min(30, eachLane * .46), Math.max(10, bottom - top), 6);
          ctx.fill();
          ctx.stroke();
          ctx.fillStyle = '#c6ffe8';
          ctx.beginPath();
          ctx.arc(x, endY, 5, 0, Math.PI * 2);
          ctx.fill();
        } else {
          ctx.fillStyle = selected ? '#fff0c4' : '#ffc36d';
          ctx.strokeStyle = selected ? '#fff9e8' : '#ffe1ac';
          ctx.lineWidth = selected ? 2 : 1;
          roundedRect(ctx, x - Math.min(16, eachLane * .25), y - 7, Math.min(32, eachLane * .5), 14, 6);
          ctx.fill();
          ctx.stroke();
        }
        if ((y >= headerHeight && y <= height) || (note.endMs != null && timeToY(note.endMs, bounds) - scrollTop >= headerHeight)) {
          ctx.fillStyle = '#07121a';
          ctx.font = '700 8px Inter, system-ui, sans-serif';
          ctx.textAlign = 'center';
          ctx.textBaseline = 'middle';
          ctx.fillText(String(note.lane + 1), x, y);
        }
      }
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

    function drawPlayhead(ctx, width, height, bounds) {
      if (!chart()) return;
      const y = timeToY(currentAudioMs(), bounds) - els.scroll.scrollTop;
      els.playheadLabel.value = `${(currentAudioMs() / 1000).toFixed(3)} s`;
      if (y < headerHeight || y > height) return;
      ctx.strokeStyle = '#6de4ff';
      ctx.lineWidth = 2;
      ctx.shadowColor = '#61d9f2aa';
      ctx.shadowBlur = 8;
      ctx.beginPath();
      ctx.moveTo(rulerWidth, y);
      ctx.lineTo(width, y);
      ctx.stroke();
      ctx.shadowBlur = 0;
      ctx.fillStyle = '#6de4ff';
      ctx.beginPath();
      ctx.moveTo(rulerWidth, y - 5);
      ctx.lineTo(rulerWidth + 7, y);
      ctx.lineTo(rulerWidth, y + 5);
      ctx.fill();
    }

    function currentAudioMs() { return Number.isFinite(els.audio.currentTime) ? els.audio.currentTime * 1000 : 0; }

    function noteAt(lane, timeMs) {
      const tolerance = 14 / pxPerMs;
      return [...chart().notes].reverse().find(note => {
        if (note.lane !== lane) return false;
        if (note.endMs == null) return Math.abs(note.startMs - timeMs) <= tolerance;
        return timeMs >= note.startMs - tolerance && timeMs <= note.endMs + tolerance;
      }) || null;
    }

    function pointerPosition(event) {
      const rect = els.canvas.getBoundingClientRect();
      const x = event.clientX - rect.left;
      const globalY = event.clientY - els.scroll.getBoundingClientRect().top + els.scroll.scrollTop;
      const bounds = chartBounds();
      const lane = Math.max(0, Math.min(3, Math.floor((x - rulerWidth) / laneWidth(rect.width))));
      const timeMs = bounds.first + (globalY - headerHeight) / pxPerMs;
      return { lane, timeMs, x, globalY, bounds };
    }

    function handlePointerDown(event) {
      if (!chart() || event.button !== 0) return;
      const position = pointerPosition(event);
      if (position.x < rulerWidth || position.globalY < headerHeight) return;
      const timeMs = snapTime(position.timeMs);
      if (selectedTool === 'tap') {
        const note = controller.addNote(position.lane, timeMs);
        setStatus(`Added ${noteLabel(note)}.`);
        return;
      }
      if (selectedTool === 'hold') {
        if (!pendingHold) {
          pendingHold = { lane: position.lane, timeMs };
          setStatus(`Hold start set in lane ${position.lane + 1}. Click its endpoint.`);
        } else {
          const startMs = Math.min(pendingHold.timeMs, timeMs);
          const endMs = Math.max(pendingHold.timeMs, timeMs);
          const note = controller.addNote(pendingHold.lane, startMs, endMs);
          pendingHold = null;
          setStatus(`Added hold in lane ${note.lane + 1}.`);
        }
        return;
      }
      const note = noteAt(position.lane, position.timeMs);
      if (!note) {
        controller.selectNote(null);
        return;
      }
      controller.selectNote(note.id);
      const endY = note.endMs == null ? null : timeToY(note.endMs, position.bounds);
      const globalNoteY = timeToY(note.startMs, position.bounds);
      const nearEnd = endY != null && Math.abs(position.globalY - endY) <= 11;
      dragging = {
        id: note.id,
        mode: nearEnd ? 'end' : 'move',
        offsetMs: position.timeMs - note.startMs
      };
      if (!nearEnd) controller.beginEdit();
      else controller.beginEdit();
      els.canvas.setPointerCapture(event.pointerId);
    }

    function handlePointerMove(event) {
      if (!dragging || !chart()) return;
      const position = pointerPosition(event);
      const timeMs = snapTime(position.timeMs - (dragging.mode === 'move' ? dragging.offsetMs : 0));
      if (dragging.mode === 'end') controller.setHoldEnd(dragging.id, timeMs);
      else controller.moveNote(dragging.id, position.lane, timeMs);
    }

    function handlePointerUp() {
      if (!dragging) return;
      controller.endEdit();
      dragging = null;
    }

    function setTool(tool) {
      selectedTool = tool;
      pendingHold = null;
      for (const [name, button] of [['select', els.selectTool], ['tap', els.tapTool], ['hold', els.holdTool]]) {
        const selected = name === tool;
        button.classList.toggle('active', selected);
        button.setAttribute('aria-pressed', String(selected));
      }
      if (tool === 'hold') setStatus('Click a hold start, then its endpoint.');
      else setStatus(tool === 'tap' ? 'Click a lane and time to add a tap.' : 'Select a note to move or edit it.');
    }

    function sectionValue(input) { return Math.max(0, Number(input.value) || 0) * 1000; }

    async function playSection() {
      const startMs = sectionValue(els.sectionStart);
      const endMs = sectionValue(els.sectionEnd);
      if (!audioUrl) return;
      if (endMs <= startMs) {
        setStatus('Section end must be after its start.', true);
        return;
      }
      sectionEndMs = endMs;
      els.audio.currentTime = startMs / 1000;
      try {
        await els.audio.play();
        els.stopAudio.disabled = false;
        animatePlayhead();
        setStatus(`Auditioning ${(startMs / 1000).toFixed(2)}–${(endMs / 1000).toFixed(2)} s.`);
      } catch (error) {
        setStatus(`Could not play audio: ${error.message}`, true);
      }
    }

    function stopAudio() {
      els.audio.pause();
      sectionEndMs = null;
      els.stopAudio.disabled = true;
      cancelAnimationFrame(animationFrame);
      resizeCanvas();
    }

    function animatePlayhead() {
      cancelAnimationFrame(animationFrame);
      const frame = () => {
        if (sectionEndMs != null && currentAudioMs() >= sectionEndMs) {
          stopAudio();
          return;
        }
        resizeCanvas();
        if (!els.audio.paused) animationFrame = requestAnimationFrame(frame);
      };
      animationFrame = requestAnimationFrame(frame);
    }

    function downloadChart() {
      if (!chart()) return;
      const text = controller.serialize();
      const name = [chart().metadata.title, chart().metadata.version].filter(Boolean).join(' - ')
        .replace(/[\\/:*?"<>|]/g, '-').trim() || 'edited-mania-chart';
      const link = doc.createElement('a');
      link.href = URL.createObjectURL(new Blob([text], { type: 'text/plain;charset=utf-8' }));
      link.download = `${name}.osu`;
      link.click();
      setTimeout(() => URL.revokeObjectURL(link.href), 1000);
      setStatus(`Exported ${link.download}.`);
    }

    function openInPlayer() {
      if (!chart()) return;
      const encoded = encodeChart(controller.serialize());
      const hostedByPlayer = root.location?.pathname.startsWith('/editor/');
      const playerOrigin = hostedByPlayer
        ? root.location.origin
        : 'http://127.0.0.1:8765';
      const playerUrl = `${playerOrigin}/#osu=${encoded}`;
      root.open(playerUrl, '_blank', 'noopener');
      setStatus(hostedByPlayer
        ? 'Opened the edited chart in Ghost Race.'
        : 'Opened the chart in Ghost Race at 127.0.0.1:8765.');
    }

    els.chartFile.addEventListener('change', async () => {
      const file = els.chartFile.files?.[0];
      if (!file) return;
      try {
        controller.loadChart(await file.text());
        setStatus(`Loaded ${file.name}. Select its audio file to audition.`);
      } catch (error) {
        controller.state.chart = null;
        controller.state.selectedId = null;
        controller.state.undoStack = [];
        render();
        setStatus(error.message, true);
      }
    });
    els.audioFile.addEventListener('change', () => {
      const file = els.audioFile.files?.[0];
      if (!file) return;
      if (audioUrl) URL.revokeObjectURL(audioUrl);
      audioUrl = URL.createObjectURL(file);
      els.audio.src = audioUrl;
      els.audioName.textContent = file.name;
      els.playSection.disabled = false;
      els.setStart.disabled = false;
      els.setEnd.disabled = false;
      setStatus(`Audio ready: ${file.name}. Playhead follows the audio timeline.`);
    });
    els.selectTool.addEventListener('click', () => setTool('select'));
    els.tapTool.addEventListener('click', () => setTool('tap'));
    els.holdTool.addEventListener('click', () => setTool('hold'));
    els.undo.addEventListener('click', () => controller.undo());
    els.delete.addEventListener('click', () => controller.deleteNote());
    els.export.addEventListener('click', downloadChart);
    els.player.addEventListener('click', openInPlayer);
    els.scroll.addEventListener('scroll', resizeCanvas, { passive: true });
    root.addEventListener('resize', render);
    els.canvas.addEventListener('pointerdown', handlePointerDown);
    els.canvas.addEventListener('pointermove', handlePointerMove);
    els.canvas.addEventListener('pointerup', handlePointerUp);
    els.canvas.addEventListener('pointercancel', handlePointerUp);
    els.subdivision.addEventListener('change', render);
    els.snap.addEventListener('change', render);
    els.setStart.addEventListener('click', () => { els.sectionStart.value = (currentAudioMs() / 1000).toFixed(3); });
    els.setEnd.addEventListener('click', () => { els.sectionEnd.value = (currentAudioMs() / 1000).toFixed(3); });
    els.playSection.addEventListener('click', playSection);
    els.stopAudio.addEventListener('click', stopAudio);
    els.audio.addEventListener('timeupdate', () => {
      resizeCanvas();
      if (sectionEndMs != null && currentAudioMs() >= sectionEndMs) stopAudio();
    });
    els.audio.addEventListener('ended', stopAudio);
    doc.addEventListener('keydown', event => {
      if (['INPUT', 'SELECT', 'TEXTAREA'].includes(event.target.tagName)) return;
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'z') {
        event.preventDefault();
        controller.undo();
      } else if (event.key === 'Delete' || event.key === 'Backspace') {
        controller.deleteNote();
      }
    });
    render();
    const handoff = root.location?.hash.match(/^#osu=([A-Za-z0-9_-]+)$/);
    if (handoff) {
      try {
        controller.loadChart(decodeChart(handoff[1]));
        setStatus('Loaded the chart sent from Ghost Race.');
      } catch (error) {
        setStatus(error.message, true);
      }
    }
    return { controller, state: controller.state, render };
  }

  let activeController = null;
  function mountedController() {
    if (!activeController) throw new Error('Mount the chart editor or create a controller before editing.');
    return activeController;
  }

  return {
    createController,
    encodeChart,
    decodeChart,
    mount,
    loadChart: sourceText => mountedController().loadChart(sourceText),
    moveNote: (id, lane, startMs) => mountedController().moveNote(id, lane, startMs),
    addTap: (lane, startMs) => mountedController().addTap(lane, startMs),
    addHold: (lane, startMs, endMs) => mountedController().addHold(lane, startMs, endMs),
    setHoldEnd: (id, endMs) => mountedController().setHoldEnd(id, endMs),
    deleteNote: id => mountedController().deleteNote(id),
    undo: () => mountedController().undo(),
    exportText: () => mountedController().exportText(),
    getChart: () => mountedController().getChart()
  };
});
