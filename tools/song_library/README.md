# 本地曲库与歌单

曲库会扫描本机目录中的 osu!mania `.osu`、StepMania `.sm` 和 ManiaForge 规范谱面 `.json`，按歌曲归组显示难度，支持即时搜索、osu!mania OD 范围、键数和收藏筛选，并显示命中歌曲数和谱面数。搜索会匹配谱面中的曲名、艺术家、谱师与难度名称。OD 范围为 0–10，只筛选带有 `OverallDifficulty` 元数据的 osu!mania 谱面。添加文件夹后可重新扫描；从曲库移除文件夹只会移除目录记录，不会删除谱面或音频。

## 启动

在仓库根目录的两个终端中分别运行：

```sh
python3 tools/ghost_race/serve.py
```

```sh
python3 tools/song_library/serve.py
```

打开 <http://127.0.0.1:8768/>。首次启动且曲库配置文件尚不存在时，曲库会自动索引 `tools/song_library/fixtures` 中的 Loop Study 与 Paper Satellites。添加自己的目录后，曲库会保存目录列表；可在“曲库目录”中继续添加或移除目录。选择具体谱面难度后可从曲库启动 Ghost Race；播放器默认地址为 <http://127.0.0.1:8765/>。如果播放器在其他地址运行，可用 `--player-url URL` 指定地址。`.osu` 谱面可直接游玩；`.sm` 和规范 JSON 会在启动时转换为 `.osu`。音频使用导入文件夹中的原始文件。

## 搜索和筛选歌曲

- 在搜索框输入曲名、艺术家、谱师或难度名称，列表会随输入即时更新。
- 设置 osu!mania OD 下限和上限（0–10），可缩小到想玩的难度范围。只有带有 `OverallDifficulty` 元数据的 osu!mania 谱面会参与该范围筛选。键数筛选可只显示指定轨道数的谱面；收藏筛选仍可与搜索和其他条件组合使用。
- 命中歌曲数和谱面数会随条件变化。点“清空筛选”可清除搜索词和筛选条件，恢复曲库列表。
- 筛选不会改变歌曲卡片中的谱面选择方式。展开目标歌曲后选择具体难度，详情面板会显示所选谱面并提供启动入口。

例如，在首次启动索引的示例曲库中搜索 `Paper Satellites`，设置 OD 范围 `3–6`、键数 `4`，会命中 `Daybreak`（OD 3）和 `Afterglow`（OD 6）两张谱面；范围端点包含在内。选择其中一个难度即可启动游玩。

## 收藏和编排歌单

- 点歌曲旁的收藏按钮即可收藏或取消收藏；打开收藏筛选后，列表只显示已收藏歌曲。
- 新建歌单并选择名称。重命名不会改变歌单中的曲目。
- 选中歌曲的一个具体难度后，将该难度加入歌单。歌单逐项保存歌曲和谱面，不会因曲库里切换难度而改变。
- 在歌单管理区调整条目顺序或移除条目。启动前会检查本地谱面和音频；缺失项会列出歌曲和难度，确认移除后再启动。曲库不会用其他曲目替代缺失项。
- 从结算页可继续下一首或退出歌单。自动续玩默认关闭；开启后会在结算页短暂倒计时，倒计时期间可取消。

收藏、歌单和自动继续设置保存在本机。默认数据文件位于 `$XDG_DATA_HOME/maniaforge/playlists.json`；未设置 `XDG_DATA_HOME` 时使用 `~/.local/share/maniaforge/playlists.json`。可通过 `MANIAFORGE_PLAYLISTS_FILE` 指定其他文件。曲库目录记录单独保存在 ManiaForge 本地数据目录中，也可用 `MANIAFORGE_SONG_LIBRARY_FILE` 指定文件。

## 导入和显示同步歌词

先在曲库添加歌曲目录并选中歌曲，再于详情中的“同步歌词（LRC）”区域选择 `.lrc` 文件。预览后点“导入并保存”。游玩时勾选“显示歌词”，播放器会显示当前句和下一句。暂停后可调整歌词提前或延后的毫秒数并保存。再次打开歌曲时会恢复歌词和偏移；点“移除歌词”可清除该歌曲的歌词设置。

