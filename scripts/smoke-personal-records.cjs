const assert = require('node:assert/strict');
const path = require('node:path');

const root = process.cwd();
const raceBase = process.env.GHOST_RACE_BASE;
const recordsBase = process.env.PERSONAL_RECORDS_BASE;
const nativeFetch = global.fetch;
let fetchBase = raceBase;
global.fetch = (input, options) => nativeFetch(new URL(String(input), fetchBase), options);
global.addEventListener = () => {};

const frames = new Map();
let nextFrame = 1;
global.requestAnimationFrame = callback => {
  const id = nextFrame++;
  frames.set(id, callback);
  return id;
};
global.cancelAnimationFrame = id => frames.delete(id);

let exportedBlob;
global.URL.createObjectURL = blob => { exportedBlob = blob; return 'blob:personal-records-smoke'; };
global.URL.revokeObjectURL = () => {};

const noOp = () => {};
const canvasContext = {
  setTransform: noOp, clearRect: noOp, fillRect: noOp, strokeRect: noOp,
  beginPath: noOp, moveTo: noOp, lineTo: noOp, stroke: noOp, fill: noOp,
  arc: noOp, setLineDash: noOp, fillText: noOp,
  roundRect: noOp,
  createLinearGradient: () => ({ addColorStop: noOp }),
};

class Element {
  constructor(tag = 'div') {
    this.tagName = tag.toUpperCase();
    this.children = [];
    this.listeners = new Map();
    this.attributes = {};
    this.style = {};
    this.classList = {
      add: name => { this.className = `${this.className || ''} ${name}`.trim(); },
      remove: name => { this.className = (this.className || '').split(/\s+/).filter(item => item !== name).join(' '); },
      toggle: (name, force) => {
        const has = (this.className || '').split(/\s+/).includes(name);
        if (force ?? !has) this.classList.add(name); else this.classList.remove(name);
      },
    };
    this.value = '';
    this.textContent = '';
    this.innerHTML = '';
    this.disabled = false;
  }
  addEventListener(type, listener) {
    if (!this.listeners.has(type)) this.listeners.set(type, []);
    this.listeners.get(type).push(listener);
  }
  append(...nodes) { this.children.push(...nodes); }
  appendChild(node) { this.append(node); return node; }
  replaceChildren(...nodes) { this.children = [...nodes]; }
  setAttribute(name, value) { this.attributes[name] = String(value); }
  getBoundingClientRect() { return { width: 800, height: 500 }; }
  getContext() { return canvasContext; }
  click() { this.onclick?.(); for (const listener of this.listeners.get('click') || []) listener({ target: this }); }
  remove() {}
}

class Document {
  constructor(ids) {
    this.nodes = new Map(ids.map(id => [id, new Element(id === 'stage' ? 'canvas' : 'div')]));
    this.body = new Element('body');
  }
  getElementById(id) { return this.nodes.get(id) || null; }
  createElement(tag) { return new Element(tag); }
  createElementNS(_namespace, tag) { return new Element(tag); }
  addEventListener() {}
}

const wait = ms => new Promise(resolve => setTimeout(resolve, ms));
async function waitFor(check, label) {
  for (let attempt = 0; attempt < 100; attempt++) {
    if (await check()) return;
    await wait(10);
  }
  throw new Error(`Timed out waiting for ${label}.`);
}

function nextFrameAt(timestamp) {
  const entry = frames.entries().next().value;
  assert.ok(entry, 'race requested its next animation frame');
  const [id, callback] = entry;
  frames.delete(id);
  callback(timestamp);
}

