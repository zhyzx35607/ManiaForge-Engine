# 本地曲库与歌单

曲库会扫描本机目录中的 osu!mania `.osu`、StepMania `.sm` 和 ManiaForge 规范谱面 `.json`，按歌曲归组显示难度，支持搜索、键数筛选、收藏筛选和查看音频是否可用。添加文件夹后可重新扫描；从曲库移除文件夹只会移除目录记录，不会删除谱面或音频。

## 启动

在仓库根目录的两个终端中分别运行：

```sh
python3 tools/ghost_race/serve.py
```

```sh
python3 tools/song_library/serve.py
```

打开 <http://127.0.0.1:8768/>。首次启动且曲库配置文件尚不存在时，曲库会自动索引 `tools/song_library/fixtures` 中的 Loop Study 与 Paper Satellites。添加自己的目录后，曲库会保存目录列表；可在“曲库目录”中继续添加或移除目录。选择具体谱面难度后可从曲库启动 Ghost Race；播放器默认地址为 <http://127.0.0.1:8765/>。如果播放器在其他地址运行，可用 `--player-url URL` 指定地址。`.osu` 谱面可直接游玩；`.sm` 和规范 JSON 会在启动时转换为 `.osu`。音频使用导入文件夹中的原始文件。

## 收藏和编排歌单

- 点歌曲旁的收藏按钮即可收藏或取消收藏；打开收藏筛选后，列表只显示已收藏歌曲。
- 新建歌单并选择名称。重命名不会改变歌单中的曲目。
- 选中歌曲的一个具体难度后，将该难度加入歌单。歌单逐项保存歌曲和谱面，不会因曲库里切换难度而改变。
- 在歌单管理区调整条目顺序或移除条目。启动前会检查本地谱面和音频；缺失项会列出歌曲和难度，确认移除后再启动。曲库不会用其他曲目替代缺失项。
- 从结算页可继续下一首或退出歌单。自动续玩默认关闭；开启后会在结算页短暂倒计时，倒计时期间可取消。

收藏、歌单和自动继续设置保存在本机。默认数据文件位于 `$XDG_DATA_HOME/maniaforge/playlists.json`；未设置 `XDG_DATA_HOME` 时使用 `~/.local/share/maniaforge/playlists.json`。可通过 `MANIAFORGE_PLAYLISTS_FILE` 指定其他文件。曲库目录记录单独保存在 ManiaForge 本地数据目录中，也可用 `MANIAFORGE_SONG_LIBRARY_FILE` 指定文件。

## 导入 LRC、预览与定位

在曲库添加歌曲所在目录并选中歌曲，在详情中的“同步歌词（LRC）”区域选择 `.lrc` 文件。预览时间标签和歌词后点“导入并保存”。再次选择歌曲时会读取已保存的歌词；点“移除歌词”可删除该歌曲的歌词设置。游玩时从 Ghost Race 打开此曲并勾选“显示歌词”，画面会显示当前句和下一句。按暂停键后可在暂停菜单中用毫秒数调节“歌词提前 / 延后”，点“保存偏移”后再打开曲目仍会保留设置。偏移保存在本机歌曲设置中。

原创演示曲“窗沿的晨光”位于 `tools/lrc_lyrics/fixtures`，包括 `skyline-demo.osu`、`skyline-demo.wav` 和 `skyline-demo.lrc`，许可见该目录的 [素材说明](../lrc_lyrics/fixtures/LICENSE.txt)。偏移为 0 时，在音频时间 00:02、00:06、00:12 可分别核对以下当前句和下一句。

| 音频时间 | 当前句 | 下一句 |
| --- | --- | --- |
| 00:02 | 晨光顺着窗沿醒来 | 指尖敲亮一颗节拍 |
| 00:06 | 指尖敲亮一颗节拍 | 晨光顺着窗沿醒来 |
| 00:12 | 星光沿着掌心盛开 | 我们向着天边继续走 |

2026-12-09，独立工作者 `/root/timing_demo` 用 `tools/lrc_lyrics/fixtures/skyline-demo.lrc` 运行解析器时间定位演示。结果与上表的三个时间点一致，并用偏移边界演示歌曲级修正方向：

