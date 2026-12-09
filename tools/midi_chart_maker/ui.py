"""曲库服务可直接返回的本地 MIDI 制谱页面。"""

from __future__ import annotations


def render_page() -> str:
    """返回自包含的中文 MIDI 导入与预览界面。"""
    return r'''<!doctype html>
<html lang="zh-CN">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <meta name="color-scheme" content="dark">
  <title>本地 MIDI 制谱 · ManiaForge</title>
  <style>
    :root{color-scheme:dark;--bg:#0d1219;--panel:#151e29;--panel2:#1a2633;--border:#2b3a4d;--text:#edf4fb;--muted:#97a7ba;--cyan:#6bdaf0;--mint:#83e5ba;--amber:#ffc875;--red:#ff8492;font-family:Inter,ui-sans-serif,system-ui,-apple-system,BlinkMacSystemFont,"Segoe UI",sans-serif}
    *{box-sizing:border-box}body{margin:0;min-width:320px;min-height:100vh;color:var(--text);background:radial-gradient(ellipse at 85% -10%,#243a49 0%,transparent 38%),var(--bg)}
    button,input,select{font:inherit}button,a.button{color:var(--text);background:#202d3c;border:1px solid #354a61;border-radius:8px;padding:9px 13px;cursor:pointer;text-decoration:none;transition:.15s ease}button:hover:not(:disabled),a.button:hover{background:#2a3d52;border-color:#5d7c96}button:disabled{cursor:default;opacity:.45}button.primary,a.button.primary{color:#07171a;background:var(--cyan);border-color:var(--cyan);font-weight:800}.shell{width:min(1100px,calc(100% - 36px));margin:0 auto;padding:28px 0}.topbar{display:flex;justify-content:space-between;align-items:center;gap:20px;margin-bottom:18px}h1,h2,p{margin:0}h1{margin-top:4px;font-size:clamp(27px,4vw,38px);letter-spacing:-.045em}.eyebrow{color:var(--cyan);font-size:10px;font-weight:850;letter-spacing:.16em}.subhead,.muted,.hint{color:var(--muted);font-size:13px}.subhead{margin-top:5px}.panel{background:linear-gradient(145deg,#192330,#141c26);border:1px solid var(--border);border-radius:12px;box-shadow:0 14px 38px #00000025;padding:18px;margin-bottom:14px}.panel-head{display:flex;justify-content:space-between;align-items:center;gap:12px;margin-bottom:14px}.panel-head h2{font-size:17px}.form-grid{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:13px}.field{display:grid;gap:6px}.field>span{color:#cad7e5;font-size:12px;font-weight:700}.field input,.field select{width:100%;min-height:40px;padding:8px 10px;color:var(--text);background:#0f1720;border:1px solid #354a61;border-radius:7px}.file-row{display:flex;flex-wrap:wrap;align-items:center;gap:10px}.file-row input{max-width:100%}input[type=file]::file-selector-button{margin-right:10px;padding:8px 11px;color:var(--text);background:#202d3c;border:1px solid #354a61;border-radius:6px;cursor:pointer}.hint{margin-top:9px;line-height:1.5}.status{min-height:21px;margin-top:10px;color:var(--muted);font-size:13px}.status.error{color:var(--red)}.status.success{color:var(--mint)}.actions{display:flex;flex-wrap:wrap;gap:8px;margin-top:14px}.track-meta{margin-top:9px;color:var(--muted);font-size:12px}.audio-block{margin-top:14px}.audio-block audio{display:block;width:min(100%,500px);height:40px}.preview-summary{display:flex;flex-wrap:wrap;gap:9px;margin:6px 0 12px}.pill{padding:5px 9px;border:1px solid var(--border);border-radius:999px;color:#d6e5f1;background:#101923;font-size:12px}.chart-preview{position:relative;display:grid;grid-template-columns:52px minmax(0,1fr);min-height:132px;overflow-x:auto;background:#0c141d;border:1px solid #28394a;border-radius:8px}.lane-labels{display:grid;grid-template-rows:repeat(4,1fr);border-right:1px solid #28394a}.lane-labels span{display:grid;place-items:center;color:var(--muted);font-size:12px;border-bottom:1px solid #1d2b39}.lane-labels span:last-child{border-bottom:0}.chart-canvas{position:relative;min-width:420px;height:132px;background-image:linear-gradient(to right,#ffffff0c 1px,transparent 1px),linear-gradient(to bottom,#ffffff0b 1px,transparent 1px);background-size:10% 25%}.note{position:absolute;min-width:7px;transform:translateX(-50%);border-radius:4px;background:var(--cyan);box-shadow:0 0 8px #6bdaf055}.note.hold{background:var(--amber);border-radius:5px}.note-key{position:absolute;left:50%;top:50%;transform:translate(-50%,-50%);color:#081419;font-size:9px;font-weight:900;pointer-events:none}.result{display:none;margin-top:13px;padding:13px;border:1px solid #335646;border-radius:8px;background:#112219}.result.visible{display:block}.result strong{color:var(--mint)}.result p{margin-top:6px;color:#d6e5dc;font-size:13px;line-height:1.6}.result code{overflow-wrap:anywhere}.sr-only{position:absolute;width:1px;height:1px;padding:0;margin:-1px;overflow:hidden;clip:rect(0,0,0,0);white-space:nowrap;border:0}
    @media(max-width:650px){.shell{width:calc(100% - 24px);padding-top:18px}.topbar{align-items:flex-start;flex-direction:column}.form-grid{grid-template-columns:1fr}.panel{padding:14px}}
  </style>
</head>
<body>
  <main class="shell">
    <header class="topbar">
      <div><p class="eyebrow">MANIAFORGE · 本地 MIDI</p><h1>把旋律变成四键谱面</h1><p class="subhead">选择有权使用的 MIDI，试听轨道、预览按键分布，再把谱面加入曲库。</p></div>
      <a class="button" href="/">返回曲库</a>
    </header>
    <section class="panel" aria-labelledby="upload-title">
      <div class="panel-head"><div><p class="eyebrow">第一步</p><h2 id="upload-title">选择本地 MIDI 文件</h2></div></div>
      <div class="file-row"><label class="sr-only" for="midi-file">选择 MIDI 文件</label><input id="midi-file" type="file" accept=".mid,.midi,audio/midi,audio/x-midi"><span id="file-name" class="muted">尚未选择文件</span></div>
      <p class="hint">文件只用于本次制谱和试听，不会上传到外部服务。支持标准 MIDI 文件。</p>
      <p id="upload-status" class="status" role="status" aria-live="polite"></p>
    </section>
    <section id="settings-panel" class="panel" hidden aria-labelledby="settings-title">
      <div class="panel-head"><div><p class="eyebrow">第二步</p><h2 id="settings-title">选择旋律轨道与难度</h2></div></div>
      <div class="form-grid">
        <label class="field"><span>旋律轨道</span><select id="track-select"></select></label>
        <label class="field"><span>难度</span><select id="difficulty"><option value="easy">简单 · 较低音符密度</option><option value="hard">标准 · 保留更多音符</option></select></label>
        <label class="field"><span>加入曲库目录</span><select id="root-select" required><option value="">正在读取曲库目录…</option></select></label>
        <label class="field"><span>谱面曲名</span><input id="title" maxlength="100" autocomplete="off"></label>
        <label class="field"><span>艺术家</span><input id="artist" maxlength="100" autocomplete="off" placeholder="可留空"></label>
        <label class="field"><span>长音阈值（毫秒）</span><input id="hold-threshold" type="number" min="1" max="10000" step="10" value="250"></label>
      </div>
      <p id="root-hint" class="hint">生成文件将保存到已登记的曲库目录中。</p>
      <p id="track-meta" class="track-meta"></p>
      <div class="audio-block"><p class="muted">轨道试听</p><audio id="track-audio" controls preload="none" hidden></audio><p id="audio-hint" class="hint">选择轨道后可试听其合成音频。</p></div>
      <div class="actions"><button id="refresh-preview" type="button">更新谱面预览</button><button id="generate-button" class="primary" type="button">生成并加入曲库</button></div>
      <p id="work-status" class="status" role="status" aria-live="polite"></p>
    </section>
    <section id="preview-panel" class="panel" hidden aria-labelledby="preview-title">
      <div class="panel-head"><div><p class="eyebrow">谱面预览</p><h2 id="preview-title">四键按键分布</h2></div></div>
      <div id="preview-summary" class="preview-summary"></div>
      <div class="chart-preview" role="img" aria-label="四键谱面时间预览"><div class="lane-labels"><span>左</span><span>下</span><span>上</span><span>右</span></div><div id="chart-canvas" class="chart-canvas"></div></div>
      <p class="hint">横向表示音符时间，橙色音符为长按；每个音符在四个按键中分配。</p>
    </section>
    <section id="result-panel" class="result" aria-live="polite"><strong>谱面已加入曲库</strong><p id="result-copy"></p><p><a href="/">返回曲库，在歌曲列表中选择新难度即可开始游玩。</a></p></section>
  </main>
  <script>
    const fileInput = document.querySelector('#midi-file');
    const fileName = document.querySelector('#file-name');
    const uploadStatus = document.querySelector('#upload-status');
    const settingsPanel = document.querySelector('#settings-panel');
    const previewPanel = document.querySelector('#preview-panel');
    const trackSelect = document.querySelector('#track-select');
    const rootSelect = document.querySelector('#root-select');
    const rootHint = document.querySelector('#root-hint');
    const difficultySelect = document.querySelector('#difficulty');
    const holdInput = document.querySelector('#hold-threshold');
    const titleInput = document.querySelector('#title');
    const artistInput = document.querySelector('#artist');
    const workStatus = document.querySelector('#work-status');
    const trackAudio = document.querySelector('#track-audio');
    const audioHint = document.querySelector('#audio-hint');
    const previewSummary = document.querySelector('#preview-summary');
    const chartCanvas = document.querySelector('#chart-canvas');
    const resultPanel = document.querySelector('#result-panel');
    const resultCopy = document.querySelector('#result-copy');
    let uploadId = '';
    let tracks = [];
    let audioUrl = '';
    let previewTimer = 0;
    let requestNumber = 0;

    function setStatus(element, message, kind = '') {
      element.textContent = message;
      element.className = `status ${kind}`.trim();
    }
    async function jsonRequest(path, body) {
      const response = await fetch(path, {
        method: 'POST', headers: {'Content-Type': 'application/json'}, body: JSON.stringify(body)
      });
      const data = await response.json();
      if (!response.ok) throw new Error(data.error || '请求未能完成。');
      return data;
    }
    function currentOptions() {
      return {
        upload_id: uploadId,
        track_index: Number(trackSelect.value),
        root_path: rootSelect.value,
        difficulty: difficultySelect.value,
        hold_threshold_ms: Number(holdInput.value),
        title: titleInput.value.trim(),
        artist: artistInput.value.trim()
      };
    }
    function selectedTrack() { return tracks.find(track => track.index === Number(trackSelect.value)); }
    function drawPreview(data) {
      chartCanvas.replaceChildren();
      const notes = data.notes || [];
      const totalMs = Math.max(1, ...notes.map(note => note.end_time_ms || note.time_ms || 0));
      for (const note of notes) {
        const marker = document.createElement('span');
        marker.className = `note${note.is_hold ? ' hold' : ''}`;
        marker.style.left = `${Math.max(0, Math.min(100, note.time_ms / totalMs * 100))}%`;
        marker.style.top = `calc(${(note.column + .5) * 25}% - 4px)`;
        marker.style.width = note.is_hold ? `${Math.max(1.5, (note.end_time_ms - note.time_ms) / totalMs * 100)}%` : '8px';
        marker.style.height = '8px';
        const key = document.createElement('span');
        key.className = 'note-key'; key.textContent = String(note.column + 1); marker.append(key);
        chartCanvas.append(marker);
      }
      previewSummary.replaceChildren();
      const labels = ['左键', '下键', '上键', '右键'];
      (data.lane_counts || [0, 0, 0, 0]).forEach((count, index) => {
        const pill = document.createElement('span'); pill.className = 'pill'; pill.textContent = `${labels[index]} ${count}`; previewSummary.append(pill);
      });
      for (const text of [`共 ${data.note_count ?? notes.length} 个音符`, `长按 ${data.hold_count ?? notes.filter(note => note.is_hold).length} 个`]) {
        const pill = document.createElement('span'); pill.className = 'pill'; pill.textContent = text; previewSummary.append(pill);
      }
      if (data.dropped_conflicts) {
        const pill = document.createElement('span'); pill.className = 'pill'; pill.textContent = `跳过冲突音符 ${data.dropped_conflicts} 个`; previewSummary.append(pill);
      }
      previewPanel.hidden = false;
    }
    async function refreshChartPreview() {
      if (!uploadId || !trackSelect.value) return;
      const requestId = ++requestNumber;
      setStatus(workStatus, '正在计算谱面预览…');
      try {
        const data = await jsonRequest('/api/midi-maker/chart-preview', currentOptions());
        if (requestId !== requestNumber) return;
        drawPreview(data);
        setStatus(workStatus, '预览已更新。');
      } catch (error) {
        if (requestId === requestNumber) setStatus(workStatus, error.message, 'error');
      }
    }
    async function refreshAudio() {
      if (!uploadId || !trackSelect.value) return;
      try {
        const response = await fetch('/api/midi-maker/preview', {
          method: 'POST', headers: {'Content-Type': 'application/json'},
          body: JSON.stringify({upload_id: uploadId, track_index: Number(trackSelect.value)})
        });
        if (!response.ok) {
          const data = await response.json(); throw new Error(data.error || '试听音频生成失败。');
        }
        const nextUrl = URL.createObjectURL(await response.blob());
        if (audioUrl) URL.revokeObjectURL(audioUrl);
        audioUrl = nextUrl; trackAudio.src = audioUrl; trackAudio.hidden = false; audioHint.hidden = true;
      } catch (error) {
        trackAudio.hidden = true; audioHint.hidden = false; audioHint.textContent = error.message;
      }
    }
    function schedulePreview() { clearTimeout(previewTimer); previewTimer = setTimeout(refreshChartPreview, 180); }

    async function loadLibraryRoots() {
      const button = document.querySelector('#generate-button');
      try {
        const response = await fetch('/api/library');
        const data = await response.json();
        if (!response.ok) throw new Error(data.error || '无法读取曲库目录。');
        const roots = (data.roots || []).filter(root => root.exists && root.path);
        rootSelect.replaceChildren();
        if (!roots.length) {
          const option = document.createElement('option');
          option.value = ''; option.textContent = '暂无可用目录，请先在曲库添加目录';
          rootSelect.append(option); rootSelect.disabled = true; button.disabled = true;
          rootHint.textContent = '请先返回曲库添加一个存在且可写的谱面目录，再重新打开制谱页面。';
          return;
        }
        for (const root of roots) {
          const option = document.createElement('option');
          option.value = root.path; option.textContent = root.path;
          rootSelect.append(option);
        }
        rootSelect.disabled = false;
        button.disabled = false;
      } catch (error) {
        rootSelect.replaceChildren();
        const option = document.createElement('option');
        option.value = ''; option.textContent = '曲库目录读取失败';
        rootSelect.append(option); rootSelect.disabled = true; button.disabled = true;
        rootHint.textContent = error.message;
      }
    }

    fileInput.addEventListener('change', async () => {
      const file = fileInput.files?.[0];
      if (!file) return;
      uploadId = ''; tracks = []; settingsPanel.hidden = true; previewPanel.hidden = true; resultPanel.classList.remove('visible');
      fileName.textContent = file.name; setStatus(uploadStatus, '正在读取 MIDI 轨道…');
      try {
        const response = await fetch('/api/midi-maker/analyze', {
          method: 'POST', headers: {'Content-Type': 'application/octet-stream', 'X-MIDI-Filename': encodeURIComponent(file.name)}, body: file
        });
        const data = await response.json();
        if (!response.ok) throw new Error(data.error || '无法读取此 MIDI 文件。');
        uploadId = data.upload_id; tracks = data.tracks || [];
        if (!tracks.length) throw new Error('此 MIDI 文件没有包含音符的轨道。');
        trackSelect.replaceChildren();
        for (const track of tracks) {
          const option = document.createElement('option'); option.value = String(track.index);
          option.textContent = `${track.index + 1}. ${track.name} · ${track.note_count} 个音符`;
          option.disabled = track.note_count < 1;
          trackSelect.append(option);
        }
        titleInput.value = data.title || file.name.replace(/\.(midi?)$/i, '');
        const first = tracks.find(track => track.note_count > 0) || tracks[0]; trackSelect.value = String(first.index);
        settingsPanel.hidden = false;
        setStatus(uploadStatus, `已读取 ${tracks.length} 条轨道，请选择旋律并试听。`, 'success');
        updateTrackMeta(); refreshAudio(); refreshChartPreview();
      } catch (error) { setStatus(uploadStatus, error.message, 'error'); }
    });
    function updateTrackMeta() {
      const track = selectedTrack(); if (!track) return;
      document.querySelector('#track-meta').textContent = `轨道 ${track.index + 1} · ${track.name} · ${track.note_count} 个音符 · 约 ${(track.duration_ms / 1000).toFixed(1)} 秒`;
    }
    trackSelect.addEventListener('change', () => { updateTrackMeta(); refreshAudio(); refreshChartPreview(); });
    difficultySelect.addEventListener('change', schedulePreview);
    holdInput.addEventListener('input', schedulePreview);
    titleInput.addEventListener('change', schedulePreview);
    document.querySelector('#refresh-preview').addEventListener('click', refreshChartPreview);
    document.querySelector('#generate-button').addEventListener('click', async event => {
      const button = event.currentTarget;
      if (!uploadId || !rootSelect.value) {
        setStatus(workStatus, '请先选择 MIDI 文件和已登记的曲库目录。', 'error'); return;
      }
      if (!Number.isInteger(Number(holdInput.value)) || Number(holdInput.value) < 1) {
        setStatus(workStatus, '长音阈值需要是大于 0 的毫秒数。', 'error'); return;
      }
      button.disabled = true; setStatus(workStatus, '正在生成谱面与试听音频…');
      try {
        const result = await jsonRequest('/api/midi-maker/generate', currentOptions());
        if (result.lane_counts) drawPreview({
          ...result,
          notes: result.notes || []
        });
        const paths = [result.chart_path, result.audio_path].filter(Boolean).map(path => path.split(/[\\/]/).pop());
        resultCopy.textContent = `${paths.join(' · ')} · ${result.note_count} 个音符，长按 ${result.hold_count} 个。`;
        resultPanel.classList.add('visible');
        setStatus(workStatus, '已完成生成并重新扫描曲库。', 'success');
      } catch (error) { setStatus(workStatus, error.message, 'error'); }
      finally { button.disabled = false; }
    });
    window.addEventListener('beforeunload', () => { if (audioUrl) URL.revokeObjectURL(audioUrl); });
    loadLibraryRoots();
  </script>
</body>
</html>'''


if __name__ == "__main__":
    print(render_page())