async function main() {
  const raceHtml = await nativeFetch(raceBase);
  assert.ok((await raceHtml.text()).includes('Ghost Race'), 'existing play interface boots');
  const chartResponse = await nativeFetch(`${recordsBase}/fixtures/evening-garden.osu`);
  assert.equal(chartResponse.status, 200, 'sample chart is served');

  const GhostRace = require(path.join(root, 'tools/ghost_race/app.js'));
  const raceDoc = new Document([
    'chart-select', 'chart-file', 'ghost-select', 'replay-file', 'rate', 'rate-output',
    'start-button', 'pause-button', 'restart-button', 'chart-title', 'chart-details',
    'ghost-status', 'ghost-visible', 'stage', 'lane-buttons', 'race-state', 'progress-label',
    'key-hint', 'score-gap', 'player-score', 'ghost-score', 'combo-gap', 'combo-value',
    'accuracy-value', 'mean-value', 'histogram', 'sections', 'export-json', 'export-html', 'notice',
  ]);
  raceDoc.getElementById('chart-select').value = `${recordsBase}/fixtures/evening-garden.osu`;
  raceDoc.getElementById('chart-select').options = [{ text: 'Evening Garden · Warmup' }];
  raceDoc.getElementById('chart-select').selectedIndex = 0;
  raceDoc.getElementById('ghost-select').value = 'target';
  raceDoc.getElementById('rate').value = '1';
  raceDoc.getElementById('ghost-visible').checked = true;
  const race = GhostRace.mount(raceDoc);
  await waitFor(() => race.state.chart && race.state.ghost, 'the sample chart and target to load');
  assert.equal(race.state.chart.objects.length, 8);

  async function completeRun(offset) {
    race.start();
    let timestamp = 0;
    let nextObject = 0;
    let steps = 0;
    while (!race.state.done && steps++ < 300) {
      nextFrameAt(timestamp);
      timestamp += 50;
      while (nextObject < race.state.chart.objects.length &&
        race.state.clock >= race.state.chart.objects[nextObject].time_ms + offset) {
        race.hit(race.state.chart.objects[nextObject].column);
        nextObject++;
      }
    }
    assert.ok(race.state.done, `the existing race completion path ran (clock ${race.state.clock}, duration ${race.state.chart.duration_ms}, running ${race.state.running}, frames ${frames.size}, steps ${steps})`);
    assert.equal(nextObject, 8, 'the run hit every sample note');
    assert.ok(race.state.completedResult, 'completion produced a result card');
    await waitFor(async () => {
      const response = await nativeFetch(`${recordsBase}/api/records`);
      return (await response.json()).length >= completeRun.playCount;
    }, 'the finished play to persist');
  }
  completeRun.playCount = 1;
  await completeRun(0);
  completeRun.playCount = 2;
  await completeRun(50);

  fetchBase = recordsBase;
  const personalHtml = await nativeFetch(recordsBase);
  assert.ok((await personalHtml.text()).includes('Personal Records'), 'records interface reopens');
  const PersonalRecords = require(path.join(root, 'tools/personal_records/app.js'));
  const recordsDoc = new Document(['search', 'import-file', 'record-count', 'leaderboard-body', 'progress-heading', 'progress-content', 'export-card', 'notice']);
  const recordsView = PersonalRecords.mount(recordsDoc);
  await waitFor(() => recordsDoc.getElementById('record-count').textContent.includes('2 plays'), 'both finished plays to load into records');

  const rows = recordsDoc.getElementById('leaderboard-body').children;
  assert.equal(rows.length, 1, 'same chart, rate, and mode share one leaderboard row');
  assert.match(rows[0].children[2].innerHTML, /8,000/, 'leaderboard shows the correct personal-best score');
  const progress = recordsDoc.getElementById('progress-content');
  assert.equal(recordsDoc.getElementById('progress-heading').textContent, 'Evening Garden');
  assert.match(progress.children[1].children[2].children[1].textContent, /-30\.00 pp/, 'recent accuracy improvement reflects both runs');

  recordsDoc.getElementById('export-card').click();
  assert.ok(exportedBlob, 'the records export button created a standalone HTML download');
  const card = await exportedBlob.text();
  assert.match(card, /Evening Garden/);
  assert.match(card, /8,000/);
  assert.match(card, /Accuracy over time/);
  assert.match(card, /Personal progress saved on this device/);
  console.log('personal records smoke: two completed runs, PB 8,000, accuracy trend, standalone HTML export');
}

main().catch(error => { console.error(error); process.exitCode = 1; });
