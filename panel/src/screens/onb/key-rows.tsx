// The two keys of the first steps with their «Изменить» (docs/plans/onboarding-simple.md): what a short press and a
// held one do, and the ready keys with «Своя» in a small list right under the key, so nobody leaves the screen for it.
// The rows themselves are onb/key-picker.tsx: talk and dictation never share a key.

import type { ComponentChildren } from 'preact';
import { useEffect, useRef, useState } from 'preact/hooks';

import { problemOf } from '../../api';
import { tr } from '../../i18n';
import { KCall, KWalkie } from '../../kit/icons';
import { Button, Kbd, Toggle } from '../../kit/parts';
import { dictationKeyLabel, saveDictation, useDictation } from '../../voice/dictation';
import { keysClash } from '../../voice/key-clash';
import { keyLabel, useTalkKeyChoice } from '../../voice/talk-key';
import { KeyAccess } from '../voice-input';
import { DictationKeys, KeyPicker, freeKeyFor } from './key-picker';
import '../../ui/onb-steps.css';

/** «Изменить» and its list, above the button when it stands low on the screen; a press elsewhere closes it. */
function Change({ title, up = false, children }: { title: string; up?: boolean; children: ComponentChildren }) {
    const [open, setOpen] = useState(false);
    const box = useRef<HTMLSpanElement>(null);
    useEffect(() => {
        if (!open) return;
        const away = (event: PointerEvent) => !box.current?.contains(event.target as Node) && setOpen(false);
        document.addEventListener('pointerdown', away, true);
        return () => document.removeEventListener('pointerdown', away, true);
    }, [open]);
    return (
        <span ref={box} class="os-change">
            <Button size="sm" kind="ghost" aria-expanded={open} onClick={() => setOpen(!open)}>
                {tr.onbSteps.change}
            </Button>
            {open && (
                <span class={`os-pop${up ? ' is-up' : ''}`} role="dialog" aria-label={title}>
                    <b>{title}</b>
                    {children}
                </span>
            )}
        </span>
    );
}

/** The talk key: a press starts a call, a hold is a walkie-talkie. */
export function TalkKeyRows() {
    const t = tr.onbSteps.phrase;
    const name = keyLabel(useTalkKeyChoice());
    return (
        <div class="os-keys">
            <div class="os-keys-head">
                <span>{t.talkKey}</span>
                <Change title={t.talkKey}>
                    <KeyPicker />
                </Change>
            </div>
            {(
                [
                    [<KCall size={20} />, t.press, t.pressSub],
                    [<KWalkie size={20} />, t.hold, t.holdSub],
                ] as const
            ).map(([icon, verb, sub]) => (
                <div key={verb} class="os-way-row">
                    <span class="os-way-ico" aria-hidden="true">
                        {icon}
                    </span>
                    <span>
                        <b>
                            {verb} <Kbd>{name}</Kbd>
                        </b>
                        <span class="k-sub">{sub}</span>
                    </span>
                </div>
            ))}
            <KeyAccess small />
        </div>
    );
}

/** Turn dictation on or off; over the talk key it takes a free one by itself. */
export function useDictationSwitch() {
    const dictation = useDictation();
    const talk = useTalkKeyChoice();
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const turn = (on: boolean) => {
        const chosen = dictation?.settings.key ?? '';
        const free = on && dictation && keysClash(talk, chosen) ? freeKeyFor(talk, chosen, dictation.os) : chosen;
        setBusy(true);
        setProblem(null);
        saveDictation(free !== chosen ? { on, key: free } : { on })
            .catch((error) => setProblem(problemOf(error)))
            .finally(() => setBusy(false));
    };
    return { dictation, on: !!dictation?.settings.on, busy, problem, turn };
}

/** Dictation's card on the phrase screen: its switch, its key and what it does. Nothing where dictation cannot be. */
export function DictationCard({ near }: { near: boolean }) {
    const t = tr.onbSteps.phrase;
    const { dictation, on, busy, problem, turn } = useDictationSwitch();
    if (!dictation?.app) return null;
    return (
        <div class="os-dict">
            <div class="os-keys-head">
                <b>{t.dictation}</b>
                <Toggle checked={on} label={t.dictation} busy={busy} onChange={turn} />
            </div>
            {on && (
                <div class="os-keys-head">
                    <Kbd>{dictationKeyLabel(dictation.settings.key, dictation.os)}</Kbd>
                    <Change title={t.dictationKey} up>
                        <DictationKeys />
                    </Change>
                </div>
            )}
            <span class="k-sub">{near ? t.dictationNear : t.dictationSub}</span>
            {problem && (
                <p class="k-sub onb-problem" role="alert">
                    {problem}
                </p>
            )}
        </div>
    );
}
