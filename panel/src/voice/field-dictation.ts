// Dictation into the chat's field (docs/plans/simpler-hub.md, stage 1, decision 8): the microphone in the line turns
// the field into a card with a wave, the words as they come, and «Отменить», «Готово», «Отправить». The ear is the
// panel's own, the one the dock's microphone used (voice/mic.ts): pieces cut at pauses go to the gateway's hearing
// (`POST /api/v1/listen`) one by one. Unlike a phrase, nothing goes to Thinking and nothing is written: the words wait
// for the person, who puts them into the field, sends them or drops them. The thought does not end on silence.

import { api, problemOf } from '../api';
import { tr } from '../i18n';
import type { Recorder } from '../recorder';
import { recordingSupport } from '../recorder';
import { type Wave, PILL_IDLE, waveNext } from './dictation-model';
import { cancelListening, startRecorder } from './mic';
import { micHeld } from './phrases';
import { stopAnswer } from './speak';

/** A pause this long after speech cuts a piece and gives it to the hearing; the recording goes on. */
const PAUSE_MS = 500;
/** A piece without a pause is cut by force: the hearing takes a phrase of at most 15 s. */
const PIECE_MAX_MS = 14_000;
/** Speech is this many dB over the room's noise (measured in the first moments). */
const OVER_NOISE_DB = 12;
/** Below this it is quiet, however quiet the room. */
const FLOOR_DB = -55;

export interface FieldDictationState {
    phase: 'starting' | 'listening' | 'failed';
    /** The level of the sound, 0…1: the card's wave. */
    level: number;
    /** The words heard so far, in order. */
    text: string;
    /** Pieces still in the hearing. */
    pending: number;
    /** Why it does not listen: no microphone, the microphone refused, the private field is open. */
    problem?: string;
}

interface Run {
    recorder: Recorder | null;
    ended: boolean;
    noise: number[];
    wave: Wave;
    lastSpeech: number;
    pieceAt: number | null;
    pieces: number;
    queue: Promise<void>;
    texts: string[];
    state: FieldDictationState;
    tell: (state: FieldDictationState) => void;
    /** Another field took the microphone. */
    taken?: () => void;
}

let run: Run | null = null;

/** Whether the field's dictation listens now. */
export function fieldDictating(): boolean {
    return !!run && !run.ended;
}

function show(current: Run, change: Partial<FieldDictationState>): void {
    current.state = { ...current.state, ...change, text: current.texts.join(' ').trim() };
    if (!current.ended || change.phase === 'failed') current.tell(current.state);
}

/**
 * Start listening; `tell` gets every change of the card. A dictation already running is dropped first, and its field
 * hears of it by `taken`: two lines may stand on the screen, a chat's and its task's.
 */
export async function startFieldDictation(tell: (state: FieldDictationState) => void, taken?: () => void): Promise<void> {
    const before = run;
    if (before) {
        dropRun(before);
        before.taken?.();
    }
    const current: Run = {
        recorder: null,
        ended: false,
        noise: [],
        wave: PILL_IDLE.wave,
        lastSpeech: Date.now(),
        pieceAt: null,
        pieces: 0,
        queue: Promise.resolve(),
        texts: [],
        state: { phase: 'starting', level: 0, text: '', pending: 0 },
        tell,
        taken,
    };
    run = current;
    if (micHeld()) return show(current, { phase: 'failed', problem: tr.voice.micOffText });
    const support = recordingSupport();
    if (!support.ok) return show(current, { phase: 'failed', problem: window.isSecureContext ? support.reason : tr.voice.micOnlyOnComputer });
    // The panel does not hear itself: what it says stops, the dock's microphone closes.
    stopAnswer();
    cancelListening();
    show(current, {});
    try {
        current.recorder = await startRecorder((db) => level(current, db));
        if (current.ended) return void current.recorder.cancel();
        show(current, { phase: 'listening' });
    } catch (error) {
        current.ended = true;
        if (run === current) run = null;
        current.tell({ ...current.state, phase: 'failed', problem: error instanceof Error ? error.message : String(error) });
    }
}

function level(current: Run, db: number): void {
    if (current.ended) return;
    const now = Date.now();
    if (current.noise.length < 8 && current.pieces === 0 && current.pieceAt === null) current.noise.push(db);
    const noise = current.noise.length ? current.noise.reduce((a, b) => a + b, 0) / current.noise.length : FLOOR_DB;
    if (db > Math.max(FLOOR_DB, noise + OVER_NOISE_DB)) {
        current.pieceAt ??= now;
        current.lastSpeech = now;
    }
    if (current.pieceAt !== null && (now - current.lastSpeech >= PAUSE_MS || now - current.pieceAt > PIECE_MAX_MS)) cut(current);
    current.wave = waveNext(current.wave, db);
    show(current, { level: current.wave.heard[0] });
}

/** Cut what was said since the last pause and give it to the hearing, in order; the recording goes on. */
function cut(current: Run): void {
    const recorder = current.recorder;
    if (!recorder || current.pieceAt === null) return;
    current.pieceAt = null;
    const piece = ++current.pieces;
    const taken = recorder.take();
    current.state.pending += 1;
    show(current, {});
    current.queue = current.queue.then(async () => {
        try {
            const { wav } = await taken;
            const heard = await api.listen(wav, piece);
            const text = (heard.thought?.text ?? heard.text).trim();
            if (text) current.texts.push(text);
        } catch (error) {
            if (!current.texts.length) current.state.problem = problemOf(error);
        } finally {
            current.state.pending -= 1;
            show(current, {});
        }
    });
}

function dropRun(current: Run): void {
    current.ended = true;
    current.recorder?.cancel();
    if (run === current) run = null;
}

/** «Отменить»: the words are dropped. */
export function cancelFieldDictation(): void {
    if (run) dropRun(run);
}

/** «Готово» or «Отправить»: the last piece is heard to its end, then the words are given back. */
export async function finishFieldDictation(): Promise<string> {
    const current = run;
    if (!current) return '';
    if (current.pieceAt !== null) cut(current);
    current.ended = true;
    if (run === current) run = null;
    await current.queue;
    current.recorder?.cancel();
    return current.texts.join(' ').trim();
}
