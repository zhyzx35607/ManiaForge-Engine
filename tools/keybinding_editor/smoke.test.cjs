const assert = require('node:assert/strict');
const { spawn } = require('node:child_process');
const fs = require('node:fs/promises');
const http = require('node:http');
const os = require('node:os');
const path = require('node:path');
const { createServer } = require('node:net');

const root = path.resolve(__dirname, '../..');
const defaults = ['S', 'D', 'K', 'L', 'A', 'F', 'J', ';', 'Q', 'W', 'E', 'R', 'U', 'I', 'O', 'P', 'Z', 'X'];

function findPort() {
  return new Promise((resolve, reject) => {
    const server = createServer();
    server.once('error', reject);
    server.listen(0, '127.0.0.1', () => {
      const { port } = server.address();
      server.close(error => error ? reject(error) : resolve(port));
    });
  });
}

function request(port, method, requestPath, body) {
  return new Promise((resolve, reject) => {
    const payload = body === undefined ? undefined : Buffer.from(JSON.stringify(body));
    const requestOptions = {
      hostname: '127.0.0.1',
      port,
      method,
      path: requestPath,
      headers: payload ? { 'Content-Type': 'application/json', 'Content-Length': payload.length } : {},
    };
    const outgoing = http.request(requestOptions, response => {
      const chunks = [];
      response.on('data', chunk => chunks.push(chunk));
      response.on('end', () => {
        const text = Buffer.concat(chunks).toString('utf8');
        let json;
        try {
          json = JSON.parse(text);
        } catch {}
        resolve({ status: response.statusCode, text, json });
      });
    });
    outgoing.once('error', reject);
    if (payload) outgoing.write(payload);
    outgoing.end();
  });
}

async function waitForServer(port, child) {
  let lastError;
  for (let attempt = 0; attempt < 40; attempt++) {
    if (child.exitCode !== null) throw new Error(`播放器提前退出，退出码 ${child.exitCode}`);
    try {
      return await request(port, 'GET', '/api/settings');
    } catch (error) {
      lastError = error;
      await new Promise(resolve => setTimeout(resolve, 100));
    }
  }
  throw new Error(`等待练习播放器启动超时（端口 ${port}）：${lastError?.message || '未知错误'}`);
}

function stopServer(child) {
  if (!child || child.exitCode !== null) return Promise.resolve();
  return new Promise(resolve => {
    child.once('exit', resolve);
    child.kill('SIGTERM');
    const forceStop = setTimeout(() => {
      if (child.exitCode === null) child.kill('SIGKILL');
    }, 2000);
    forceStop.unref();
  });
}

async function run() {
  const tempDir = await fs.mkdtemp(path.join(os.tmpdir(), 'maniaforge-keybindings-'));
  const settingsPath = path.join(tempDir, 'settings.json');
  let port;
  let child;

  const startServer = async () => {
    port = await findPort();
    child = spawn('python3', ['tools/ghost_race/serve.py', '--port', String(port)], {
      cwd: root,
      env: { ...process.env, MANIAFORGE_SETTINGS_PATH: settingsPath },
      stdio: 'ignore',
    });
    const response = await waitForServer(port, child);
    assert.equal(response.status, 200);
  };

  try {
    await startServer();

    const editorPage = await request(port, 'GET', '/keybinding-editor/');
    assert.equal(editorPage.status, 200, '播放器 serves the keybinding editor entry point');
    const editorScript = await request(port, 'GET', '/keybinding-editor/app.js');
    assert.equal(editorScript.status, 200);
    assert.match(editorScript.text, /function startTrial\(/, 'editor script is served instead of the HTML fallback');
    const editorStyles = await request(port, 'GET', '/keybinding-editor/styles.css');
    assert.equal(editorStyles.status, 200);
    assert.match(editorStyles.text, /\.lane-row/, 'editor styles are served by the player');

    const initialSettings = await request(port, 'GET', '/api/settings');
    assert.deepEqual(initialSettings.json.keybindings, defaults, 'settings without a saved layout use the original defaults');

    const offsetSave = await request(port, 'POST', '/api/save', { timing_offset_ms: 42 });
    assert.equal(offsetSave.status, 200);
    const layout = ['A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I', 'J', 'K', 'L', 'M', 'N', 'O', 'P', 'Q', 'R'];
    const layoutSave = await request(port, 'POST', '/api/save', { keybindings: layout });
    assert.equal(layoutSave.status, 200, layoutSave.text);
    assert.deepEqual(layoutSave.json.keybindings, layout, 'saved layout is returned by the settings API');
    assert.equal(layoutSave.json.timing_offset_ms, 42, 'saving keybindings preserves the input offset');

    const duplicateLayout = [...layout];
    duplicateLayout[1] = duplicateLayout[0];
    assert.equal((await request(port, 'POST', '/api/save', { keybindings: duplicateLayout })).status, 400, 'duplicate keys are rejected');
    assert.equal((await request(port, 'POST', '/api/save', { keybindings: layout.slice(0, -1) })).status, 400, 'layouts must include all supported lanes');

    await stopServer(child);
    child = undefined;
    await startServer();
    const afterRestart = await request(port, 'GET', '/api/settings');
    assert.deepEqual(afterRestart.json.keybindings, layout, 'saved layout survives a player restart');
    assert.equal(afterRestart.json.timing_offset_ms, 42);
    console.log('keybinding editor smoke: defaults, conflict validation, save, restart persistence');
  } finally {
    await stopServer(child);
    await fs.rm(tempDir, { recursive: true, force: true });
  }
}

run().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
