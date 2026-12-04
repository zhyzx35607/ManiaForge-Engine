(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  if (root) root.ManiaChartEditorModel = api;
})(typeof globalThis !== 'undefined' ? globalThis : this, function () {
  'use strict';

  function splitLines(source) {
    const parts = String(source).match(/[^\r\n]*(?:\r\n|\n|\r|$)/g) || [];
    return parts
      .filter((part, index) => part !== '' || index < parts.length - 1)
      .map(raw => {
        const ending = raw.match(/\r\n|\n|\r$/);
        return {
          raw,
          text: ending ? raw.slice(0, -ending[0].length) : raw,
          ending: ending ? ending[0] : ''
        };
      });
  }

  function parse(sourceText) {
    const source = String(sourceText);
    const lines = splitLines(source);
    const chart = {
      source,
      keys: null,
      metadata: { title: '', artist: '', creator: '', version: '', source: '' },
      audioFilename: '',
      timingPoints: [],
      notes: [],
      noteLineIndexes: [],
      hitObjectsHeader: -1,
      hitObjectsEnd: lines.length,
      newline: lines.find(line => line.ending)?.ending || '\n'
    };
    let section = '';
    let mode = null;
    let noteNumber = 0;

    for (let index = 0; index < lines.length; index += 1) {
      const text = lines[index].text.replace(/^\uFEFF/, '').trim();
      if (!text || text.startsWith('//')) continue;

      const sectionMatch = text.match(/^\[([^\]]+)\]$/);
      if (sectionMatch) {
        if (section === 'HitObjects' && chart.hitObjectsEnd === lines.length) {
          chart.hitObjectsEnd = index;
        }
        section = sectionMatch[1];
        if (section === 'HitObjects') chart.hitObjectsHeader = index;
        continue;
      }

      if (section === 'General' || section === 'Difficulty' || section === 'Metadata') {
        const colon = text.indexOf(':');
        if (colon < 0) continue;
        const key = text.slice(0, colon).trim();
        const value = text.slice(colon + 1).trim();
        if (section === 'General' && key === 'Mode') mode = Number(value);
        if (section === 'General' && key === 'AudioFilename') chart.audioFilename = value;
        if (section === 'Difficulty' && key === 'CircleSize') chart.keys = Number(value);
        if (section === 'Metadata' && Object.hasOwn(chart.metadata, key.toLowerCase())) {
          chart.metadata[key.toLowerCase()] = value;
        }
        continue;
      }

      if (section === 'TimingPoints') {
        const fields = text.split(',').map(field => field.trim());
        const timeMs = Number(fields[0]);
        const beatLength = Number(fields[1]);
        if (!Number.isFinite(timeMs) || !Number.isFinite(beatLength) || beatLength === 0) {
          throw new Error(`Invalid timing point on line ${index + 1}.`);
        }
        chart.timingPoints.push({
          timeMs,
          beatLength,
          uninherited: fields[6] === undefined || fields[6] === '1'
        });
        continue;
      }

      if (section !== 'HitObjects') continue;
      const fields = text.split(',');
      if (fields.length < 5) throw new Error(`Invalid hit object on line ${index + 1}.`);
      const x = Number(fields[0].trim());
      const startMs = Number(fields[2].trim());
      const type = Number(fields[3].trim());
      if (!Number.isFinite(x) || x < 0 || x >= 512 || !Number.isInteger(startMs) || !Number.isInteger(type)) {
        throw new Error(`Invalid hit object on line ${index + 1}.`);
      }
      if ((type & (2 | 8)) !== 0 || ((type & 128) === 0 && (type & 1) === 0)) {
        throw new Error(`Unsupported hit object on line ${index + 1}. Only taps and holds are supported.`);
      }
      const isHold = (type & 128) !== 0;
      let endMs = null;
      if (isHold) {
        const endField = fields[5]?.trim();
        const parsedEnd = endField ? Number(endField.split(':', 1)[0]) : NaN;
        if (!Number.isInteger(parsedEnd) || parsedEnd < startMs) {
          throw new Error(`Invalid hold endpoint on line ${index + 1}.`);
        }
        endMs = parsedEnd;
      }
      const lane = Math.min(3, Math.floor(x * 4 / 512));
      chart.notes.push({
        id: `note-${noteNumber + 1}`,
        lane,
        startMs,
        endMs,
        raw: lines[index].text,
        sourceLineIndex: index,
        original: { lane, startMs, endMs }
      });
      chart.noteLineIndexes.push(index);
      noteNumber += 1;
    }

    if (section === 'HitObjects' && chart.hitObjectsEnd === lines.length) {
      chart.hitObjectsEnd = lines.length;
    }
    if (mode !== 3) throw new Error('This chart is not osu!mania (Mode: 3).');
    if (chart.keys !== 4) throw new Error('The chart editor supports four-key charts (CircleSize: 4).');
    if (chart.hitObjectsHeader < 0) throw new Error('The chart has no [HitObjects] section.');
    return chart;
  }

  function serializeNote(note) {
    if (!Number.isInteger(note.lane) || note.lane < 0 || note.lane > 3 || !Number.isInteger(note.startMs)) {
      throw new Error('Notes need a lane from 1–4 and an integer start time.');
    }
    if (note.endMs != null && (!Number.isInteger(note.endMs) || note.endMs < note.startMs)) {
      throw new Error('Hold endpoints must be integer times after the note start.');
    }
    const original = note.original;
    if (note.raw && original && note.lane === original.lane && note.startMs === original.startMs && note.endMs === original.endMs) {
      return note.raw;
    }
    const x = (note.lane + 0.5) * 128;
    if (!note.raw) {
      if (note.endMs == null) return `${x},192,${note.startMs},1,0`;
      return `${x},192,${note.startMs},128,0,${note.endMs}:0:0:0:0:`;
    }

    const fields = note.raw.split(',');
    fields[0] = String(x);
    fields[2] = String(note.startMs);
    const type = Number(fields[3].trim());
    fields[3] = String(note.endMs == null ? type & ~128 : type | 128);
    if (note.endMs != null) {
      if (fields[5] === undefined) fields[5] = `${note.endMs}:0:0:0:0:`;
      else fields[5] = fields[5].replace(/^\s*[^:]+/, String(note.endMs));
    }
    return fields.join(',');
  }

  function serialize(chart) {
    const lines = splitLines(chart.source);
    const originalNoteLines = new Set(chart.noteLineIndexes);
    const notesByLine = new Map();
    const newNotes = [];
    for (const note of chart.notes) {
      if (Number.isInteger(note.sourceLineIndex)) notesByLine.set(note.sourceLineIndex, note);
      else newNotes.push(note);
    }
    const output = [];
    let addedNotes = false;
    const addNewNotes = () => {
      if (addedNotes) return;
      const last = output[output.length - 1];
      if (last && !/(?:\r\n|\n|\r)$/.test(last)) output.push(chart.newline || '\n');
      for (const note of newNotes) output.push(`${serializeNote(note)}${chart.newline || '\n'}`);
      addedNotes = true;
    };

    for (let index = 0; index < lines.length; index += 1) {
      if (index === chart.hitObjectsEnd) addNewNotes();
      const note = notesByLine.get(index);
      if (note) {
        output.push(`${serializeNote(note)}${lines[index].ending}`);
      } else if (!originalNoteLines.has(index)) {
        output.push(lines[index].raw);
      }
    }
    addNewNotes();
    return output.join('');
  }

  function snapTime(timeMs, chart, subdivisions = 4) {
    const timing = chart.timingPoints
      .filter(point => point.uninherited && point.beatLength > 0)
      .sort((a, b) => a.timeMs - b.timeMs);
    const prior = timing.filter(point => point.timeMs <= timeMs).at(-1);
    const point = prior || timing[0] || { timeMs: 0, beatLength: 500 };
    const step = point.beatLength / Math.max(1, subdivisions);
    return Math.round(point.timeMs + Math.round((timeMs - point.timeMs) / step) * step);
  }

  return { parse, serialize, snapTime };
});
