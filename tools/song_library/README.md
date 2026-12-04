# Song Library

Song Library scans local folders for osu!mania `.osu`, StepMania `.sm`, and ManiaForge canonical chart `.json` files. It groups difficulties by title and artist, searches titles, artists, and mappers, filters by key count, and shows chart notices and audio availability. Add a folder by entering its path, then rescan after changing its contents. Removing a folder only removes its library entry; it never deletes charts or audio.

Start Ghost Race and the library from the repository root:

```sh
python3 tools/ghost_race/serve.py
python3 tools/song_library/serve.py
```

Open <http://127.0.0.1:8768/>. The selected chart launches in Ghost Race at `http://127.0.0.1:8765/`. Use `--player-url URL` if Ghost Race is listening at another address. The player accepts `.osu` directly; `.sm` and canonical JSON charts are converted to `.osu` by `mania-chart-converter` when launched. Audio preview uses the original audio path and the browser's supported formats.

Root locations are saved in the platform's local ManiaForge data directory. Set `MANIAFORGE_SONG_LIBRARY_FILE` to choose a different library settings file. Chart and audio files stay in their imported folders; the server reads them only for indexing, preview, or launch. The bundled Paper Satellites miniature chart and audio are original CC0 assets. Import only chart collections and music you have the legal right to use, and keep copyrighted files on your own device.

To scan the bundled sample folder and save it in a separate settings file:

```sh
python3 -m tools.song_library.cli scan tools/song_library/fixtures/paper-satellites --store /tmp/paper-satellites-library.json
python3 -m tools.song_library.cli scan --rescan --store /tmp/paper-satellites-library.json --json
```

Pass one or more chart-folder paths after `scan` to add roots. The CLI uses the same indexer and saved root list as the Song Library UI. Each added folder is saved, and every scan re-indexes all saved folders. Use `scan --rescan` to scan saved roots without adding folders. The settings file defaults to the platform's local ManiaForge data directory, follows `MANIAFORGE_SONG_LIBRARY_FILE` when set, and can be overridden with `--store PATH`. Add `--json` to print chart records as JSON.