| 音频时间 | 偏移 | 当前句 | 下一句 |
| ---: | ---: | --- | --- |
| 2000 ms | 0 ms | 晨光顺着窗沿醒来 | 指尖敲亮一颗节拍 |
| 6000 ms | 0 ms | 指尖敲亮一颗节拍 | 晨光顺着窗沿醒来 |
| 12000 ms | 0 ms | 星光沿着掌心盛开 | 我们向着天边继续走 |
| 4300 ms | 0 ms | 指尖敲亮一颗节拍 | 晨光顺着窗沿醒来 |
| 4300 ms | +500 ms | 晨光顺着窗沿醒来 | 指尖敲亮一颗节拍 |
| 3800 ms | 0 ms | 晨光顺着窗沿醒来 | 指尖敲亮一颗节拍 |
| 3800 ms | −500 ms | 指尖敲亮一颗节拍 | 晨光顺着窗沿醒来 |

这是解析器演示，覆盖 LRC 文本、音频时间和偏移到当前句/下一句的计算，不代表浏览器播放或真实游戏验收。

在仓库根目录可用以下命令复现七组定位输入：

```sh
python3 - <<'PY'
from pathlib import Path
from tools.lrc_lyrics.parser import current_lyrics, parse_lrc

lines = parse_lrc(
    Path("tools/lrc_lyrics/fixtures/skyline-demo.lrc").read_text(encoding="utf-8")
)
for time_ms, offset_ms in (
    (2000, 0), (6000, 0), (12000, 0),
    (4300, 0), (4300, 500), (3800, 0), (3800, -500),
):
    pair = current_lyrics(lines, time_ms, offset_ms)
    print(time_ms, offset_ms, pair["current"]["text"], pair["next"]["text"], sep=" | ")
PY
```

2026-12-08 的本机 HTTP 操作记录使用临时数据文件并在结束后清理。服务索引 `tools/lrc_lyrics/fixtures` 后找到“窗沿的晨光”，从配套 LRC 文件读取文本并经 `POST /api/lyrics` 导入，随后 `GET /api/lyrics?song_id=…` 读回歌词与 `offset_ms: 0`。经 `POST /api/lyrics` 保存 `offset_ms: 500` 后重新读取仍为 `500`，音频时间 00:04.2 时当前句为“晨光顺着窗沿醒来”。最后经 `DELETE /api/lyrics` 移除歌词，再次 GET 返回 `lyrics: null`。

2026-12-09 的曲库浏览器操作使用临时设置文件并在结束后清理。选择“窗沿的晨光”和“四键轻松版”，载入 `skyline-demo.lrc` 后确认预览包含 5 句，点击“导入并保存”；输入 `−120 ms` 并保存，刷新后重新选中该歌曲，确认歌词与偏移仍已保存。移除歌词并再次刷新后，状态显示“未导入”，移除按钮隐藏，偏移控件禁用，谱面启动按钮仍可用。

## 原创示例素材与手动冒烟

使用 Loop Study（`Four Lanes`）和 Paper Satellites（`Daybreak`）作为两首短曲。两首均位于首次启动会扫描的 `tools/song_library/fixtures`，且为原创 CC0 素材，许可分别见 [Loop Study 素材说明](fixtures/loop-study/LICENSE.txt) 和 [Paper Satellites 素材说明](fixtures/paper-satellites/LICENSE.txt)。下面的步骤会将素材复制到临时目录，并使用独立的曲库与歌单数据文件。

1. 在仓库根目录创建临时目录，复制两首示例曲，并将曲库目录记录指向副本：

   ```sh
   SMOKE_ROOT=$(mktemp -d)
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
   SMOKE_ROOT='/tmp/tmp.example'
   export MANIAFORGE_PLAYLISTS_FILE="$SMOKE_ROOT/playlists.json"
   export MANIAFORGE_SONG_LIBRARY_FILE="$SMOKE_ROOT/song-library.json"
   python3 tools/ghost_race/serve.py
   ```

