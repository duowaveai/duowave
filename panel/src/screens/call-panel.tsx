// The call as the phone shows it (owner, 22.12: «звонок должен быть такой же, как в телефоне»; its ChatVoice.kt): DiVi
// with her waves on both sides, what is heard and answered under her, the microphone's switch and the end. In the chat
// she stands over the line, which stays for typing, and the buttons stand beside it; on every other place the same is a
// panel over the dock, for as long as the call goes on. One press of the cross ends the call whole (voice/call.ts).
//
// One phrase stands here too (voice/phrase.ts; the owner, 22.12: «рация и созвон — разные вещи»): the same face with the
// walkie-talkie's mark instead of the handset's, and no microphone's switch, as it ends by itself.

import { useEffect, useLayoutEffect, useRef, useState } from 'preact/hooks';

import type { MoodId } from '@duowave/mascot';
import { type DiviMark, type DiviState, mountDivi } from '@duowave/mascot/mark';

import { can, type TalkAt } from '../api';
import { goPlace, openProject } from '../chat/state';
import { taskTab } from '../chat/task';
import { LookFace } from '../face/look-face';
import { useFaceAvatar, useFaceLook } from '../face/state';
import { tr } from '../i18n';
import { KCall, KClose, KMic, KMicOff, KWalkie } from '../kit/icons';
import { TalkDots, type TalkLook } from '../kit/voice-wave';
import { usePanel } from '../shell/context';
import { useMediaUrl } from '../ui/media';
import { SCREEN_NAME } from '../voice/touch';
import { type CallPhase, type CallState, callNow, startCall, toggleCallMute } from '../voice/call';
import { type TalkState, endTalk, talkLevel, tapTalkFace, useTalk } from '../voice/phrase';
import { showStrip } from '../voice/strip';

/** Whose line began the call: a task's, a project's, the general chat's. The words over the dock bring the person there. */
let began: TalkAt = {};

/** The line of this chat or this task begins a call. */
export function callBeganIn(at: TalkAt = {}): void {
    began = at;
}

/** A call outside the chat's line: the desk's button, a tap of the key. What stopped it is said on the pill. */
export function beginCall(): void {
    callBeganIn();
    void startCall().then(() => {
        const { problem } = callNow();
        if (problem) showStrip({ kind: 'note', head: tr.voice.failedHead, text: problem }, 6000);
    });
}

// The chat's line shows the call itself: while one stands, the panel over the dock does not.
let lines = 0;
const watchers = new Set<() => void>();
const tellLines = (by: number): void => {
    lines += by;
    for (const watcher of [...watchers]) watcher();
};

/** The chat's line is on screen and shows the call. */
export function useCallInLine(): void {
    useLayoutEffect(() => {
        tellLines(1);
        return () => tellLines(-1);
    }, []);
}

const phaseWords = (phase: CallPhase): string => {
    const t = tr.chat;
    switch (phase) {
        case 'starting':
            return t.callStarting;
        case 'listening':
            return t.callListening;
        case 'recognizing':
            return t.callRecognizing;
        case 'thinking':
            return t.callThinking;
        case 'speaking':
            return t.callSpeaking;
        case 'said':
            return tr.voice.answer;
        case 'muted':
            return t.callMuted;
    }
};

/** What stands under DiVi: the words of this moment, else what she does. Words of the turn before are not this one's. */
function lineOf(call: TalkState): { text: string; quiet: boolean } {
    const said = call.words;
    // A phrase's words are always its own: a question stays while its answer is waited for.
    const now =
        said &&
        (call.phrase ||
            said.who === 'note' ||
            (said.who === 'divi' && call.phase === 'speaking') ||
            (said.who === 'you' && (call.phase === 'listening' || call.phase === 'recognizing' || call.phase === 'thinking')));
    if (now) return { text: said.text, quiet: said.who === 'note' };
    const whose = call.part ? SCREEN_NAME : call.phrase && call.spoken ? tr.chat.phraseName : '';
    return { text: [whose, phaseWords(call.phase)].filter(Boolean).join(' · '), quiet: true };
}

const MARK: Record<CallPhase, DiviState> = { starting: 'think', listening: 'listen', recognizing: 'think', thinking: 'think', speaking: 'speak', said: 'idle', muted: 'idle' };
const MOOD: Record<CallPhase, MoodId> = { starting: 'think', listening: 'listen', recognizing: 'think', thinking: 'think', speaking: 'speak', said: 'idle', muted: 'idle' };
const DOTS: Record<CallPhase, TalkLook> = { starting: 'think', listening: 'listen', recognizing: 'think', thinking: 'think', speaking: 'speak', said: 'idle', muted: 'idle' };

