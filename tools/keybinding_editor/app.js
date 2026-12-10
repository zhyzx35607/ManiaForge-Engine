"use strict";

const DEFAULT_KEYBINDINGS = ["S", "D", "K", "L", "A", "F", "J", ";", "Q", "W", "E", "R", "U", "I", "O", "P", "Z", "X"];
const ALLOWED_KEYS = new Set("ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789;,./[]-='`".split(""));
const laneList = document.getElementById("lane-list");
const conflicts = document.getElementById("conflicts");
const saveState = document.getElementById("save-state");
const saveButton = document.getElementById("save-layout");
const restoreButton = document.getElementById("restore-defaults");
const startTrialButton = document.getElementById("start-trial");
const stopTrialButton = document.getElementById("stop-trial");
const trialCountdown = document.getElementById("trial-countdown");
const trialStatus = document.getElementById("trial-status");
const trialFeedback = document.getElementById("trial-feedback");

let keybindings = [...DEFAULT_KEYBINDINGS];
let savedKeybindings = [...DEFAULT_KEYBINDINGS];
let captureLane = null;
let trialEndsAt = 0;
let trialTimer = null;
let audioContext = null;
let pulseTimers = new Map();

function normalizeKey(key) {
  if (typeof key !== "string" || key.length !== 1) return null;
  const normalized = key.toUpperCase();
  return ALLOWED_KEYS.has(normalized) ? normalized : null;
}

function getConflicts() {
  const lanesByKey = new Map();
  keybindings.forEach((key, index) => {
    const lanes = lanesByKey.get(key) || [];
    lanes.push(index + 1);
    lanesByKey.set(key, lanes);
  });
  return [...lanesByKey.entries()].filter(([, lanes]) => lanes.length > 1);
}

function render() {
  const conflictedKeys = new Set(getConflicts().map(([key]) => key));
  laneList.innerHTML = keybindings.map((key, index) => `
    <div class="lane-row${captureLane === index ? " is-capturing" : ""}${conflictedKeys.has(key) ? " has-conflict" : ""}" data-lane="${index}">
      <span class="lane-name">轨道 ${index + 1}</span>
      <kbd>${key}</kbd>
      <button type="button" data-capture="${index}" aria-label="为轨道 ${index + 1} 重新绑定按键">${captureLane === index ? "请按键…" : "重新绑定"}</button>
    </div>`).join("");

  trialFeedback.innerHTML = keybindings.map((key, index) => `
    <div class="trial-lane" data-trial-lane="${index}">
      <span>轨道 ${index + 1}</span><kbd>${key}</kbd>
    </div>`).join("");

  const currentConflicts = getConflicts();
  conflicts.hidden = currentConflicts.length === 0;
  conflicts.innerHTML = currentConflicts.length
    ? `<p>按键冲突：${currentConflicts.map(([key, lanes]) => `“${key}”同时分配给轨道 ${lanes.join("、")}`).join("；")}。请为每条轨道选择不同的按键。</p>`
    : "";

  const hasChanges = keybindings.some((key, index) => key !== savedKeybindings[index]);
  saveButton.disabled = !hasChanges || currentConflicts.length > 0 || trialTimer !== null;
  startTrialButton.disabled = currentConflicts.length > 0 || trialTimer !== null;
  restoreButton.disabled = keybindings.every((key, index) => key === DEFAULT_KEYBINDINGS[index]);
  trialFeedback.querySelectorAll(".trial-lane").forEach((lane, index) => {
    lane.classList.toggle("is-active", pulseTimers.has(index));
  });
}

function setSaveState(message, state = "") {
  saveState.textContent = message;
  saveState.dataset.state = state;
}

function setTrialStatus(message) {
  trialStatus.textContent = message;
}

