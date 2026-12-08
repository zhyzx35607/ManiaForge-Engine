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

打开 <http://127.0.0.1:8768/>。选择具体谱面难度后可从曲库启动 Ghost Race；播放器默认地址为 <http://127.0.0.1:8765/>。如果播放器在其他地址运行，可用 `--player-url URL` 指定地址。`.osu` 谱面可直接游玩；`.sm` 和规范 JSON 会在启动时转换为 `.osu`。音频使用导入文件夹中的原始文件。

## 收藏和编排歌单

- 点歌曲旁的收藏按钮即可收藏或取消收藏；打开收藏筛选后，列表只显示已收藏歌曲。
- 新建歌单并选择名称。重命名不会改变歌单中的曲目。
- 选中歌曲的一个具体难度后，将该难度加入歌单。歌单逐项保存歌曲和谱面，不会因曲库里切换难度而改变。
- 在歌单管理区调整条目顺序或移除条目。启动前会检查本地谱面和音频；缺失项会列出歌曲和难度，确认移除后再启动。曲库不会用其他曲目替代缺失项。
- 从结算页可继续下一首或退出歌单。自动继续默认关闭；开启后会在结算页短暂倒计时，倒计时期间可取消。

收藏、歌单和自动继续设置保存在本机。默认数据文件位于 `$XDG_DATA_HOME/maniaforge/playlists.json`；未设置 `XDG_DATA_HOME` 时使用 `~/.local/share/maniaforge/playlists.json`。可通过 `MANIAFORGE_PLAYLISTS_FILE` 指定其他文件。曲库目录记录单独保存在 ManiaForge 本地数据目录中，也可用 `MANIAFORGE_SONG_LIBRARY_FILE` 指定文件。

## 原创示例素材与手动冒烟

可导入 `tools/section_practice/fixtures` 中的 Loop Study（`Four Lanes`）和 `tools/song_library/fixtures/paper-satellites` 中的 Paper Satellites（`Daybreak`）。两首均为原创 CC0 素材，许可分别见 [Loop Study 素材说明](../section_practice/fixtures/LICENSE.txt) 和 [Paper Satellites 素材说明](fixtures/paper-satellites/LICENSE.txt)。

把这两个文件夹加入曲库并扫描后，收藏两首歌，创建歌单，把以上指定难度加入歌单并交换顺序。启动歌单，实际按键完成首曲；在结算页检查 `1/2` 进度并进入下一首，再完成游玩确认 `2/2`。开启自动继续后重玩并等待倒计时加载下一首，再测试倒计时取消；关闭该选项并在结算页等待，确认不会自动切歌。重启服务，确认收藏、歌单名称、曲目顺序、难度和自动继续设置恢复。

曲库不会复制已导入的谱面或音频，只在本地读取文件进行索引、预览和启动。仅导入你有权使用的曲谱与音乐；仓库示例之外的素材仍由使用者负责确认许可。

CLI 可使用与界面相同的索引器添加和重新扫描目录：

```sh
python3 -m tools.song_library.cli scan tools/song_library/fixtures/paper-satellites --store /tmp/paper-satellites-library.json
python3 -m tools.song_library.cli scan --rescan --store /tmp/paper-satellites-library.json --json
```

添加一个或多个路径会保存目录并扫描全部已保存目录；`scan --rescan` 只重新扫描已保存目录。`--store PATH` 覆盖设置文件位置，`--json` 输出 JSON 格式的谱面记录。
