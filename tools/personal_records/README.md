# 个人记录

个人记录页按谱面查看本地成绩、速度和准确率变化。练习成绩会标记为“练习成绩”，并按练习类型、速度和判定方式分组，不会与正常成绩合并统计。较旧的 Ghost Race 成绩会依据本地判定方式识别为练习成绩，明确标记为正常成绩的记录则继续保留为正常成绩。

## 启动

在仓库根目录运行：

```sh
python3 tools/personal_records/serve.py
```

打开 <http://127.0.0.1:8766/>。启动 [Ghost Race 练习播放器](../ghost_race/README.md) 并完成一局后，成绩会自动写入本机记录。也可以从 JSON 文件导入成绩，并导出独立 HTML 成绩卡。

验证记录兼容和分组：

```sh
python3 -m unittest tools.personal_records.test_store
node tools/personal_records/tests/grouping.test.cjs
```

记录保存在 `$XDG_DATA_HOME/maniaforge/personal-records.json`，默认位置通常是 `~/.local/share/maniaforge/personal-records.json`。设置 `MANIAFORGE_RECORDS_FILE` 可以指定其他路径。

仓库内原创的“晚风花园”热身谱面以 CC0 1.0 发布。此工具不需要账号，不提供线上排行榜，也不会下载谱面。
