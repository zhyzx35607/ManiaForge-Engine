# ManiaForge Personal Records

Run `python3 tools/personal_records/serve.py` and open `http://127.0.0.1:8766/`. Start [Ghost Race](../ghost_race/README.md) separately to play; completed runs are added automatically to this dashboard.

Search charts by title, artist, difficulty, rate, or scoring mode. Select a chart group to see chronological accuracy, recent improvement, recent plays, and score personal bests. Playback rates and scoring modes have separate comparisons. Import compatible Ghost Race result JSON, then export a self-contained HTML progress card.

The original **Evening Garden** warmup chart in `fixtures/` is dedicated under CC0 1.0. Records stay on this device in `$XDG_DATA_HOME/maniaforge/personal-records.json` (usually `~/.local/share/maniaforge/personal-records.json`). Set `MANIAFORGE_RECORDS_FILE` to use a different local JSON file. There are no accounts, online leaderboards, or chart downloads.
