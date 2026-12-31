// The call of the chat's line (docs/plans/simpler-hub.md, stage 1, decision 9 and H7): the lime button starts a talk
// that listens again after each answer, until «Закончить разговор», «хватит» or a minute of quiet. DiVi comes down to
// the line and says whether she listens, thinks or speaks; a tap on her sends the phrase now or stops the answer.
//
// Two paths, one store and one face:
// - In the DuoWave app on this computer, when the computer's channel is the ear: the call is the channel's own talk
//   session (`POST|PUT|DELETE /api/v1/talk/voice/session`), the same session a phone's talk uses. The face follows the
//   ear's messages (voice/app-voice.ts). A talk session begun another way — by a phrase («давай поговорим») or after
//   an answer («Разговор после ответа», docs/plans/continuous-talk-b.md, Б2) — is taken up as the call too. So is a
//   part's session, ScreenWave's (owner, 22.12: the black strip stood there): the same face, but its cross ends the
//   listening only, the work goes on.
// - Elsewhere (a browser, another device, a speaker's hub): the panel runs its own loop on its microphone
//   (voice/mic.ts): it listens, the phrase goes as a call's (`via: 'call'`), the answer is said here, it listens again.
//
// Ending it ends all of it (owner, 22.12: «сейчас надо несколько раз нажать»): the session, the answer being thought or
// said and the ear, by the ear's «stop». The session's own end let the answer go on, and «Разговор после ответа» opened
// the talk again after it.

import { useEffect, useState } from 'preact/hooks';

import { api } from '../api';
import { appVoice, appVoiceHere, appVoiceLast, onAppVoice, pressAppVoice, readAppVoice } from './app-voice';
import { liveOver } from './live-over';
import { cancelListening, finishNow, listenInCall, micLevel, micOn, onMic, setCallQuiet } from './mic';
import { PROBLEM_FOR_MS } from './pill-model';
import { answerSpeaking, answering, onAnswering, stopAnswer } from './speak';
import { type StripMessage, hideStrip, onStrip, stripNow } from './strip';
import { playTone } from './tones';

/** A call in a browser ends after this long with nobody speaking. */
export const CALL_QUIET_MS = 60_000;
/** After an answer the microphone opens again a moment later: the answer's last sound has ended. */
const AGAIN_MS = 350;

/** `said`: a phrase's answer is over and stands to be read (voice/phrase.ts); a call has none. */
export type CallPhase = 'starting' | 'listening' | 'recognizing' | 'thinking' | 'speaking' | 'said' | 'muted';

export interface CallState {
    on: boolean;
    /** `app`: the channel's session of this computer; `panel`: the panel's own loop. */
    where: 'app' | 'panel';
    phase: CallPhase;
    muted: boolean;
    /** The part whose session this is (`touch`: ScreenWave), none for the talk itself. */
    part?: string;
    /** Ended here, and the ear has not said so yet: nothing of the talk is shown, and its session is not taken up again. */
    ending: boolean;
    /** The last words of the talk: what is heard so far (`you`), what is answered (`divi`), or what went wrong (`note`). */
    words?: CallWords;
    /** The call could not start: why. */
    problem?: string;
}

export interface CallWords {
    who: 'you' | 'divi' | 'note';
    text: string;
}

const IDLE: CallState = { on: false, where: 'panel', phase: 'starting', muted: false, part: undefined, ending: false, words: undefined };
/** A call that begins: nothing of the last one stays. */
const FRESH = { on: true, phase: 'starting', muted: false, part: undefined, ending: false, words: undefined, problem: undefined } as const;
let state: CallState = IDLE;
const listeners = new Set<(state: CallState) => void>();
/** What the running call listens to; undone when it ends. */
let undo: Array<() => void> = [];
let again = 0;
/** The ear's own talk session, by its part (the channel's `TALK`). */
const TALK_SESSION = 'talk';
const partOf = (session: string): string | undefined => (session === TALK_SESSION ? undefined : session);
/** The ear says a talk is over at once. One still going this long after its end is shown again, not lost from sight. */
const GONE_MS = 3000;
let gone = 0;
/** Which call this is: an answer to the start of an earlier one is not this one's. */
let begun = 0;
/** The live model does not talk in this call any more. The ear tells it once, and it stands as long as on the island. */
let trouble: { text: string; until: number } | null = null;

