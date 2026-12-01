// Клавиша «Сказать» на шаге «Первая фраза» (владелец, 28.11): не одна закреплённая, а выбор из готовых сочетаний и
// своё — нажатием прямо здесь, как в «Настройках» → «Слух». Занята другой программой (Raycast, ChatGPT держат ⌥Пробел) —
// это видно сразу, и тут же можно взять другую.

import type { ComponentChildren } from 'preact';
import { useEffect, useState } from 'preact/hooks';

import { api, problemOf } from '../../api';
import { tr } from '../../i18n';
import { keyName, readAppVoice, useAppVoice } from '../../voice/app-voice';
import {
    DEFAULT_TALK_KEY,
    keyLabel,
    keyOf,
    same,
    setChoosingTalkKey,
    setTalkKey,
    useTalkKeyChoice,
    type TalkKey,
} from '../../voice/talk-key';

/** Готовые сочетания: обычное и два, свободные на Mac из коробки. Любое другое — «Своя». */
const PRESETS: TalkKey[] = [
    DEFAULT_TALK_KEY,
    { code: 'Space', alt: true, ctrl: false, meta: false, shift: true },
    { code: 'Space', alt: false, ctrl: false, meta: true, shift: true },
];

/** Клавиши-колпачки и строка под ними; `children` — то, что стоит в ряду после них («или» и «Сказать»). */
export function KeyPicker({ children }: { children?: ComponentChildren }) {
    const t = tr.onbComputer.hello;
    const key = useTalkKeyChoice();
    const voice = useAppVoice();
    // С ухом приложения клавиша работает во всех программах: её ставит в системе приложение, шлюз её помнит.
    const everywhere = !!voice?.port && voice.here;
    const [waiting, setWaiting] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const choose = (next: TalkKey) => {
        setProblem(null);
        if (everywhere) {
            const name = keyName(next);
            if (!name) return setProblem(tr.voiceInput.keyNotGlobal);
            void api
                .setTalkVoice({ key: name })
                .then(() => readAppVoice())
                .catch((error) => setProblem(problemOf(error)));
        }
        setTalkKey(next);
    };
    useEffect(() => {
        if (!waiting) return;
        setChoosingTalkKey(true);
        const onKey = (event: KeyboardEvent) => {
            event.preventDefault();
            event.stopPropagation();
            if (event.code === 'Escape') return setWaiting(false);
            const next = keyOf(event);
            if (!next) return;
            if ('problem' in next) return setProblem(next.problem);
            choose(next);
            setWaiting(false);
        };
        window.addEventListener('keydown', onKey, true);
        return () => {
            window.removeEventListener('keydown', onKey, true);
            setChoosingTalkKey(false);
        };
    }, [waiting]);
    const own = !PRESETS.some((preset) => same(preset, key));
    const taken = everywhere && !!voice?.keyTaken;
    const note = problem ?? (taken ? tr.voiceInput.keyTaken : waiting ? tr.voiceInput.keyPressSub : t.keyHint);
    return (
        <>
            <div class="oc-key">
                <div class="oc-keys" role="radiogroup" aria-label={tr.voiceInput.keyTitle}>
                    {PRESETS.map((preset) => {
                        const on = !waiting && same(preset, key);
                        return (
                            <button
                                key={keyLabel(preset)}
                                type="button"
                                role="radio"
                                aria-checked={on}
                                class={`oc-keycap${on ? ' on' : ''}${on && taken ? ' is-taken' : ''}`}
                                onClick={() => {
                                    setWaiting(false);
                                    choose(preset);
                                }}
                            >
                                {keyLabel(preset)}
                            </button>
                        );
                    })}
                    <button
                        type="button"
                        role="radio"
                        aria-checked={waiting || own}
                        class={`oc-keycap is-own${waiting || own ? ' on' : ''}${waiting ? ' is-waiting' : ''}${own && taken ? ' is-taken' : ''}`}
                        onClick={() => {
                            setProblem(null);
                            setWaiting(!waiting);
                        }}
                    >
                        {waiting ? t.keyPress : own ? keyLabel(key) : t.keyOwn}
                    </button>
                </div>
                {children}
            </div>
            <p class={`small oc-keys-note${problem || taken ? ' is-problem' : ''}`} role={problem || taken ? 'alert' : 'status'}>
                {note}
            </p>
        </>
    );
}
