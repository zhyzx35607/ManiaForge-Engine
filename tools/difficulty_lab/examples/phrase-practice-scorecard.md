# Phrase Practice — difficulty scorecard

**Artist:** ManiaForge  
**Creator:** ManiaForge  
**Difficulty:** Original 4K  
**Source:** Synthetic example  
**Keys:** 4 · **Objects:** 144  
**Duration:** 31750.00 ms · **Holds:** 4  
**Profile:** balanced  
**Overall level:** Easy · **Rating:** 2.66

## Timing assumptions

- **Source:** mania-beatgrid inspect
- **Assumption:** Chart timestamps are milliseconds; exact beat positions come from the Rust beat-grid. Red timing points set BPM. Inherited SV changes are ignored by this rating model.
- **Beat grid events:** 144
- **Tempo:** 120.00 BPM from 0.00 ms
- **Tempo:** 100.00 BPM from 16000.00 ms
- **Profile weights:** stream 1.0, jump 1.0, chord 1.0, stamina 1.0, density 1.0
- **Section ms:** 400 ms
- **Decay ms:** 1000.0 ms

## Skill dimensions

| Skill | Score | Measured reason |
| --- | ---: | --- |
| Stream | 0.82 | lane strain 4.07 over 2 events |
| Jump | 1.54 | lane-change coordination 1.15 over 3 events |
| Chord | 0.65 | simultaneous-note strain 0.29 over 3 events |
| Stamina | 1.53 | 5 events in the preceding 1.00 s and 0.30 hold-lane seconds in this section |
| Density | 1.12 | 7.50 events/s in a 400 ms section |

## Notable peaks

- **Stream** · 28400.00–28800.00 ms · score 0.82: Events: 129, 130. lane strain 4.07 over 2 events
- **Jump** · 2000.00–2400.00 ms · score 1.54: Events: 9, 10, 11. lane-change coordination 1.15 over 3 events
- **Chord** · 0.00–400.00 ms · score 0.65: Events: 0, 1, 2. simultaneous-note strain 0.29 over 3 events
- **Stamina** · 2400.00–2800.00 ms · score 1.53: Events: 12, 13. 5 events in the preceding 1.00 s and 0.30 hold-lane seconds in this section
- **Density** · 0.00–400.00 ms · score 1.12: Events: 0, 1, 2. 7.50 events/s in a 400 ms section

## Strain segments

