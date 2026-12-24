// The two voice buttons of the chat's line and what they turn the line into (docs/plans/simpler-hub.md, stage 1,
// decisions 7–9; the look of 22.12 follows the phone's app): dictation grows the field into a card with the words on
// top and «Отменить», the wave, «Готово», «Отправить» under them; the lime call begins a talk, shown by its own panel
// (screens/call-panel.tsx).

import { useLayoutEffect, useRef } from 'preact/hooks';

import type { TalkAt } from '../api';
import { tr } from '../i18n';
import { IconButton } from '../kit/parts';
import { KCall, KClose, KMic, KSend, KStop } from '../kit/icons';
import { DictationWave } from '../kit/voice-wave';
import { startCall, useCall } from '../voice/call';
import type { FieldDictationState } from '../voice/field-dictation';
import { callBeganIn } from './call-panel';

/** The field as a dictation card: what the field had and the words so far, and under them the wave and its buttons. */
export function DictationCard({
    before,
    state,
    finishing,
    onCancel,
    onDone,
    onSend,
}: {
    /** The field's own words: the dictated ones go after them. */
    before: string;
    state: FieldDictationState;
    /** «Готово» or «Отправить» pressed: the last piece is being heard. */
    finishing: boolean;
    onCancel: () => void;
    onDone: () => void;
    onSend: () => void;
}) {
    const t = tr.chat;
    const failed = state.phase === 'failed';
    const words = [before.trim(), state.text].filter(Boolean).join(' ');
    const level = useRef(0);
    level.current = state.phase === 'listening' ? state.level : 0;
    // A long dictation keeps its newest line in view.
    const box = useRef<HTMLParagraphElement>(null);
    useLayoutEffect(() => {
        const node = box.current;
        if (node) node.scrollTop = node.scrollHeight;
    }, [words]);
    return (
        <div class={`k-dict${failed ? ' is-failed' : ''}`} role="group" aria-label={t.dictationLabel}>
            <p ref={box} class={`k-dict-text${words && !failed ? '' : ' is-hint'}`} role="status">
                {failed ? state.problem : words || t.dictationListening}
                {/* A piece said and not heard yet: its words are on the way. */}
                {!failed && !finishing && state.pending > 0 && <span class="k-dict-more" aria-hidden="true" />}
            </p>
            <div class="k-dict-row">
                <button type="button" class="k-dict-btn" aria-label={t.dictationCancel} title={t.dictationCancel} onClick={onCancel}>
                    <KClose size={18} />
                </button>
                {finishing || failed ? <span class="k-dict-said">{finishing ? t.dictationRecognizing : ''}</span> : <DictationWave level={() => level.current} />}
                {!failed && (
                    <>
                        <button type="button" class="k-dict-btn is-stop" aria-label={t.dictationDone} title={t.dictationDone} disabled={finishing} onClick={onDone}>
                            <KStop size={18} />
                        </button>
                        <button type="button" class="k-dict-btn is-ink" aria-label={t.dictationSend} title={t.dictationSend} disabled={finishing} onClick={onSend}>
                            <KSend size={18} />
                        </button>
                    </>
                )}
            </div>
        </div>
    );
}

/** The two voice buttons of the line: the microphone (dictation) and, while the field is empty, the lime call. */
export function LineVoiceButtons({ empty, onDictate, at }: { empty: boolean; onDictate: () => void; at: TalkAt }) {
    const t = tr.chat;
    const call = useCall();
    return (
        <>
            <IconButton label={t.dictate} title={t.dictate} icon={KMic} kind="plain" onClick={onDictate} />
            {empty && (
                <button
                    type="button"
                    class="k-call-start"
                    aria-label={t.callStart}
                    title={call.problem ?? t.callStart}
                    onClick={() => {
                        callBeganIn(at);
                        void startCall();
                    }}
                >
                    <KCall size={18} />
                </button>
            )}
        </>
    );
}
