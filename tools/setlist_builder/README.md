# 本地练习歌单编排器

这个独立工具可以浏览本地谱面、按顺序编排练习曲目、为每首曲目设置游玩速度，并在 ManiaForge Ghost Race 练习播放器中连续游玩。它与曲库里的收藏歌单分别保存数据。

## 启动

在仓库根目录运行：

```sh
python3 tools/setlist_builder/serve.py
```

打开 <http://127.0.0.1:8767/>。页面默认加载内置示例歌单“Phrase Practice Warm-up”，曲库浏览器默认打开 `tools/difficulty_arranger/fixtures`。浏览其他目录时，在路径框输入本机上的文件夹路径并点击 `Open folder`。

## 编排与游玩

在浏览器中搜索谱面，点击谱面旁的 `Add` 加入歌单；可用上下箭头调整顺序，设定每首谱面的练习速度（0.50×–2.00×），也可移除曲目。填写歌单名称并点击 `Save session` 后，可从已保存歌单中重新载入。

点击 `Play setlist` 会在页面内打开 Ghost Race。完成当前谱面后，播放器会自动加载下一首，并显示当前进度。工具可浏览 `.osu`、`.sm` 和受支持的谱面 `.json` 文件，但目前只有 osu!mania `.osu` 谱面能加入和游玩；其他格式会显示为不可用。缺失文件会在载入后标记，并阻止启动；恢复该文件或将其从歌单移除后即可继续。

歌单仅保存谱面路径、谱面信息和练习速度，不会复制或移动谱面、音频文件。默认把歌单与练习记录保存在 `tools/setlist_builder/setlists/`。使用 `--data-dir PATH` 可改用其他本地保存目录：

```sh
python3 tools/setlist_builder/serve.py --data-dir /tmp/maniaforge-practice
```

## 内置示例

“Phrase Practice Warm-up”包含仓库自制的短语练习谱面，可用于体验排序、速度设置与连续游玩。示例歌曲和音频位于 `tools/difficulty_arranger/fixtures/`。
