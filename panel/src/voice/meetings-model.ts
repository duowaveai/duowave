// Call notes' pure logic (docs/plans/hearing-core-and-apps.md, stage 3): what the page shows of the meeting being
// recorded after each event of the stream, the transcript in the order it was said, a meeting's length. No DOM and no
// texts: the «Встречи» page draws it, and scripts/panel-check.ts checks it in node.

import type { MeetingEvent, MeetingLine, MeetingRecorder } from '../api';

/** The meeting being recorded, as the page shows it. */
export interface Live {
    id: string;
    /** When it started on the wall clock (ms): the timer counts from it. */
    startedMs: number;
    microphone: string;
    fellBack: boolean;
    systemSound: boolean;
    withoutSystemSound?: string;
    /** The transcript so far, in the order it was said. */
    lines: MeetingLine[];
    /** Pieces that could not be recognised: their sound is in the recording. */
    missed: number;
    /** What was recorded up to here is safe on disk (ms of the meeting). */
    savedMs: number;
    /** A track that stopped by itself, a recording that cannot be written: said until the meeting ends. */
    trouble?: { kind: 'track' | 'saving'; who?: 'you' | 'others'; error: string };
    /** «Остановить» was pressed: the pieces still being recognised. */
    finishing?: number;
}

/** The page opened while a meeting went: what the gateway keeps of it. */
export function liveOf(recorder: MeetingRecorder): Live {
    return {
        id: recorder.id,
        startedMs: recorder.startedMs,
        microphone: recorder.microphone,
        fellBack: recorder.fellBack,
        systemSound: recorder.systemSound,
        withoutSystemSound: recorder.withoutSystemSound,
        lines: inOrder(recorder.lines),
        missed: 0,
        savedMs: 0,
    };
}

/** The lines by when they were said: the two sides are recognised each on its own, so their lines come mixed. */
export function inOrder(lines: MeetingLine[]): MeetingLine[] {
    return [...lines].sort((a, b) => a.startMs - b.startMs || a.id - b.id);
}

/** A line put where it was said; one with the same id is replaced. */
function withLine(lines: MeetingLine[], line: MeetingLine): MeetingLine[] {
    return inOrder([...lines.filter((old) => old.id !== line.id), line]);
}

/**
 * The page after an event. `null`: no meeting goes. A line of a meeting the page did not see start (it opened late and
 * the view had none yet) is not drawn: the page reads the view again on «started» and on «stopped».
 */
export function liveNext(live: Live | null, event: MeetingEvent): Live | null {
    switch (event.type) {
        case 'started':
            return {
                id: event.id,
                startedMs: event.startedMs,
                microphone: event.microphone,
                fellBack: event.fellBack,
                systemSound: event.systemSound,
                lines: [],
                missed: 0,
                savedMs: 0,
            };
        case 'stopped':
        case 'failed':
            return null;
        case 'notes':
            return live;
    }
    if (!live) return null;
    switch (event.type) {
        case 'line':
            return { ...live, lines: withLine(live.lines, event.line) };
        case 'echo': {
            // A line of «Вы» was the others' voice heard by the microphone: what is left of it stays, or nothing.
            const lines = live.lines.filter((line) => line.id !== event.id);
            return { ...live, lines: event.kept ? withLine(lines, event.kept) : lines };
        }
        case 'missed':
            return { ...live, missed: live.missed + 1 };
        case 'saved':
            // A recording that could be written again is no trouble any more.
            return { ...live, savedMs: event.lengthMs, trouble: live.trouble?.kind === 'saving' ? undefined : live.trouble };
        case 'savingFailed':
            return { ...live, trouble: { kind: 'saving', error: event.error } };
        case 'trackFailed':
            return { ...live, trouble: { kind: 'track', who: event.who, error: event.error } };
        case 'finishing':
            return { ...live, finishing: event.pieces };
    }
}

/** A meeting's length: «4:05», «1:02:03». */
export function lengthOf(ms: number): string {
    const seconds = Math.max(0, Math.floor(ms / 1000));
    const hours = Math.floor(seconds / 3600);
    const minutes = Math.floor((seconds % 3600) / 60);
    const rest = String(seconds % 60).padStart(2, '0');
    return hours ? `${hours}:${String(minutes).padStart(2, '0')}:${rest}` : `${minutes}:${rest}`;
}

/** Whole minutes, at least one: what the list says of a meeting. */
export function minutesOf(ms: number): number {
    return Math.max(1, Math.round(ms / 60_000));
}

/** The notes' text without their title line: the page shows the title over them. */
export function notesBody(text: string): string {
    const lines = text.split('\n');
    const first = lines.findIndex((line) => line.trim() !== '');
    if (first < 0 || !/^#\s/.test(lines[first])) return text.trim();
    return lines
        .slice(first + 1)
        .join('\n')
        .trim();
}

/** A piece of the notes as the page draws it: a heading, a point of a list (a task with its box), or a line of text. */
export type NotesBlock =
    | { kind: 'heading'; text: string }
    | { kind: 'item'; text: string; depth: number; done?: boolean }
    | { kind: 'text'; text: string };

/**
 * The notes' Markdown as the page draws it, without the title (the page shows it over them): headings, lists with
 * their depth, tasks («- [ ]», «- [x]»), lines of text. Nothing is put in as HTML: each block is text.
 */
export function notesBlocks(text: string): NotesBlock[] {
    const blocks: NotesBlock[] = [];
    for (const raw of notesBody(text).split('\n')) {
        const line = raw.replace(/\s+$/, '');
        if (!line.trim()) continue;
        const heading = /^\s*#{1,6}\s+(.+)$/.exec(line);
        if (heading) {
            blocks.push({ kind: 'heading', text: heading[1].trim() });
            continue;
        }
        const item = /^(\s*)(?:[-*•]|\d+[.)])\s+(?:\[([ xX])\]\s+)?(.+)$/.exec(line);
        if (item) {
            const depth = Math.min(3, Math.floor(item[1].replace(/\t/g, '  ').length / 2));
            const done = item[2] === undefined ? undefined : item[2] !== ' ';
            blocks.push({ kind: 'item', text: item[3].trim(), depth, ...(done === undefined ? {} : { done }) });
            continue;
        }
        blocks.push({ kind: 'text', text: line.trim() });
    }
    return blocks;
}

/** A line's **bold** parts: the rest is plain. An unclosed «**» stays as it is. */
export function strongParts(text: string): Array<{ text: string; strong: boolean }> {
    const parts: Array<{ text: string; strong: boolean }> = [];
    const pattern = /\*\*(.+?)\*\*/g;
    let at = 0;
    for (const found of text.matchAll(pattern)) {
        const start = found.index ?? 0;
        if (start > at) parts.push({ text: text.slice(at, start), strong: false });
        parts.push({ text: found[1], strong: true });
        at = start + found[0].length;
    }
    if (at < text.length) parts.push({ text: text.slice(at), strong: false });
    return parts;
}