| Time | Beat span | Events | Score | Dominant skill |
| --- | --- | ---: | ---: | --- |
| 0.00–400.00 ms | 0–0.5 beats | 3 | 1.88 | density |
| 400.00–800.00 ms | 1–1.5 beats | 2 | 1.87 | stamina |
| 800.00–1200.00 ms | 2–2 beats | 1 | 1.90 | jump |
| 1200.00–1600.00 ms | 2.5–3 beats | 2 | 1.70 | stamina |
| 1600.00–2000.00 ms | 3.5–3.5 beats | 1 | 1.42 | stamina |
| 2000.00–2400.00 ms | 4–4.5 beats | 3 | 2.55 | jump |
| 2400.00–2800.00 ms | 5–6.5 beats | 2 | 2.05 | stamina |
| 2800.00–3200.00 ms | 6–6 beats | 1 | 2.04 | jump |
| 3200.00–3600.00 ms | 6.5–7 beats | 2 | 1.75 | stamina |
| 3600.00–4000.00 ms | 7.5–7.5 beats | 1 | 1.43 | stamina |
| 4000.00–4400.00 ms | 8–8.5 beats | 3 | 2.56 | jump |
| 4400.00–4800.00 ms | 9–9.5 beats | 2 | 1.96 | stamina |
| 4800.00–5200.00 ms | 10–10 beats | 1 | 1.91 | jump |
| 5200.00–5600.00 ms | 10.5–11 beats | 2 | 1.74 | stamina |
| 5600.00–6000.00 ms | 11.5–11.5 beats | 1 | 1.43 | stamina |
| 6000.00–6400.00 ms | 12–12.5 beats | 3 | 2.56 | jump |
| 6400.00–6800.00 ms | 13–13.5 beats | 2 | 1.96 | stamina |
| 6800.00–7200.00 ms | 14–14 beats | 1 | 1.91 | jump |
| 7200.00–7600.00 ms | 14.5–15 beats | 2 | 1.74 | stamina |
| 7600.00–8000.00 ms | 15.5–15.5 beats | 1 | 1.43 | stamina |
| 8000.00–8400.00 ms | 16–16.5 beats | 3 | 2.56 | jump |
| 8400.00–8800.00 ms | 17–17.5 beats | 2 | 1.96 | stamina |
| 8800.00–9200.00 ms | 18–18 beats | 1 | 1.91 | jump |
| 9200.00–9600.00 ms | 18.5–19 beats | 2 | 1.74 | stamina |
| 9600.00–10000.00 ms | 19.5–19.5 beats | 1 | 1.43 | stamina |
| 10000.00–10400.00 ms | 20–20.5 beats | 3 | 2.56 | jump |
| 10400.00–10800.00 ms | 21–22.5 beats | 2 | 2.07 | stamina |
| 10800.00–11200.00 ms | 22–22 beats | 1 | 2.04 | jump |
| 11200.00–11600.00 ms | 22.5–23 beats | 2 | 1.76 | stamina |
| 11600.00–12000.00 ms | 23.5–23.5 beats | 1 | 1.43 | stamina |
| 12000.00–12400.00 ms | 24–24.5 beats | 3 | 2.57 | jump |
| 12400.00–12800.00 ms | 25–25.5 beats | 2 | 1.96 | stamina |
| 12800.00–13200.00 ms | 26–26 beats | 1 | 1.91 | jump |
| 13200.00–13600.00 ms | 26.5–27 beats | 2 | 1.74 | stamina |
| 13600.00–14000.00 ms | 27.5–27.5 beats | 1 | 1.43 | stamina |
| 14000.00–14400.00 ms | 28–28.5 beats | 3 | 2.56 | jump |
| 14400.00–14800.00 ms | 29–29.5 beats | 2 | 1.96 | stamina |
| 14800.00–15200.00 ms | 30–30 beats | 1 | 1.91 | jump |
| 15200.00–15600.00 ms | 30.5–31 beats | 2 | 1.74 | stamina |
| 15600.00–16000.00 ms | 31.5–31.5 beats | 1 | 1.43 | stamina |
| 16000.00–16400.00 ms | 32–32.416667 beats | 3 | 2.56 | jump |
| 16400.00–16800.00 ms | 32.833333–33.25 beats | 2 | 1.96 | stamina |
| 16800.00–17200.00 ms | 33.666667–33.666667 beats | 1 | 1.91 | jump |
| 17200.00–17600.00 ms | 34.083333–34.5 beats | 2 | 1.74 | stamina |
| 17600.00–18000.00 ms | 34.916667–34.916667 beats | 1 | 1.43 | stamina |
| 18000.00–18400.00 ms | 35.333333–35.75 beats | 3 | 2.56 | jump |
| 18400.00–18800.00 ms | 36.166667–37.416667 beats | 2 | 2.07 | stamina |
| 18800.00–19200.00 ms | 37–37 beats | 1 | 2.04 | jump |
| 19200.00–19600.00 ms | 37.416667–37.833333 beats | 2 | 1.76 | stamina |
| 19600.00–20000.00 ms | 38.25–38.25 beats | 1 | 1.43 | stamina |
| 20000.00–20400.00 ms | 38.666667–39.083333 beats | 3 | 2.57 | jump |
| 20400.00–20800.00 ms | 39.5–39.916667 beats | 2 | 1.96 | stamina |
| 20800.00–21200.00 ms | 40.333333–40.333333 beats | 1 | 1.91 | jump |
| 21200.00–21600.00 ms | 40.75–41.166667 beats | 2 | 1.74 | stamina |
| 21600.00–22000.00 ms | 41.583333–41.583333 beats | 1 | 1.43 | stamina |
| 22000.00–22400.00 ms | 42–42.416667 beats | 3 | 2.56 | jump |
| 22400.00–22800.00 ms | 42.833333–43.25 beats | 2 | 1.96 | stamina |
| 22800.00–23200.00 ms | 43.666667–43.666667 beats | 1 | 1.91 | jump |
| 23200.00–23600.00 ms | 44.083333–44.5 beats | 2 | 1.74 | stamina |
| 23600.00–24000.00 ms | 44.916667–44.916667 beats | 1 | 1.43 | stamina |
| 24000.00–24400.00 ms | 45.333333–45.75 beats | 3 | 2.56 | jump |
| 24400.00–24800.00 ms | 46.166667–46.583333 beats | 2 | 1.96 | stamina |
| 24800.00–25200.00 ms | 47–47 beats | 1 | 1.91 | jump |
| 25200.00–25600.00 ms | 47.416667–47.833333 beats | 2 | 1.74 | stamina |
| 25600.00–26000.00 ms | 48.25–48.25 beats | 1 | 1.43 | stamina |
| 26000.00–26400.00 ms | 48.666667–49.083333 beats | 3 | 2.56 | jump |
| 26400.00–26800.00 ms | 49.5–50.75 beats | 2 | 2.07 | stamina |
| 26800.00–27200.00 ms | 50.333333–50.333333 beats | 1 | 2.04 | jump |
| 27200.00–27600.00 ms | 50.75–51.166667 beats | 2 | 1.76 | stamina |
| 27600.00–28000.00 ms | 51.583333–51.583333 beats | 1 | 1.43 | stamina |
| 28000.00–28400.00 ms | 52–52.416667 beats | 3 | 2.57 | jump |
| 28400.00–28800.00 ms | 52.833333–53.25 beats | 2 | 1.96 | stamina |
| 28800.00–29200.00 ms | 53.666667–53.666667 beats | 1 | 1.91 | jump |
| 29200.00–29600.00 ms | 54.083333–54.5 beats | 2 | 1.74 | stamina |
| 29600.00–30000.00 ms | 54.916667–54.916667 beats | 1 | 1.43 | stamina |
| 30000.00–30400.00 ms | 55.333333–55.75 beats | 3 | 2.56 | jump |
| 30400.00–30800.00 ms | 56.166667–56.583333 beats | 2 | 1.96 | stamina |
| 30800.00–31200.00 ms | 57–57 beats | 1 | 1.91 | jump |
| 31200.00–31600.00 ms | 57.416667–57.833333 beats | 2 | 1.74 | stamina |
| 31600.00–32000.00 ms | 58.25–58.25 beats | 1 | 1.43 | stamina |
