const assert = require('node:assert/strict');
const { spawn } = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const GhostRace = require('../ghost_race/app.js');

const root = path.resolve(__dirname, '../..');
const pageHtml = fs.readFileSync(path.join(__dirname, 'index.html'), 'utf8');
const script = pageHtml.match(/<script>([\s\S]*?)<\/script>/)[1];
const chartText = fs.readFileSync(path.join(root, 'tools/section_practice/fixtures/loop-study.osu'), 'utf8');

function waitForServer(server) {
  return new Promise((resolve, reject) => {
    let output = '';
    const timeout = setTimeout(() => reject(new Error('本地播放器服务启动超时')), 5000);
    server.stdout.on('data', chunk => {
      output += chunk;
      const match = output.match(/http:\/\/127\.0\.0\.1:(\d+)\//);
      if (match) {
        clearTimeout(timeout);
        resolve(Number(match[1]));
      }
    });
    server.once('exit', code => {
      clearTimeout(timeout);
      reject(new Error(`本地播放器服务提前退出，状态码 ${code}`));
    });
  });
}

function createCalibrationPage(baseUrl, { useOutputTimestamp = true, baseLatency = 0, outputLatency = 0 } = {}) {
  const elements = new Map();
  const documentListeners = new Map();
  const requests = [];
  let clockTick = null;

  function element(id) {
    if (!elements.has(id)) {
      elements.set(id, {
        id, textContent: '', innerHTML: '', value: '', disabled: false, style: {},
        firstElementChild: { style: {} }, listeners: new Map(),
        classList: { add() {}, remove() {} },
        addEventListener(name, handler) { this.listeners.set(name, handler); },
      });
    }
    return elements.get(id);
  }

  class AudioContextStub {
    constructor() {
      this.currentTime = 1;
      this.baseLatency = baseLatency;
      this.outputLatency = outputLatency;
      this.state = 'running';
      this.destination = {};
      this.beats = [];
      if (!useOutputTimestamp) this.getOutputTimestamp = undefined;
      AudioContextStub.latest = this;
    }
    resume() { return Promise.resolve(); }
    getOutputTimestamp() { return { performanceTime: 1000, contextTime: 1 }; }
    createGain() {
      return { gain: { setValueAtTime() {}, exponentialRampToValueAtTime() {} }, connect() {} };
    }
    createOscillator() {
      return {
        frequency: {}, connect() {}, start: at => this.beats.push(at), stop() {},
      };
    }
  }

  const document = {
    getElementById: element,
    addEventListener(name, handler) { documentListeners.set(name, handler); },
  };
  const fetch = (...args) => {
    const request = globalThis.fetch(new URL(args[0], baseUrl), args[1]);
    requests.push(request);
    return request;
  };
  const context = vm.createContext({
    document, AudioContext: AudioContextStub, performance: { now: () => 1000 }, fetch,
    setTimeout: () => 1, clearTimeout() {},
    setInterval: handler => { clockTick = handler; return 1; }, clearInterval() {},
  });
  vm.runInContext(script, context);

  return {
    elements,
    audio: () => AudioContextStub.latest,
    tick: () => clockTick(),
    keydown: timeStamp => documentListeners.get('keydown')({
      code: 'Space', repeat: false, timeStamp, preventDefault() {},
    }),
    async waitForClock() {
      for (let attempt = 0; attempt < 20 && !clockTick; attempt++) {
        await new Promise(resolve => setImmediate(resolve));
      }
      assert.equal(typeof clockTick, 'function', `节拍会话注册时钟更新器；提示：${elements.get('toast')?.textContent || '无'}`);
    },
    async settle() {
      while (!elements.get('savedOffset').textContent) {
        if (requests.length) await Promise.all(requests.splice(0));
        await new Promise(resolve => setImmediate(resolve));
      }
    },
  };
}

async function jsonRequest(baseUrl, route, method = 'GET', body) {
  const response = await fetch(new URL(route, baseUrl), {
    method,
    headers: body === undefined ? {} : { 'Content-Type': 'application/json' },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  assert.equal(response.ok, true, `${method} ${route} 返回 HTTP ${response.status}`);
  return response.json();
}

function verifyShortChart(offsetMs) {
  const chart = GhostRace.parseOsu(chartText);
  const events = chart.objects.flatMap(object => {
    const down = { time_ms: object.time_ms + offsetMs, column: object.column, action: 'down' };
    if (!object.is_hold) return [down];
    return [down, { time_ms: object.end_time_ms + offsetMs, column: object.column, action: 'up' }];
  });
  const result = GhostRace.align(chart, { events }, Infinity, offsetMs);
  assert.equal(result.counts.great, chart.objects.length, `${offsetMs} ms 校正后原创短谱全谱正点`);
  assert.equal(result.mean_signed_error_ms, 0);
  assert.deepEqual(result.notes.map(note => note.time_ms), chart.objects.map(object => object.time_ms), '偏移不改变谱面音符时间');
}

async function main() {
  const temporary = fs.mkdtempSync(path.join(__dirname, '.flow-smoke-'));
  const server = spawn('python3', [
    '-u', path.join(root, 'tools/ghost_race/serve.py'), '--host', '127.0.0.1', '--port', '0',
  ], {
    cwd: root,
    env: { ...process.env, MANIAFORGE_SETTINGS_PATH: path.join(temporary, 'settings.json') },
    stdio: ['ignore', 'pipe', 'ignore'],
  });

  try {
    const port = await waitForServer(server);
    const baseUrl = `http://127.0.0.1:${port}/`;
    const playerResponse = await fetch(baseUrl);
    assert.equal(playerResponse.status, 200);
    const playerHtml = await playerResponse.text();
    assert.match(playerHtml, /<section class="setup panel" aria-label="游戏设置">[\s\S]*?href="\/input-calibration\/">输入偏移校准[\s\S]*?<\/section>/,
      '输入偏移校准从播放器的游戏设置区进入');
    const calibrationResponse = await fetch(new URL('/input-calibration/', baseUrl));
    assert.equal(calibrationResponse.status, 200, '播放器设置入口可打开校准页');

    const page = createCalibrationPage(baseUrl);
    await page.settle();
    assert.equal(page.elements.get('savedOffset').textContent, '+0.0 ms');
    await page.elements.get('start').listeners.get('click')();
    await page.waitForClock();

    const audio = page.audio();
    const beatSeconds = 0.6;
    const firstBeat = audio.beats[0];
    assert.equal(audio.beats.length, 32, '程序生成 8 个预备拍和 24 个测量拍');
    for (let beat = 0; beat < 8; beat++) {
      audio.currentTime = firstBeat + beat * beatSeconds + 0.01;
      page.tick();
      assert.equal(page.elements.get('phase').textContent, '预备拍');
      if (beat === 0) page.keydown((firstBeat + beat * beatSeconds) * 1000);
    }
    assert.equal(page.elements.get('tapCount').textContent, '0 次有效敲击', '预备拍不计入测量');

    audio.currentTime = firstBeat + 8 * beatSeconds + 0.01;
    page.tick();
    assert.equal(page.elements.get('phase').textContent, '敲击测量');
    const errors = [30, 35, 40];
    for (let tap = 0; tap < 24; tap++) {
      const target = firstBeat + (8 + tap) * beatSeconds;
      audio.currentTime = target + 0.01;
      page.keydown(target * 1000 + errors[tap % errors.length]);
    }
    audio.currentTime = firstBeat + 32 * beatSeconds + 0.1;
    page.tick();
    assert.equal(page.elements.get('tapCount').textContent, '24 次有效敲击');
    assert.equal(page.elements.get('suggestion').textContent, '+35.0 ms');

    page.elements.get('apply').listeners.get('click')();
    assert.equal(page.elements.get('draft').value, '35.0', '应用按钮填入中位数建议');
    page.elements.get('draft').value = '40';
    page.elements.get('draft').listeners.get('input')();
    assert.match(page.elements.get('preview').textContent, /多校正 \+40\.0 ms/);
    await page.elements.get('save').listeners.get('click')();
    assert.equal((await jsonRequest(baseUrl, '/api/settings')).timing_offset_ms, 40, '微调值通过设置 API 持久化');

    await page.elements.get('restart').listeners.get('click')();
    assert.equal(page.elements.get('phase').textContent, '待开始', '重新校准返回待开始阶段');
    assert.equal(page.elements.get('tapCount').textContent, '0 次有效敲击', '重新校准清空输入槽');
    assert.match(page.elements.get('events').innerHTML, /完成校准后显示逐拍时差/);
    assert.equal(page.elements.get('suggestion').textContent, '—', '重新校准清空偏移建议');
    assert.equal(page.elements.get('apply').disabled, true);
    await page.elements.get('start').listeners.get('click')();
    assert.equal(page.audio().beats.length, 64, '重新开始会额外生成一轮 32 拍');
    assert.equal(page.elements.get('phase').textContent, '预备拍');
    assert.equal(page.elements.get('tapCount').textContent, '0 次有效敲击', '新一轮从空输入槽开始');
    assert.equal(page.elements.get('suggestion').textContent, '—');
    await page.elements.get('restart').listeners.get('click')();

    const restartedPage = createCalibrationPage(baseUrl);
    await restartedPage.settle();
    assert.equal(restartedPage.elements.get('savedOffset').textContent, '+40.0 ms', '重启页面后读回已保存值');
    verifyShortChart(40);
    await jsonRequest(baseUrl, '/api/save', 'POST', { timing_offset_ms: -40 });
    verifyShortChart(-40);

    await restartedPage.elements.get('defaults').listeners.get('click')();
    assert.equal(restartedPage.elements.get('savedOffset').textContent, '+0.0 ms');
    assert.equal((await jsonRequest(baseUrl, '/api/settings')).timing_offset_ms, 0, '恢复默认值也已持久化');

    const fallbackPage = createCalibrationPage(baseUrl, { useOutputTimestamp: false, baseLatency: 0.03, outputLatency: 0.04 });
    await fallbackPage.settle();
    await fallbackPage.elements.get('start').listeners.get('click')();
    await fallbackPage.waitForClock();
    const fallbackAudio = fallbackPage.audio();
    const outputDelay = fallbackAudio.baseLatency + fallbackAudio.outputLatency;
    for (let tap = 0; tap < 24; tap++) {
      const target = fallbackAudio.beats[0] + (8 + tap) * beatSeconds;
      fallbackAudio.currentTime = target + 0.01;
      fallbackPage.keydown(1000 + (target - 1 + outputDelay) * 1000 + 25);
    }
    fallbackAudio.currentTime = fallbackAudio.beats[0] + 32 * beatSeconds + 0.1;
    fallbackPage.tick();
    assert.equal(fallbackPage.elements.get('suggestion').textContent, '+25.0 ms', '无 output timestamp 时使用 baseLatency 与 outputLatency 对齐声音目标');
    console.log('输入偏移流程通过：入口、32 个生成节拍、24 次敲击、中位数建议、应用微调、保存重启、±40 ms 原创短谱试玩及恢复默认。');
  } finally {
    if (server.exitCode === null && server.signalCode === null) {
      server.kill();
      await new Promise(resolve => server.once('exit', resolve));
    }
    fs.rmSync(temporary, { recursive: true, force: true });
  }
}

main().catch(error => { console.error(error); process.exitCode = 1; });
