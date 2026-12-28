// «Как это работает» (owner, 22.12: «какую-то простую анимацию, показать, как это работает, как ScreenWave»): one small
// moving picture on top of «Память», «Разговор», «Диктовка», «Заметки встреч» and «Агент». A short story of three steps in a loop,
// all of it CSS (kit/areas/how-example.css): each part appears at its step (`at-1`…`at-3`) and leaves at the loop's end.
// With «Уменьшить движение» the last step stands still. For a screen reader it is one picture with one sentence.

import type { ComponentChildren } from 'preact';

import { tr } from '../i18n';
import { KCheck, KMemory, KMic, KSpeaker } from '../kit/icons';
import { CharacterMark } from '../face/mark';
import { keyLabel, useTalkKeyChoice } from '../voice/talk-key';
import '../kit/areas/how-example.css';

export type HowKind = 'memory' | 'talk' | 'dictation' | 'meetings' | 'agent';

/** `speaker`: the hub is on a speaker, so a talk begins with a word to it, not with a key. */
export function HowExample({ kind, speaker = false }: { kind: HowKind; speaker?: boolean }) {
    const t = tr.one.how;
    const said = kind === 'talk' && speaker ? t.talk.saidSpeaker : t[kind].said;
    return (
        <figure class={`k-how is-${kind}`} role="img" aria-label={`${t.label}: ${said}`}>
            <div class="k-how-stage" aria-hidden="true">
                {kind === 'memory' && <MemoryScene />}
                {kind === 'talk' && <TalkScene speaker={speaker} />}
                {kind === 'dictation' && <DictationScene />}
                {kind === 'meetings' && <MeetingsScene />}
                {kind === 'agent' && <AgentScene />}
            </div>
            <span class="k-how-label" aria-hidden="true">
                {t.label}
            </span>
        </figure>
    );
}

/** A window of the picture: its dots and what is in it. */
function Win({ class: cls, children }: { class: string; children: ComponentChildren }) {
    return (
        <div class={`k-how-win ${cls}`}>
            <span class="k-how-win-dots" />
            {children}
        </div>
    );
}

/** Said in a talk → written into the memory → used in an answer days later. */
function MemoryScene() {
    const t = tr.one.how.memory;
    return (
        <>
            <span class="k-how-bubble is-you at-1">{t.you}</span>
            <div class="k-how-note at-2">
                <KMemory size={14} />
                <span>{t.note}</span>
            </div>
            <span class="k-how-bubble is-ask at-3">{t.ask}</span>
            <span class="k-how-bubble is-divi at-3 is-late">
                <CharacterMark size={16} />
                {t.answer}
            </span>
        </>
    );
}

/** The key pressed, the voice's wave, the question and the answer aloud. */
function TalkScene({ speaker }: { speaker: boolean }) {
    const t = tr.one.how.talk;
    const key = useTalkKeyChoice();
    return (
        <>
            <span class="k-how-bubble is-you at-1">{t.you}</span>
            {!speaker && <kbd class="k-how-key at-0">{keyLabel(key)}</kbd>}
            <span class="k-how-capsule">
                {speaker ? <KSpeaker size={13} /> : <KMic size={13} />}
                <Bars />
            </span>
            <span class="k-how-bubble is-divi at-3 is-late">
                <CharacterMark size={16} />
                {t.answer}
            </span>
        </>
    );
}

/** The voice's wave. */
function Bars() {
    return (
        <span class="k-how-bars">
            {Array.from({ length: 11 }, (_, index) => (
                <i key={index} style={{ animationDelay: `${(index * 137) % 700}ms` }} />
            ))}
        </span>
    );
}

/** The key held, the voice's wave, the words standing at the cursor of any program. */
function DictationScene() {
    const t = tr.one.how.dictation;
    return (
        <>
            <Win class="is-letter">
                <span class="k-how-gray" />
                <span class="k-how-typed">
                    <span class="k-how-typed-words">{t.words}</span>
                </span>
            </Win>
            <span class="k-how-capsule">
                <KMic size={13} />
                <Bars />
            </span>
        </>
    );
}

/** A call with its record going, who said what, and the notes once it ends. */
function MeetingsScene() {
    const t = tr.one.how.meetings;
    return (
        <>
            <Win class="is-call">
                <span class="k-how-rec" />
                <span class="k-how-face is-a" />
                <span class="k-how-face is-b" />
            </Win>
            <div class="k-how-lines">
                <span class="at-1">
                    <b class="is-a" />
                    {t.first}
                </span>
                <span class="at-2">
                    <b class="is-b" />
                    {t.second}
                </span>
            </div>
            <div class="k-how-paper at-3">
                <strong>{t.notes}</strong>
                <span>
                    <KCheck size={12} />
                    {t.result}
                </span>
            </div>
        </>
    );
}

/** A task given, its steps ticked off in the agent's own machine, the result back in the chat. */
function AgentScene() {
    const t = tr.one.how.agent;
    return (
        <>
            <span class="k-how-bubble is-you at-0">{t.task}</span>
            <Win class="is-machine">
                {[t.step1, t.step2, t.step3].map((step, index) => (
                    <span key={step} class={`k-how-step is-${index + 1}`}>
                        <i>
                            <KCheck size={10} />
                        </i>
                        {step}
                    </span>
                ))}
            </Win>
            <span class="k-how-bubble is-divi is-late at-3">
                <CharacterMark size={16} />
                {t.result}
            </span>
        </>
    );
}