/** DiVi of the call: her eyes grow with the voice she hears. A character with its own picture grows a little whole. */
function CallFace({ phase }: { phase: CallPhase }) {
    const look = useFaceLook(can('station.view'));
    const avatar = useFaceAvatar(can('station.view'));
    const picture = useMediaUrl(look ? null : avatar);
    const box = useRef<HTMLSpanElement>(null);
    const host = useRef<HTMLSpanElement>(null);
    const mark = useRef<DiviMark | null>(null);
    const state = MARK[phase];
    useLayoutEffect(() => {
        if (look || picture || !host.current) return;
        const made = mountDivi(host.current, { state });
        mark.current = made;
        return () => {
            made.destroy();
            mark.current = null;
        };
    }, [look, picture]);
    useEffect(() => mark.current?.state(state), [state]);
    useEffect(() => {
        if (phase !== 'listening') return;
        let eased = 0;
        let last = 0;
        let frame = requestAnimationFrame(function next(now) {
            frame = requestAnimationFrame(next);
            const heard = talkLevel();
            eased += (heard - eased) * Math.min(1, (last ? (now - last) / 1000 : 0) * (heard > eased ? 24 : 9));
            last = now;
            mark.current?.level(eased);
            box.current?.style.setProperty('--loud', eased.toFixed(3));
        });
        return () => {
            cancelAnimationFrame(frame);
            mark.current?.level(0);
            box.current?.style.setProperty('--loud', '0');
        };
    }, [phase, look, picture]);
    // DiVi has a box of her own: the one that comes in her place, once it is known who answers, finds the place empty.
    return (
        <span ref={box} class={`k-talk-divi${picture ? ' is-picture' : look ? ' is-look' : ''}`} aria-hidden="true">
            {look ? <LookFace look={look} mood={MOOD[phase]} size={56} /> : picture ? <img src={picture} alt="" /> : <span ref={host} class="k-talk-mark-box" />}
        </span>
    );
}

/** DiVi, her waves and the line under her. A tap on her sends what is said now or stops the answer. */
export function CallStage({ call, onWords }: { call: TalkState; onWords?: () => void }) {
    const t = tr.chat;
    const tap = call.phase === 'listening' ? t.callFaceSend : call.phase === 'thinking' || call.phase === 'speaking' ? t.callFaceStop : phaseWords(call.phase);
    const line = lineOf(call);
    const words = <span class={`k-talk-words${line.quiet ? ' is-quiet' : ''}`}>{line.text}</span>;
    return (
        <div class={`k-talk is-${call.phase}`} role="group" aria-label={call.phrase ? t.phraseLabel : t.callLabel}>
            <button type="button" class="k-talk-face" aria-label={tap} title={tap} onClick={tapTalkFace}>
                <TalkDots side="left" look={DOTS[call.phase]} level={talkLevel} />
                <span class="k-talk-who">
                    <CallFace phase={call.phase} />
                    {call.spoken && <span class={`k-talk-mark${call.phrase ? '' : ' is-call'}`}>{call.phrase ? <KWalkie size={15} /> : <KCall size={12} />}</span>}
                </span>
                <TalkDots side="right" look={DOTS[call.phase]} level={talkLevel} />
            </button>
            {onWords ? (
                <button type="button" class="k-talk-line" title={t.callBack} aria-label={`${line.text}. ${t.callBack}`} onClick={onWords}>
                    {words}
                </button>
            ) : (
                <p class="k-talk-line">{words}</p>
            )}
            {call.after && <p class="k-talk-after">{call.after}</p>}
            {/* What she does, for a screen reader: the words themselves change too often to be read out. */}
            <span class="k-hide" role="status">
                {phaseWords(call.phase)}
            </span>
        </div>
    );
}

/** «Выключить микрофон»: off, it stands out in ink, so it is seen at a glance. */
export function CallMute({ call }: { call: CallState }) {
    const t = tr.chat;
    const label = call.muted ? t.callUnmute : t.callMute;
    return (
        <button type="button" class={`k-talk-btn${call.muted ? ' is-off' : ''}`} aria-label={label} title={label} onClick={toggleCallMute}>
            {call.muted ? <KMicOff size={20} /> : <KMic size={20} />}
        </button>
    );
}

export function CallEnd({ call }: { call: TalkState }) {
    const t = tr.chat;
    const label = call.phrase ? t.phraseEnd : t.callEnd;
    return (
        <button type="button" class="k-talk-btn is-end" aria-label={label} title={label} onClick={endTalk}>
            <KClose size={20} />
        </button>
    );
}

/** Whether a line to talk in stands on screen: what is said and answered shows in its talk already. */
export function useLineShown(): boolean {
    const [shown, setShown] = useState(() => lines > 0);
    useLayoutEffect(() => {
        const watcher = () => setShown(lines > 0);
        watcher();
        watchers.add(watcher);
        return () => void watchers.delete(watcher);
    }, []);
    return shown;
}

/** The call over the dock, on every place without a line to talk in. */
export function CallPanel() {
    const panel = usePanel();
    const call = useTalk();
    const inLine = useLineShown();
    if (!call.on || inLine) return null;
    const back = () => (began.task ? panel.go('tasks', taskTab(began.task)) : began.thread ? openProject(began.thread) : goPlace('chat'));
    return (
        <div class="k-talk-panel">
            {call.phrase ? <span class="k-talk-gap" /> : <CallMute call={call} />}
            <CallStage call={call} onWords={back} />
            <CallEnd call={call} />
        </div>
    );
}
