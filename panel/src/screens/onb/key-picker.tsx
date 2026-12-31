// Клавиша «Сказать» (владелец, 28.11): не одна закреплённая, а выбор из готовых сочетаний и своё — нажатием прямо здесь,
// как в «Настройках» → «Слух». Занята другой программой (Raycast, ChatGPT держат ⌥Пробел) — это видно сразу, и тут же
// можно взять другую.
//
// Talk and dictation never share a key (decision 33, variant А): in each row the key the other one holds is greyed and
// cannot be pressed, with «у разговора» or «у диктовки» under it. The clash itself is voice/key-clash.ts.

import type { ComponentChildren } from 'preact';
import { useEffect, useState } from 'preact/hooks';

import { api, problemOf } from '../../api';
import { tr } from '../../i18n';
import { readAppVoice, useAppVoice } from '../../voice/app-voice';
import { dictationKeyLabel, pauseDictationKey, saveDictation, useDictation } from '../../voice/dictation';
import { defaultKey, keyFromPress, sameKey, type DictationOs } from '../../voice/dictation-model';
import { keysClash } from '../../voice/key-clash';
import { macKeyboard, ownOs } from '../../device-word';
import {
    SPARE_TALK_KEY,
    keyLabel,
    keyName,
    loneKey,
    recordTalkKey,
    same,
    setChoosingTalkKey,
    setTalkKey,
    useTalkKeyChoice,
    type TalkKey,
} from '../../voice/talk-key';
import '../../ui/onb-computer.css';
import '../../ui/onb-access.css';

/** Готовые сочетания: обычное и два, свободные на Mac из коробки. */
const COMBINATIONS: TalkKey[] = [
    SPARE_TALK_KEY,
    { code: 'Space', alt: true, ctrl: false, meta: false, shift: true },
    { code: 'Space', alt: false, ctrl: false, meta: true, shift: true },
];

/** The talk's keys: on a Mac the right ⌥ first, the usual one (owner, 26.12), and ⌥Пробел is left to dictation (28.12).
 * Any other is «Своя». */
const PRESETS: TalkKey[] = macKeyboard() ? [loneKey('AltRight'), COMBINATIONS[1], COMBINATIONS[2]] : COMBINATIONS;

/** A talk key spelled as the dictation's keys are («Alt+Shift+Space»); a modifier alone stays in the settings. */
function asDictationKey(key: TalkKey): string | null {
    const pressed = keyFromPress({ code: key.code, ctrlKey: key.ctrl, altKey: key.alt, shiftKey: key.shift, metaKey: key.meta });
    return pressed && 'key' in pressed ? pressed.key : null;
}

/** The dictation's ready keys: the talk row's ones in the same order (a greyed key stands under the chosen one), and the
 * dictation's usual key when it is not among them. */
export function dictationPresets(os: DictationOs): string[] {
    const keys = COMBINATIONS.map(asDictationKey).filter((key): key is string => !!key);
    const usual = defaultKey(os);
    return keys.some((key) => sameKey(key, usual)) ? keys : [...keys, usual];
}

/** The key dictation switches on with: the one it has unless talk holds it, then its usual one, then the first free one. */
export function freeKeyFor(talk: TalkKey, chosen: string, os: DictationOs): string {
    if (!keysClash(talk, chosen)) return chosen;
    return [defaultKey(os), ...dictationPresets(os)].find((key) => !keysClash(talk, key)) ?? chosen;
}

/** A key of a row: chosen, free, or held by the other one (greyed, with whose it is under its name). */
function Keycap({
    label,
    on,
    other,
    taken,
    own,
    waiting,
    onClick,
}: {
    label: ComponentChildren;
    on: boolean;
    /** Whose key it is: «у разговора», «у диктовки». */
    other?: { short: string; hint: string } | null;
    taken?: boolean;
    own?: boolean;
    waiting?: boolean;
    onClick: () => void;
}) {
    return (
        <button
            type="button"
            role="radio"
            aria-checked={on}
            disabled={!!other}
            title={other?.hint}
            class={`oc-keycap${on ? ' on' : ''}${own ? ' is-own' : ''}${waiting ? ' is-waiting' : ''}${taken ? ' is-taken' : ''}${other ? ' is-other' : ''}`}
            onClick={onClick}
        >
            <span class="oa-keycap-name">{label}</span>
            {other && <small class="oa-keycap-at">{other.short}</small>}
        </button>
    );
}

