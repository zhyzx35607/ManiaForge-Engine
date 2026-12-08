# LRC 歌词核心

`parser.py` 解析常见 LRC 时间标签、同一行的多个标签以及 `[offset:+N]` 元数据；`current_lyrics` 根据音频毫秒时间返回当前句和下一句。歌曲显示偏移按毫秒叠加到每个歌词时间上，正值延后显示，负值提前显示。

```python
from tools.lrc_lyrics.parser import current_lyrics, parse_lrc
from tools.lrc_lyrics.store import LyricsStore

store = LyricsStore()
store.save(song_id, "[00:01.00]第一句\n[00:03.50]下一句")
saved = store.get(song_id)
lines = parse_lrc(saved["lrc_text"])
pair = current_lyrics(lines, audio.currentTime * 1000, saved["offset_ms"])
store.set_offset(song_id, -120)  # 提前显示 120 毫秒
```

数据按歌库的稳定 `song_id` 保存在本机 `XDG_DATA_HOME/maniaforge/lyrics.json`（默认 `~/.local/share/maniaforge/lyrics.json`）；可用 `MANIAFORGE_LYRICS_FILE` 指定路径。移除歌曲歌词时调用 `LyricsStore.remove(song_id)`，不会修改谱面或音频。

运行精简解析与持久化检查：

```sh
python3 -m unittest tools.lrc_lyrics.test_lrc
```
