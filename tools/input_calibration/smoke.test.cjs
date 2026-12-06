const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

const page = fs.readFileSync(`${__dirname}/index.html`, 'utf8');
const script = page.split('<script>', 2)[1].split('</script>', 1)[0];
const elements = new Map();
const documentListeners = new Map();

function element(id) {
  if (!elements.has(id)) {
    const item = {
      id, textContent: '', innerHTML: '', value: '', disabled: false,
      firstElementChild: { style: {} },
      listeners: new Map(),
      classList: { add() {}, remove() {} },
      addEventListener(name, handler) { this.listeners.set(name, handler); },
    };
    elements.set(id, item);
  }
  return elements.get(id);
}

class AudioContextStub {
  constructor() { this.currentTime = 1; this.baseLatency = 0; this.state = 'running'; this.destination = {}; }
  resume() { return Promise.resolve(); }
  getOutputTimestamp() { return { performanceTime: 1000, contextTime: 1 }; }
  createGain() { return { gain: { setValueAtTime() {}, exponentialRampToValueAtTime() {} }, connect() {} }; }
  createOscillator() { return { frequency: {}, connect() {}, start() {}, stop() {} }; }
}

const document = {
  getElementById: element,
  addEventListener(name, handler) { documentListeners.set(name, handler); },
};
const context = vm.createContext({
  document,
  AudioContext: AudioContextStub,
  performance: { now: () => 1000 },
  fetch: async () => ({ ok: true, json: async () => ({ timing_offset_ms: 20 }) }),
  setTimeout: () => 1,
  clearTimeout() {},
  setInterval: () => 1,
  clearInterval() {},
});

async function smoke() {
  vm.runInContext(script, context);
  assert.equal(element('tapCount').textContent, '0 次有效敲击', '页面初始化渲染有效');
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(element('savedOffset').textContent, '+20.0 ms', '设置接口读取后更新当前偏移');

  await element('start').listeners.get('click')();
  documentListeners.get('keydown')({
    code: 'Space', repeat: false, timeStamp: 6200, preventDefault() {},
  });
  assert.equal(element('tapCount').textContent, '1 次有效敲击');
  assert.match(element('events').innerHTML, /第 1 拍 · 基本正点/);
  assert.match(element('events').innerHTML, /\+0\.0 毫秒/);
  console.log('input calibration smoke: 初始化、设置读取与逐拍敲击显示通过（测试事件为脚本合成，不测硬件延迟）');
}

smoke().catch(error => { console.error(error); process.exitCode = 1; });