function set(change: Partial<CallState>): void {
    state = { ...state, ...change };
    for (const listener of [...listeners]) listener(state);
}

export function callNow(): CallState {
    return state;
}

export function onCall(listener: (state: CallState) => void): () => void {
    listeners.add(listener);
    return () => void listeners.delete(listener);
}

export function useCall(): CallState {
    const [now, setNow] = useState(state);
    useEffect(() => onCall(setNow), []);
    return now;
}

/** How loud the person speaks now, 0…1: read each frame by the face and its waves, no redraw for it. */
export function callLevel(): number {
    if (!state.on || state.phase !== 'listening') return 0;
    return state.where === 'app' ? (appVoiceLast()?.level ?? 0) : micLevel();
}

/** The words of the panel's own loop, from its strip. */
export function stripWords(message: StripMessage | null): CallWords | undefined {
    if (!message) return undefined;
    if (message.kind === 'answer') return message.text ? { who: 'divi', text: message.text } : message.caps ? { who: 'you', text: message.caps } : undefined;
    if (message.kind === 'listen') return message.caps ? { who: 'you', text: message.caps } : undefined;
    if (message.kind === 'note') return { who: 'note', text: message.text || message.head };
    return undefined;
}

/** The words of the ear's session: the pieces heard while the person speaks, then the phrase that sounds. The last ones
 * stay while it thinks and listens again, so the panel does not blink. Between them, why the live model is gone. */
function appWords(): CallWords | undefined {
    const heard = appVoiceLast();
    if (heard?.state === 'speaking' && heard.saying) return { who: 'divi', text: heard.saying };
    if (heard?.shown) return { who: 'divi', text: heard.shown };
    const said = heard?.heard ?? heard?.parked;
    if (said) return { who: 'you', text: said };
    if (trouble && trouble.until > Date.now()) return { who: 'note', text: trouble.text };
    return state.words?.who === 'note' ? undefined : state.words;
}

/** The phase of the panel's own loop, from its microphone and its answer. */
function panelPhase(): CallPhase {
    if (state.muted) return 'muted';
    if (micOn()) return 'listening';
    if (answering()) return answerSpeaking() ? 'speaking' : 'thinking';
    return 'recognizing';
}

/** The panel's loop: nothing listens and nothing answers — listen again, a moment later. */
function panelNext(): void {
    if (!state.on || state.where !== 'panel') return;
    set({ phase: panelPhase() });
    window.clearTimeout(again);
    if (state.muted || micOn() || answering()) return;
    again = window.setTimeout(() => {
        if (state.on && state.where === 'panel' && !state.muted && !micOn() && !answering()) {
            listenInCall(CALL_QUIET_MS);
            set({ phase: 'listening' });
        }
    }, AGAIN_MS);
}

/** The phase of the channel's session, from the ear's state. */
function appPhase(): CallPhase {
    if (state.muted) return 'muted';
    switch (appVoice()?.state.state) {
        case 'recognizing':
            return 'recognizing';
        case 'thinking':
            return 'thinking';
        case 'speaking':
            return 'speaking';
        default:
            return 'listening';
    }
}

/** Start the call: the channel's session on this computer, else the panel's own loop. */
export async function startCall(): Promise<void> {
    if (state.on) return;
    stopAnswer();
    cancelListening();
    if (appVoiceHere()) {
        const mine = ++begun;
        set({ ...FRESH, where: 'app' });
        try {
            await api.talkSessionStart();
        } catch (error) {
            if (mine === begun) set({ ...IDLE, problem: error instanceof Error ? error.message : String(error) });
            return;
        }
        // Ended before the ear answered: the session that began after all is ended too.
        if (mine !== begun || !state.on) return void stopEar();
        followApp(false);
        return;
    }
    begun += 1;
    set({ ...FRESH, where: 'panel', phase: 'listening' });
    setCallQuiet((problem) => endLocally(problem));
    undo.push(
        onMic(() => panelNext()),
        onAnswering(() => panelNext()),
        onStrip((message) => {
            const words = stripWords(message);
            if (words && state.on && (words.text !== state.words?.text || words.who !== state.words.who)) set({ words });
        }),
    );
    listenInCall(CALL_QUIET_MS, true);
}