原创演示曲“窗沿的晨光”位于 `tools/lrc_lyrics/fixtures`，其中包含谱面、音频和 LRC 文件，许可见该目录的[素材说明](../lrc_lyrics/fixtures/LICENSE.txt)。

## 原创示例素材与手动冒烟

使用 Loop Study（`Four Lanes`）和 Paper Satellites（`Daybreak`）作为两首短曲。两首均位于首次启动会扫描的 `tools/song_library/fixtures`，且为原创 CC0 素材，许可分别见 [Loop Study 素材说明](fixtures/loop-study/LICENSE.txt) 和 [Paper Satellites 素材说明](fixtures/paper-satellites/LICENSE.txt)。下面的步骤会将素材复制到临时目录，并使用独立的曲库与歌单数据文件。

1. 在仓库根目录创建临时目录，复制两首示例曲，并将曲库目录记录指向副本：

   ```sh
   SMOKE_ROOT=$(mktemp -d ./.tmp-playlist-smoke.XXXXXX)
   cp -R tools/song_library/fixtures/loop-study "$SMOKE_ROOT/loop-study"
   cp -R tools/song_library/fixtures/paper-satellites "$SMOKE_ROOT/paper-satellites"
   python3 - "$SMOKE_ROOT" <<'PY'
   import json
   import pathlib
   import sys

   root = pathlib.Path(sys.argv[1]).resolve()
   roots = [str(root / "loop-study"), str(root / "paper-satellites")]
   (root / "song-library.json").write_text(
       json.dumps({"version": 1, "roots": roots}, indent=2) + "\n",
       encoding="utf-8",
   )
   PY
   printf '冒烟数据目录：%s\n' "$SMOKE_ROOT"
   ```

2. 在第一个终端启动玩家。把步骤 1 输出的冒烟目录路径填到 `SMOKE_ROOT`，并在其他终端重复这项设置以使用同一个目录：

   ```sh
   SMOKE_ROOT='./.tmp-playlist-smoke.XXXXXX'  # 替换为步骤 1 输出的实际目录名
   export MANIAFORGE_PLAYLISTS_FILE="$SMOKE_ROOT/playlists.json"
   export MANIAFORGE_SONG_LIBRARY_FILE="$SMOKE_ROOT/song-library.json"
   python3 tools/ghost_race/serve.py
   ```

3. 在第二个终端设置相同的两个文件路径并启动曲库：

   ```sh
   SMOKE_ROOT='./.tmp-playlist-smoke.XXXXXX'  # 替换为步骤 1 输出的实际目录名
   export MANIAFORGE_PLAYLISTS_FILE="$SMOKE_ROOT/playlists.json"
   export MANIAFORGE_SONG_LIBRARY_FILE="$SMOKE_ROOT/song-library.json"
   python3 tools/song_library/serve.py
   ```

   打开 <http://127.0.0.1:8768/>，确认曲库中显示 Loop Study 和 Paper Satellites。

4. 在歌曲列表收藏 Loop Study 与 Paper Satellites。将“收藏”筛选设为“只看收藏”，确认列表只显示这两首，再切回“全部歌曲”。在歌单区创建歌单，输入新名称并点“创建”，然后重命名为 `我的短曲` 并点“重命名”。依次在歌曲列表选择 Loop Study 的 `Four Lanes`，点“将已选难度加入歌单”，再选择 Paper Satellites 的 `Daybreak` 并加入。点 Paper Satellites 项目的“上移”，确认列表顺序变为 Paper Satellites、Loop Study。

