// What the window shows while the person talks to the computer (finding 54 of docs/plans/continuous-talk-b9-fixes.md, the
// owner, 22.12): the call (voice/call.ts), or one phrase, as by a walkie-talkie: the key held, an answer to a question, a
// line of a work. Both stand in the same place with the same face (screens/call-panel.tsx), told apart by their marks.
//
// A phrase has no session: it is read from the ear's messages on this computer, and from the panel's own strip
// elsewhere. It ends by itself.

import { useEffect, useState } from 'preact/hooks';

import { api } from '../api';
import { appVoice, appVoiceHere, appVoiceLast, onAppVoice, pressAppVoice } from './app-voice';
import { type CallPhase, type CallState, type CallWords, callLevel, callNow, endCall, onCall, startCall, stripWords, tapCallFace } from './call';
import { cancelListening, finishNow, micLevel, micOn, onMic, toggleListening } from './mic';
import { answerSpeaking, answering, onAnswering, stopAnswer } from './speak';
import { hideStrip, onStrip, stripNow } from './strip';

export interface TalkState extends CallState {
    /** One phrase, not a call. */
    phrase: boolean;
    /** The person spoke in it: a line said by itself (a work's «Готово») is not their phrase. */
    spoken: boolean;
    /** What went wrong with the voice, under the words. */
    after?: string;
}

const OFF: TalkState = { on: false, where: 'panel', phase: 'starting', muted: false, ending: false, phrase: false, spoken: false };

/** The words and the person's part of the phrase going on: the ear tells each piece once. */
let words: CallWords | undefined;
let spoken = false;

function appPhrase(): TalkState {
    const now = appVoice()?.state.state;
    if (!now || now === 'quiet') {
        words = undefined;
        spoken = false;
        return OFF;
    }
    const last = appVoiceLast();
    const heard = last?.heard ?? last?.parked;
    if (now === 'listening' || now === 'recognizing') spoken = true;
    if (now === 'speaking' && last?.saying) words = { who: 'divi', text: last.saying };
    else if (last?.shown) words = { who: 'divi', text: last.shown };
    else if (heard) words = { who: 'you', text: heard };
    else if (now === 'listening') words = undefined;
    // The window after an answer keeps its words: the question waits there.
    const phase: CallPhase = now === 'window' ? 'listening' : now;
    return { ...OFF, on: true, where: 'app', phase, part: appVoice()?.state.part, phrase: true, spoken, words };
}

function panelPhrase(): TalkState {
    const message = stripNow();
    if (message?.kind !== 'listen' && message?.kind !== 'answer') return OFF;
    const phase: CallPhase = micOn() ? 'listening' : answering() ? (answerSpeaking() ? 'speaking' : 'thinking') : message.kind === 'answer' ? 'said' : 'recognizing';
    return { ...OFF, on: true, phase, phrase: true, spoken: true, words: stripWords(message), after: message.after };
}

/** What stands now: the call, a phrase, or nothing. */
export function talkNow(): TalkState {
    const call = callNow();
    if (call.on) return { ...call, phrase: false, spoken: true };
    // Ended here, and the ear has not said so yet: nothing of the talk is shown.
    if (call.ending) return OFF;
    return appVoiceHere() ? appPhrase() : panelPhrase();
}

const same = (a: TalkState, b: TalkState): boolean =>
    a.on === b.on &&
    a.phrase === b.phrase &&
    a.spoken === b.spoken &&
    a.phase === b.phase &&
    a.muted === b.muted &&
    a.part === b.part &&
    a.after === b.after &&
    a.words?.who === b.words?.who &&
    a.words?.text === b.words?.text;

export function useTalk(): TalkState {
    const [now, setNow] = useState(talkNow);
    useEffect(() => {
        // The level comes many times a second: drawn again only when what it says changes.
        const read = () => {
            const next = talkNow();
            setNow((was) => (same(was, next) ? was : next));
        };
        read();
        const offs = [onCall(read), onAppVoice(read), onStrip(read), onMic(read), onAnswering(read)];
        return () => offs.forEach((off) => off());
    }, []);
    return now;
}

/** How loud the person speaks now, 0…1, in a call or a phrase. */
export function talkLevel(): number {
    if (callNow().on) return callLevel();
    if (appVoiceHere()) return appVoiceLast()?.level ?? 0;
    return micOn() ? micLevel() : 0;
}

/** The cross: a call ends whole, a phrase and its answer stop. */
export function endTalk(): void {
    if (callNow().on) return endCall();
    if (appVoiceHere()) return void api.voiceStop().catch(() => undefined);
    cancelListening();
    stopAnswer();
    hideStrip();
}

/** A tap on the face: what is said goes now; an answer thought or said stops. */
export function tapTalkFace(): void {
    if (callNow().on) return tapCallFace();
    const { phase } = talkNow();
    if (phase !== 'listening') return phase === 'recognizing' ? undefined : endTalk();
    if (appVoiceHere()) pressAppVoice();
    else finishNow();
}

// ─── The key «Сказать» where the panel hears it itself ───

/** Down longer than this is a hold (the ear's `HOLD_MS`). */
const HOLD_MS = 300;
/** What the press found: a call standing, a phrase it began, or one it ended. */
let pressed: 'call' | 'began' | 'ended' | null = null;

const listening = (): boolean => (appVoiceHere() ? talkNow().phase === 'listening' && talkNow().on : micOn());

export function pressTalkKey(): void {
    if (callNow().on) {
        pressed = 'call';
        return;
    }
    pressed = listening() ? 'ended' : 'began';
    toggleListening();
}

/** Let go: a tap begins the call or ends the one that stood; a hold was one phrase, which goes now. */
export function releaseTalkKey(heldMs: number, begin: () => void = () => void startCall()): void {
    const was = pressed;
    pressed = null;
    const tap = heldMs < HOLD_MS;
    if (was === 'call' && tap) endCall();
    if (was !== 'began') return;
    if (tap) begin();
    else if (listening()) toggleListening();
}

/** The key was a part of a letter or a shortcut: the phrase its press began is dropped, a call goes on. */
export function dropTalkKey(): void {
    const was = pressed;
    pressed = null;
    if (was !== 'began' || !listening()) return;
    if (appVoiceHere()) void api.voiceStop().catch(() => undefined);
    else cancelListening();
}