/** Клавиши-колпачки и строка под ними; `children` — то, что стоит в ряду после них («или» и «Сказать»). */
export function KeyPicker({ children }: { children?: ComponentChildren }) {
    const t = tr.onbComputer.hello;
    const key = useTalkKeyChoice();
    const voice = useAppVoice();
    const dictation = useDictation();
    // С ухом приложения клавиша работает во всех программах: её ставит в системе приложение, шлюз её помнит.
    const everywhere = !!voice?.port && voice.here;
    const [waiting, setWaiting] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const dictationKey = dictation?.settings.on ? dictation.settings.key : null;
    const choose = (next: TalkKey) => {
        setProblem(null);
        // The dictation's key is not the talk key too: refused before the system is asked (it would say «занята»).
        if (dictationKey && keysClash(next, dictationKey)) return setProblem(tr.voiceInput.keyDictation);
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
        return recordTalkKey({
            picked: (next) => {
                choose(next);
                setWaiting(false);
            },
            problem: setProblem,
            cancel: () => setWaiting(false),
        });
    }, [waiting]);
    const own = !PRESETS.some((preset) => same(preset, key));
    const taken = everywhere && !!voice?.keyTaken;
    const held = { short: t.atDictation, hint: t.atDictationHint };
    const note = problem ?? (taken ? tr.voiceInput.keyTaken : waiting ? tr.voiceInput.keyPressSub : null);
    return (
        <>
            <div class="oc-key">
                <div class="oc-keys" role="radiogroup" aria-label={tr.voiceInput.keyTitle}>
                    {PRESETS.map((preset) => {
                        const on = !waiting && same(preset, key);
                        return (
                            <Keycap
                                key={keyLabel(preset)}
                                label={keyLabel(preset)}
                                on={on}
                                taken={on && taken}
                                other={!on && dictationKey && keysClash(preset, dictationKey) ? held : null}
                                onClick={() => {
                                    setWaiting(false);
                                    choose(preset);
                                }}
                            />
                        );
                    })}
                    <Keycap
                        label={waiting ? t.keyPress : own ? keyLabel(key) : t.keyOwn}
                        on={waiting || own}
                        own
                        waiting={waiting}
                        taken={own && taken}
                        onClick={() => {
                            setProblem(null);
                            setWaiting(!waiting);
                        }}
                    />
                </div>
                {children}
            </div>
            {note && (
                <p class={`small oc-keys-note${problem || taken ? ' is-problem' : ''}`} role={problem || taken ? 'alert' : 'status'}>
                    {note}
                </p>
            )}
        </>
    );
}

/** How often the key's rest is asked again while a press is awaited (the gateway ends a rest by itself after a minute). */
const PAUSE_EVERY_MS = 20_000;

/**
 * The dictation's keys, under its switch on «Доступы»: the talk row's keys in the same places, the talk key greyed with
 * «у разговора», and «Своя» recorded by pressing it (as in «Настройки» → «Диктовка»: the key set now rests meanwhile).
 * A modifier alone (fn, right ⌥) is chosen in the settings; one chosen there shows here as «Своя».
 */
export function DictationKeys() {
    const t = tr.onbComputer.hello;
    const td = tr.dictation;
    const dictation = useDictation();
    const talk = useTalkKeyChoice();
    const [waiting, setWaiting] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const os = dictation?.os ?? ownOs();
    const mac = os === 'mac';
    const chosen = dictation?.settings.key ?? defaultKey(os);
    const pick = (next: string) => {
        setProblem(null);
        if (keysClash(talk, next)) return setProblem(td.keyTalk);
        saveDictation({ key: next }).catch((error) => setProblem(problemOf(error)));
    };
    useEffect(() => {
        if (!waiting) return;
        setChoosingTalkKey(true);
        void pauseDictationKey(true);
        const again = window.setInterval(() => void pauseDictationKey(true), PAUSE_EVERY_MS);
        const away = () => setWaiting(false);
        const onKey = (event: KeyboardEvent) => {
            event.preventDefault();
            event.stopPropagation();
            if (event.code === 'Escape') return setWaiting(false);
            const next = keyFromPress(event);
            if (!next) return;
            if ('problem' in next) {
                if (next.problem === 'editing') return setProblem(td.keyEditing(dictationKeyLabel(next.pressed, os)));
                return setProblem(next.problem === 'types' ? td.keyTypes(mac) : td.keyUnknown);
            }
            setWaiting(false);
            pick(next.key);
        };
        window.addEventListener('keydown', onKey, true);
        window.addEventListener('blur', away);
        return () => {
            window.clearInterval(again);
            window.removeEventListener('keydown', onKey, true);
            window.removeEventListener('blur', away);
            setChoosingTalkKey(false);
            void pauseDictationKey(false);
        };
    }, [waiting]);
    if (!dictation) return null;
    const presets = dictationPresets(os);
    const own = !presets.some((key) => sameKey(key, chosen));
    const held = { short: t.atTalk, hint: t.atTalkHint };
    const problemNow = problem ?? dictation.keyProblem ?? null;
    return (
        <>
            <div class="oc-keys" role="radiogroup" aria-label={td.keyTitle}>
                {presets.map((key) => {
                    const on = !waiting && sameKey(key, chosen);
                    return (
                        <Keycap
                            key={key}
                            label={dictationKeyLabel(key, os)}
                            on={on}
                            other={!on && keysClash(talk, key) ? held : null}
                            onClick={() => {
                                setWaiting(false);
                                pick(key);
                            }}
                        />
                    );
                })}
                <Keycap
                    label={waiting ? td.keyPress : own ? dictationKeyLabel(chosen, os) : t.keyOwn}
                    on={waiting || own}
                    own
                    waiting={waiting}
                    onClick={() => {
                        setProblem(null);
                        setWaiting(!waiting);
                    }}
                />
            </div>
            {problemNow && (
                <p class="small oc-keys-note is-problem" role="alert">
                    {problemNow}
                </p>
            )}
        </>
    );
}