5. 验证资源丢失时不会静默换歌。保持两个服务运行，在第三个终端从仓库根目录执行：

   ```sh
   SMOKE_ROOT='./.tmp-playlist-smoke.XXXXXX'  # 替换为步骤 1 输出的实际目录名
   mv "$SMOKE_ROOT/paper-satellites/paper-satellites.wav" "$SMOKE_ROOT/paper-satellites/paper-satellites.wav.smoke-backup"
   ```

   回到曲库点“重新扫描目录”，确认歌单中 Paper Satellites 的 `Daybreak` 显示缺少音频、`按此顺序开始` 被禁用，并出现包含歌曲名与难度的启动前提示。点该提示中的“从歌单移除”，确认列表中只剩 Loop Study。恢复音频并重新扫描：

   ```sh
   mv "$SMOKE_ROOT/paper-satellites/paper-satellites.wav.smoke-backup" "$SMOKE_ROOT/paper-satellites/paper-satellites.wav"
   ```

   重新选择 Paper Satellites 的 `Daybreak` 并加入歌单，再次点“上移”，恢复前述顺序。

6. 点“按此顺序开始”。玩家会载入首曲并在资源、输入偏移准备就绪后自动进入 3 秒开局倒计时。倒计时期间核对谱面标题为 `Paper Satellites`、谱面详情难度为 `Daybreak`（4K），并确认音频播放器已载入这首歌的音频；这能验证实际载入的谱面和音频，而不是只看歌单标签。倒计时结束后按 `S`、`D`、`K`、`L` 对应的轨道键完成这首短曲。结算页确认显示 `歌单进度 1 / 2`、Paper Satellites / Daybreak，以及默认未勾选的自动续玩选项。等待超过 5 秒，确认仍停在当前结算页；点“播放下一首”，核对玩家自动载入并开始 Loop Study / Four Lanes，完成短曲并确认显示 `歌单进度 2 / 2`。在末曲结算页点“退出歌单”，确认返回曲库。

7. 回到曲库重启歌单（首曲同样会自动进入 3 秒开局倒计时），完成第一首后在结算页勾选“完成后 5 秒倒计时自动续玩”。确认出现 5 秒倒计时，点“取消倒计时”，确认停留在结算页，再点“播放下一首”完成第二首。再次启动歌单并完成第一首，等待结算倒计时结束，确认玩家自动载入并开始歌单第二首。重启曲库和玩家服务后确认收藏、歌单名、曲目顺序、具体难度和自动续玩开关仍然保存。

8. 退出测试后停止两个服务，并删除本次建立的临时目录：

   ```sh
   SMOKE_ROOT='./.tmp-playlist-smoke.XXXXXX'  # 替换为步骤 1 输出的实际目录名
   rm -r "$SMOKE_ROOT"
   ```

   以上步骤也可在本地浏览器和键盘上手动体验。安装 Playwright 与 Chromium 后，运行以下命令执行隔离环境中的真实浏览器冒烟：

   ```sh
   python3 tools/song_library/smoke.py
   ```

   冒烟会验证收藏筛选、歌单创建和排序、缺失音频移除、实际载入并完成两首短曲、结算进度、手动下一首与退出、默认关闭自动续玩、取消倒计时及倒计时续播，并重启服务确认收藏、歌单顺序和续玩设置已恢复。首次运行前的 Playwright 与 Chromium 安装步骤见仓库根目录 README。

   单独验证搜索、组合筛选、清空筛选和启动游玩时，可运行精简的真实曲库冒烟：

   ```sh
   python3 tools/song_library/smoke_search.py
   ```

   该检查使用仓库中的 Loop Study 和 Paper Satellites 示例曲库，搜索 Paper Satellites 后组合 OD `3–6` 与 `4` 键筛选，核对 Daybreak 和 Afterglow 两张谱面；清空条件后选择 Daybreak 并在 Ghost Race 中启动。

曲库不会复制已导入的谱面或音频，只在本地读取文件进行索引、预览和启动。仅导入你有权使用的曲谱与音乐；仓库示例之外的素材仍由使用者负责确认许可。

CLI 可使用与界面相同的索引器添加和重新扫描目录：

```sh
python3 -m tools.song_library.cli scan tools/song_library/fixtures/paper-satellites --store /tmp/paper-satellites-library.json
python3 -m tools.song_library.cli scan --rescan --store /tmp/paper-satellites-library.json --json
```

添加一个或多个路径会保存目录并扫描全部已保存目录；`scan --rescan` 只重新扫描已保存目录。`--store PATH` 覆盖设置文件位置，`--json` 输出 JSON 格式的谱面记录。