async function requestSettings(path, body) {
  const response = await fetch(path, {
    method: body === undefined ? "GET" : "POST",
    headers: body === undefined ? {} : { "Content-Type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
    cache: "no-store",
  });
  const value = await response.json();
  if (!response.ok) throw new Error(value.error || "设置请求失败");
  return value;
}

function readKeybindings(value) {
  if (!Array.isArray(value) || value.length !== DEFAULT_KEYBINDINGS.length) return [...DEFAULT_KEYBINDINGS];
  const normalized = value.map(normalizeKey);
  return normalized.every(Boolean) ? normalized : [...DEFAULT_KEYBINDINGS];
}

async function loadSettings() {
  try {
    const preferences = await requestSettings("/api/settings");
    keybindings = readKeybindings(preferences.keybindings);
    savedKeybindings = [...keybindings];
    setSaveState("已读取玩家设置", "saved");
    render();
    setTrialStatus(getConflicts().length ? "请先解决按键冲突，再试听。" : "可修改布局后保存，也可直接试听当前布局。");
  } catch (error) {
    setSaveState(`读取失败：${error.message}`, "error");
    render();
    setTrialStatus("无法连接本机玩家设置服务。");
  }
}

function stopTrial(message = "试听已结束。") {
  if (trialTimer !== null) {
    clearInterval(trialTimer);
    trialTimer = null;
  }
  trialEndsAt = 0;
  trialCountdown.textContent = "10 秒";
  startTrialButton.disabled = getConflicts().length > 0;
  stopTrialButton.disabled = true;
  setTrialStatus(message);
  render();
}

async function startTrial() {
  if (getConflicts().length) return;
  if (typeof AudioContext !== "undefined") {
    audioContext ||= new AudioContext();
    if (audioContext.state === "suspended") await audioContext.resume();
  }
  trialEndsAt = Date.now() + 10_000;
  trialTimer = setInterval(() => {
    const secondsLeft = Math.max(0, Math.ceil((trialEndsAt - Date.now()) / 1000));
    trialCountdown.textContent = `${secondsLeft} 秒`;
    if (secondsLeft === 0) stopTrial("试听结束。按当前布局的键可以再次试听。");
  }, 100);
  startTrialButton.disabled = true;
  stopTrialButton.disabled = false;
  setTrialStatus("试听中：按键会点亮对应轨道并发出短音。保存后即可在游玩中使用。");
  render();
}

function playTone(laneIndex) {
  if (!audioContext) return;
  const oscillator = audioContext.createOscillator();
  const gain = audioContext.createGain();
  const now = audioContext.currentTime;
  oscillator.type = "sine";
  oscillator.frequency.setValueAtTime(300 + laneIndex * 42, now);
  gain.gain.setValueAtTime(0.0001, now);
  gain.gain.exponentialRampToValueAtTime(0.06, now + 0.008);
  gain.gain.exponentialRampToValueAtTime(0.0001, now + 0.095);
  oscillator.connect(gain);
  gain.connect(audioContext.destination);
  oscillator.start(now);
  oscillator.stop(now + 0.1);
}

function pulseLane(index) {
  pulseTimers.set(index, true);
  const previousTimer = pulseTimers.get(`timer-${index}`);
  if (previousTimer) clearTimeout(previousTimer);
  const timer = setTimeout(() => {
    pulseTimers.delete(index);
    pulseTimers.delete(`timer-${index}`);
    render();
  }, 140);
  pulseTimers.set(`timer-${index}`, timer);
  render();
  playTone(index);
}

laneList.addEventListener("click", (event) => {
  const button = event.target.closest("button[data-capture]");
  if (!button) return;
  if (trialTimer !== null) stopTrial("试听已结束，可以开始重新绑定。");
  captureLane = Number(button.dataset.capture);
  setSaveState(`正在为轨道 ${captureLane + 1} 等待按键`, "");
  render();
  laneList.querySelector(`[data-capture="${captureLane}"]`)?.focus();
});

document.addEventListener("keydown", (event) => {
  if (captureLane !== null) {
    event.preventDefault();
    const key = normalizeKey(event.key);
    if (!key) {
      setSaveState("请按字母、数字或未按 Shift 的标点键", "error");
      return;
    }
    keybindings[captureLane] = key;
    captureLane = null;
    setSaveState("布局已修改，保存后生效", "");
    render();
    return;
  }
  if (trialTimer === null || event.repeat) return;
  const key = normalizeKey(event.key);
  const laneIndex = keybindings.indexOf(key);
  if (laneIndex >= 0) {
    event.preventDefault();
    pulseLane(laneIndex);
  }
});

document.addEventListener("keyup", (event) => {
  if (trialTimer === null) return;
  const key = normalizeKey(event.key);
  if (keybindings.includes(key)) event.preventDefault();
});

saveButton.addEventListener("click", async () => {
  saveButton.disabled = true;
  setSaveState("正在保存…", "");
  try {
    const preferences = await requestSettings("/api/save", { keybindings });
    keybindings = readKeybindings(preferences.keybindings);
    savedKeybindings = [...keybindings];
    setSaveState("布局已保存，并用于后续游玩", "saved");
    setTrialStatus("布局已保存，可以开始 10 秒试听。");
    render();
  } catch (error) {
    setSaveState(`保存失败：${error.message}`, "error");
    render();
  }
});

restoreButton.addEventListener("click", async () => {
  if (trialTimer !== null) stopTrial("试听已结束。");
  captureLane = null;
  keybindings = [...DEFAULT_KEYBINDINGS];
  render();
  saveButton.click();
});

startTrialButton.addEventListener("click", () => {
  startTrial().catch((error) => setTrialStatus(`无法开始试听：${error.message}`));
});
stopTrialButton.addEventListener("click", () => stopTrial("试听已结束。按当前布局的键可以再次试听。"));

render();
loadSettings();
