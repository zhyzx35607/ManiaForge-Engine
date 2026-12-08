const assert = require('node:assert/strict');
const { groupRecords } = require('../app.js');

const chart = { title: 'Sample', difficulty: 'Easy', keys: 4 };
const record = (practice, rate) => ({
  chart_id: 'shared-chart', chart, practice, rate, score_mode: 'maniaforge-practice-v1',
  score: 500, accuracy: 0.9, combo: 8, played_at: '2026-01-01T00:00:00Z'
});

const groups = groupRecords([
  record(false, 1),
  record(true, 1),
  record(true, 0.75)
]);

assert.equal(groups.length, 3, '成绩类型和速度分别分组');
assert.equal(groups.filter(group => group.latest.practice).length, 2, '练习成绩保留练习标记');
assert.equal(groups.find(group => !group.latest.practice).latest.rate, 1, '普通成绩单独保留原速分组');
