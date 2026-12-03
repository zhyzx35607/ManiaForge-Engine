# Synthetic — difficulty scorecard

**Artist:** Factory  
**Creator:** ManiaForge  
**Difficulty:** 4K  
**Source:** Generated  
**Keys:** 4 · **Objects:** 2  
**Duration:** 900.00 ms · **Holds:** 1  
**Profile:** balanced  
**Overall level:** Beginner · **Rating:** 1.27

## Timing assumptions

- **Source:** mania-beatgrid inspect
- **Assumption:** Chart timestamps are milliseconds; exact beat positions come from the Rust beat-grid. Red timing points set BPM. Inherited SV changes are ignored by this rating model.
- **Beat grid events:** 2
- **Tempo:** 120.00 BPM from 0.00 ms
- **Profile weights:** stream 1.0, jump 1.0, chord 1.0, stamina 1.0, density 1.0
- **Section ms:** 400 ms
- **Decay ms:** 1000.0 ms

## Skill dimensions

| Skill | Score | Measured reason |
| --- | ---: | --- |
| Stream | 0.33 | lane strain 1.41 over 2 events |
| Jump | 0.42 | lane-change coordination 0.24 over 2 events |
| Chord | 0.00 | simultaneous-note strain 0.00 over 2 events |
| Stamina | 0.81 | 2 events in the preceding 1.00 s and 0.20 hold-lane seconds in this section |
| Density | 0.81 | 5.00 events/s in a 400 ms section |

## Notable peaks

- **Stream** · 0.00–400.00 ms · score 0.33: Events: 0, 1. lane strain 1.41 over 2 events
- **Jump** · 0.00–400.00 ms · score 0.42: Events: 0, 1. lane-change coordination 0.24 over 2 events
- **Stamina** · 0.00–400.00 ms · score 0.81: Events: 0, 1. 2 events in the preceding 1.00 s and 0.20 hold-lane seconds in this section
- **Density** · 0.00–400.00 ms · score 0.81: Events: 0, 1. 5.00 events/s in a 400 ms section

## Strain segments

| Time | Beat span | Events | Score | Dominant skill |
| --- | --- | ---: | ---: | --- |
| 0.00–400.00 ms | 0.2–1.8 beats | 2 | 1.27 | stamina |