3. 在第二个终端设置相同的两个文件路径并启动曲库：

   ```sh
   SMOKE_ROOT='/tmp/tmp.example'
   export MANIAFORGE_PLAYLISTS_FILE="$SMOKE_ROOT/playlists.json"
   export MANIAFORGE_SONG_LIBRARY_FILE="$SMOKE_ROOT/song-library.json"
   python3 tools/song_library/serve.py
   ```

   打开 <http://127.0.0.1:8768/>，确认曲库中显示 Loop Study 和 Paper Satellites。

4. 在歌曲列表收藏 Loop Study 与 Paper Satellites。将“收藏”筛选设为“只看收藏”，确认列表只显示这两首，再切回“全部歌曲”。在歌单区创建歌单，输入新名称并点“创建”，然后重命名为 `我的短曲` 并点“重命名”。依次在歌曲列表选择 Loop Study 的 `Four Lanes`，点“将已选难度加入歌单”，再选择 Paper Satellites 的 `Daybreak` 并加入。点 Paper Satellites 项目的“上移”，确认列表顺序变为 Paper Satellites、Loop Study。

5. 验证资源丢失时不会静默换歌。保持两个服务运行，在第三个终端从仓库根目录执行：

   ```sh
   SMOKE_ROOT='/tmp/tmp.example'
   mv "$SMOKE_ROOT/paper-satellites/paper-satellites.wav" "$SMOKE_ROOT/paper-satellites/paper-satellites.wav.smoke-backup"
   ```

   回到曲库点“重新扫描目录”，确认歌单中 Paper Satellites 的 `Daybreak` 显示缺少音频、`按此顺序开始` 被禁用，并出现包含歌曲名与难度的启动前提示。点该提示中的“从歌单移除”，确认列表中只剩 Loop Study。恢复音频并重新扫描：

   ```sh
   mv "$SMOKE_ROOT/paper-satellites/paper-satellites.wav.smoke-backup" "$SMOKE_ROOT/paper-satellites/paper-satellites.wav"
   ```

   重新选择 Paper Satellites 的 `Daybreak` 并加入歌单，再次点“上移”，恢复前述顺序。

6. 点“按此顺序开始”。玩家载入 Paper Satellites 后，按 `S`、`D`、`K`、`L` 对应的轨道键完成这首短曲。结算页确认显示 `歌单进度 1 / 2`、当前歌曲信息，以及默认未勾选的自动续玩选项。等待超过 5 秒，确认仍停在当前结算页；点“播放下一首”，完成 Loop Study 并确认显示 `歌单进度 2 / 2`。在末曲结算页点“退出歌单”，确认玩家留在结算页且不会再自动切换曲目。

7. 回到曲库重启歌单，完成第一首后在结算页勾选“完成后 5 秒倒计时自动续玩”。确认出现 5 秒倒计时，点“取消倒计时”，确认停留在结算页，再点“播放下一首”完成第二首。再次启动歌单并完成第一首，等待倒计时结束，确认玩家自动载入并开始歌单第二首。重启曲库和玩家服务后确认收藏、歌单名、曲目顺序、具体难度和自动续玩开关仍然保存。

8. 退出测试后停止两个服务，并删除本次建立的临时目录：

   ```sh
   SMOKE_ROOT='/tmp/tmp.example'
   rm -r "$SMOKE_ROOT"
   ```

   以上步骤是本地浏览器与键盘的手动端到端冒烟。当前 GitHub Actions 工作流会运行曲库单元/API 测试和 Ghost Race 代码级 smoke，但未接入曲库至玩家的浏览器实玩流程。该 E2E 项目并非 CI 跳过，而是尚未加入工作流，因此没有对应的 skip 原因或跳过记录。

曲库不会复制已导入的谱面或音频，只在本地读取文件进行索引、预览和启动。仅导入你有权使用的曲谱与音乐；仓库示例之外的素材仍由使用者负责确认许可。

CLI 可使用与界面相同的索引器添加和重新扫描目录：

```sh
python3 -m tools.song_library.cli scan tools/song_library/fixtures/paper-satellites --store /tmp/paper-satellites-library.json
python3 -m tools.song_library.cli scan --rescan --store /tmp/paper-satellites-library.json --json
```

添加一个或多个路径会保存目录并扫描全部已保存目录；`scan --rescan` 只重新扫描已保存目录。`--store PATH` 覆盖设置文件位置，`--json` 输出 JSON 格式的谱面记录。
