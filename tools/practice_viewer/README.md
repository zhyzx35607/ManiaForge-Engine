# Local Mania Practice Viewer

Open a 4-key or 7-key osu!mania chart with its audio in a local browser player.
The chart and audio stay on your machine; the viewer uses a loopback-only Python
server and does not upload either file.

From the repository root, run:

```sh
python -m tools.practice_viewer \
  --chart tools/practice_viewer/fixtures/looping-daydream.osu \
  --audio tools/practice_viewer/fixtures/looping-daydream.wav
```

Open the local URL printed by the command. Use Play/Pause, drag the timeline to seek, and select a playback speed to slow down or speed up the
audio and chart together. Adjust the audio offset in milliseconds to line up
the chart with the sound. Seek to a passage and press **Set A**, then seek to its
end and press **Set B**; turn on **Loop A–B** to repeat that section. Holds are
drawn through their release time, alongside tap notes, lane timestamps, and
the current playhead.

`fixtures/looping-daydream.osu` and its generated WAV are synthetic practice
material dedicated under CC0 1.0. See [fixtures/LICENSE.txt](fixtures/LICENSE.txt).
