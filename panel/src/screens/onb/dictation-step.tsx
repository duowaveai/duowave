// «Начнём с диктовки» (docs/plans/onboarding-simple.md): the steps of a person who went on without a sign-in on this
// computer. Hearing is here already, so dictation works as soon as it is switched on (it is off until then, the owner,
// 28.12): its key, a field to try it in, and beside it the same
// sign-in as on «Привет», which brings the usual steps back.

import { useState } from 'preact/hooks';

import type { MachineView } from '../../api';
import { tr } from '../../i18n';
import { KApps, KMic, KTasks } from '../../kit/icons';
import { Button, Kbd } from '../../kit/parts';
import type { Permissions } from '../../ui/permissions';
import { dictationKeyLabel } from '../../voice/dictation';
import { useBrainConnect } from '../brain-connect';
import { AdvancedPhrase } from './first';
import { useDictationSwitch } from './key-rows';
import { useOnboarding, useStepNav } from './nav';
import { useOwnSignIn } from './own-sign-in';
import { PermsScreen, permRows, usePermsShown } from './perms';
import { SignInCard, type SignInWindow, SignInWindows, useSignedIn } from './sign-in-card';
import '../../ui/onb-steps.css';

export function DictationStep({ perms, machine }: { perms: Permissions; machine: MachineView | null }) {
    const [shown, setShown] = usePermsShown(true, perms);
    if (shown === null)
        return (
            <p class="small" role="status">
                {tr.onbSteps.hi.partGoing}
            </p>
        );
    if (shown) return <PermsScreen perms={perms} onDone={() => setShown(false)} />;
    return <Dictate machine={machine} onPerms={permRows(perms.view).length > 0 ? () => setShown(true) : undefined} />;
}

function Dictate({ machine, onPerms }: { machine: MachineView | null; onPerms?: () => void }) {
    const t = tr.onbSteps.dictation;
    const { signed } = useOnboarding();
    const { dictation, on, busy, problem, turn } = useDictationSwitch();
    const brain = useBrainConnect();
    const own = useOwnSignIn(!!brain.workingOn('duowave'));
    const [win, setWin] = useState<SignInWindow | null>(null);
    const [advanced, setAdvanced] = useState(false);
    const [text, setText] = useState('');
    const { acted } = useSignedIn(brain, () => {
        setWin(null);
        signed?.(true);
    });
    useStepNav({ advanced: () => setAdvanced(true), onBack: onPerms ? () => (onPerms(), false) : undefined }, [!!onPerms]);
    const marks = [
        [<KMic size={16} />, t.canDictate],
        [<KApps size={16} />, t.canApps],
        [<KTasks size={16} />, t.canRemind],
    ] as const;
    return (
        <div class="os-hi">
            <section class="os-hello">
                <h1>{t.title}</h1>
                <p class="os-lead">{on ? t.lead : t.leadOff}</p>
                {dictation?.app && (
                    <div class="os-card os-dictate">
                        {on ? (
                            <>
                                <p class="os-hold">
                                    <Kbd>{dictationKeyLabel(dictation.settings.key, dictation.os)}</Kbd>
                                    <span>{t.hold}</span>
                                </p>
                                <textarea
                                    aria-label={t.field}
                                    placeholder={t.placeholder}
                                    rows={3}
                                    value={text}
                                    autoFocus
                                    onInput={(event) => setText((event.target as HTMLTextAreaElement).value)}
                                />
                                <span class="k-sub">{t.long}</span>
                            </>
                        ) : (
                            <Button kind="dark" busy={busy} onClick={() => turn(true)}>
                                {t.turnOn}
                            </Button>
                        )}
                        {(problem ?? dictation.keyProblem) && (
                            <p class="k-sub onb-problem" role="alert">
                                {problem ?? dictation.keyProblem}
                            </p>
                        )}
                    </div>
                )}
                <ul class="os-can">
                    {marks.map(([icon, word]) => (
                        <li key={word}>
                            {icon}
                            {word}
                        </li>
                    ))}
                </ul>
            </section>
            <section class="os-side">
                <SignInCard brain={brain} own={own} title={t.cardTitle} text={t.cardText} onAct={acted} onWindow={setWin} />
                <SignInWindows
                    brain={brain}
                    own={own}
                    mac={machine?.kind === 'computer' ? machine.os === 'mac' : true}
                    win={win}
                    onAct={acted}
                    onWindow={setWin}
                />
            </section>
            {advanced && <AdvancedPhrase onClose={() => setAdvanced(false)} />}
        </div>
    );
}
