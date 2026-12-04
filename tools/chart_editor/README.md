# ManiaForge Chart Editor

Start Ghost Race with `python3 tools/ghost_race/serve.py`, then open
`http://127.0.0.1:8765/`. Load a local chart and choose **Edit this chart** to
open the editor with that chart. The editor is served at `/editor/` by the same
local server.

The editor accepts osu!mania 4K charts and a separate local audio file. Select
**Add tap** or **Add hold**, then click lane positions on the scrollable timeline.
In Select mode, drag note bodies to move notes and drag a hold tail to change
its endpoint. Beat snap uses the chart's uninherited timing points. The audio
playhead follows the selected local file, and Start/End can be set from that
playhead before auditioning a section.

**Export .osu** downloads a playable edited copy. **Open in Player** sends the
edited chart to Ghost Race, where its normal play flow can launch the chart.
The original chart stays unchanged. To serve the editor by itself, run
`python3 tools/chart_editor/serve.py` and open `http://127.0.0.1:8767/`. Player
handoff then opens the Ghost Race server on port 8765.
