# Local mania practice viewer

Run the player with a chart and its audio file:

```sh
python -m tools.practice_viewer --chart song.osu --audio song.ogg
```

Open the local URL printed by the launcher. The viewer reads the chart and streams the audio from the same machine. It supports 4-key and 7-key osu!mania charts, shows tap and hold notes in a scrolling lane view, and includes seeking, playback speed, audio offset, and repeatable A/B loops. No files are uploaded.

Use **Set A here** and **Set B here** at the desired playhead positions to repeat a passage. The bundled synthetic chart and generated audio are in `examples/` and are dedicated under CC0 1.0 Universal.
