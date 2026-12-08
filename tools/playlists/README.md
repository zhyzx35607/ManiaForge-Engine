# 收藏与歌单数据

此模块保存本地曲库的收藏、歌单及自动续玩选项，由曲库页面和 Ghost Race 玩家共同使用。日常管理请打开[曲库操作说明](../song_library/README.md)，其中包含启动方式和两首原创 CC0 示例曲的完整实玩冒烟步骤。

数据默认写入 `$XDG_DATA_HOME/maniaforge/playlists.json`。未设置 `XDG_DATA_HOME` 时，文件位于 `~/.local/share/maniaforge/playlists.json`。设置 `MANIAFORGE_PLAYLISTS_FILE` 可以将数据保存到指定文件，适合备份或使用独立的测试数据。

文件包含收藏歌曲编号、歌单及其有序项目，以及自动续玩开关。每个歌单项目会保留歌曲编号、谱面路径和难度；对于包含多个谱面的源文件，也会保存谱面序号。自动续玩初始为关闭。重启曲库和玩家后，收藏、歌单内容、项目顺序及该选项会从同一文件恢复。

运行此模块的精简存储测试：

```sh
python3 -m unittest tools.playlists.test_playlists
```