/** The call follows the ear's session: its phases, and its end when the gateway ends it («хватит», a minute of quiet).
 * `seen`: the session stands already (taken up, not started here). */
function followApp(seen: boolean): void {
    trouble = null;
    undo.push(
        onAppVoice(() => {
            if (!state.on || state.where !== 'app') return;
            const session = appVoice()?.state.session;
            if (session) seen = true;
            else if (seen) return void endLocally();
            const over = liveOver(appVoiceLast() ?? {});
            if (over) trouble = { text: over, until: Date.now() + PROBLEM_FOR_MS };
            // A command said in the talk runs ScreenWave's session, and the talk may come back after it.
            const part = session ? partOf(session) : state.part;
            const phase = appPhase();
            const words = appWords();
            // The level comes many times a second and is read by itself (`callLevel`): the panel is drawn again only
            // when what it says changes.
            if (phase !== state.phase || part !== state.part || words?.text !== state.words?.text || words?.who !== state.words?.who) set({ phase, part, words });
        }),
    );
    set({ phase: appPhase() });
}

/** The ear stops at once: the session, the answer and the microphone. It did not hear us — the call is shown again as
 * the ear has it, not lost from sight while it listens. */
async function stopEar(): Promise<void> {
    try {
        await api.voiceStop();
    } catch {
        stillGoing();
    }
}

/** ScreenWave's listening ends by itself: what was said to it goes on, as by the island's «Хватит». */
async function stopPart(): Promise<void> {
    try {
        await api.touchListenStop();
    } catch {
        stillGoing();
    }
}

/** The session is there after its end: the ear is asked once more, and the call follows what it says. */
function stillGoing(): void {
    window.clearTimeout(gone);
    if (!state.ending) return;
    set({ ending: false });
    void readAppVoice();
}

// «Разговор» begun by a phrase or after an answer: the call takes it up, so its face, «Выключить микрофон» and
// «Закончить разговор» are there whichever way it began.
onAppVoice(() => {
    const session = appVoice()?.state.session;
    if (!session) {
        window.clearTimeout(gone);
        if (state.ending) set({ ending: false });
        return;
    }
    if (state.ending || state.on || !appVoiceHere()) return;
    begun += 1;
    set({ ...FRESH, where: 'app', part: partOf(session) });
    followApp(true);
});

function endLocally(problem?: string): void {
    // The panel's own loop ends with its sound; the ear plays its own, and a call that could not listen has none.
    if (state.on && state.where === 'panel' && !problem) playTone('callEnd');
    const ending = state.where === 'app' && !!appVoice()?.state.session;
    window.clearTimeout(gone);
    if (ending) gone = window.setTimeout(stillGoing, GONE_MS);
    window.clearTimeout(again);
    for (const off of undo) off();
    undo = [];
    setCallQuiet(null);
    set({ ...IDLE, ending, problem });
}

/** «Закончить разговор»: one press ends all of it, whatever it does now. A part's session ends its listening. */
export function endCall(): void {
    if (!state.on) return;
    const { where, part } = state;
    endLocally();
    if (where === 'app') return void (part ? stopPart() : stopEar());
    cancelListening();
    stopAnswer();
    // What the talk left on the strip goes with it; a work's message stays.
    const left = stripNow();
    if (left && stripWords(left)) hideStrip();
}

/** «Выключить микрофон» and back: the call goes on, the ear closes; a second tap opens it again. */
export function toggleCallMute(): void {
    if (!state.on) return;
    const muted = !state.muted;
    set({ muted, phase: muted ? 'muted' : state.where === 'app' ? appPhase() : panelPhase() });
    if (state.where === 'app') {
        void api.talkSessionMute(muted).catch(() => undefined);
        return;
    }
    if (muted) cancelListening();
    else panelNext();
}

/** A tap on the face: while it listens, the phrase goes now; while it thinks or speaks, the answer stops. */
export function tapCallFace(): void {
    if (!state.on || state.muted) return;
    if (state.where === 'app') {
        // The ear's own press: heard so far, it goes now; an answer thought or said stops, and the talk listens again.
        // (Its «stop» would end the whole talk.)
        if (state.phase !== 'starting') pressAppVoice();
        return;
    }
    if (micOn()) return finishNow();
    if (answering()) {
        stopAnswer();
        panelNext();
    }
}
