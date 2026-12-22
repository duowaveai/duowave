// One onboarding → «Доступы» (docs/plans/simpler-hub.md, decision 33): the hub on this computer, in the DuoWave app. It
// fits without scrolling: the system's rows at the left, each with a drawing of the system's window and where to press,
// the keys at the right (one column on a phone).
//
// - Mac: the microphone and notifications; screen recording where the gateway gives the row (screen control is there).
//   Accessibility stands inside the card it is for: dictation's once dictation is on, the talk key's when it is a single
//   key (C1). Local network is asked on the speaker card of «Ещё можно».
// - Windows: the microphone and notifications. The firewall and the network profile are on the phone's card (C4).
// - Linux, or no row to ask: the microphone's level check (C3).
// - Keys: talk and dictation never share one (variant А). Switched on, dictation takes a free key by itself.

import { useState } from 'preact/hooks';

import { type PermissionItem, type PermissionsView } from '../../api';
import { tr } from '../../i18n';
import { Card, CardHead, Toggle } from '../../kit/parts';
import { type Permissions, PermissionRows, actionable, needs } from '../../ui/permissions';
import { dictationKeyLabel, saveDictation, useDictation } from '../../voice/dictation';
import { keysClash } from '../../voice/key-clash';
import { keyLabel, useTalkKeyChoice } from '../../voice/talk-key';
import { DictationKeys, KeyPicker, freeKeyFor } from './key-picker';
import { MicCheck } from './mic';
import { useStepNav } from './nav';
import '../../ui/onb-access.css';

/** The rows «Доступы» shows on this system. `single`: the talk key has no modifier. */
export function accessItems(view: PermissionsView | null, dictationOn: boolean, single: boolean): PermissionItem[] {
    if (!view) return [];
    const given = new Set(view.items.map((row) => row.item));
    const wanted: PermissionItem[] =
        view.os === 'mac'
            ? ['microphone', 'notifications', ...(dictationOn || single ? (['accessibility'] as PermissionItem[]) : []), 'screenRecording']
            : view.os === 'windows'
              ? ['microphone', 'notifications']
              : [];
    return wanted.filter((item) => given.has(item));
}

export function AccessStep({ perms }: { perms: Permissions }) {
    const t = tr.onbHub.access;
    const dictation = useDictation();
    const key = useTalkKeyChoice();
    const [problem, setProblem] = useState<string | null>(null);
    const [moved, setMoved] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    useStepNav({}, []);
    const view = perms.view;
    const here = actionable(view);
    const single = !key.ctrl && !key.alt && !key.shift && !key.meta;
    const dictationOn = !!dictation?.settings.on;
    const items = here ? accessItems(view, dictationOn, single) : [];
    // Accessibility goes into the card it is for, the rest stands at the left.
    const access = items.includes('accessibility');
    const left: PermissionItem[] = items.filter((item) => item !== 'accessibility');
    const rows = (view?.items ?? []).filter((row) => left.includes(row.item));
    const open = rows.filter(needs);
    const linux = view?.os === 'linux';
    // The sound card waits for the microphone's permission: before it, the check would only fail.
    const micWaits = rows.some((row) => row.item === 'microphone' && needs(row));
    // One after another: on a Mac each one is the system's own window.
    const allowAll = async () => {
        setBusy(true);
        try {
            for (const row of open) if (row.action) await perms.act(row);
        } finally {
            setBusy(false);
        }
    };
    // Switched on over the talk key, dictation takes a free key and says which (owner, 19.12).
    const dictate = (on: boolean) => {
        setProblem(null);
        setMoved(null);
        const chosen = dictation?.settings.key ?? '';
        const free = on && dictation && keysClash(key, chosen) ? freeKeyFor(key, chosen, dictation.os) : chosen;
        saveDictation(free !== chosen ? { on, key: free } : { on })
            .then((next) => {
                if (free !== chosen) setMoved(tr.dictation.keyMoved(keyLabel(key), dictationKeyLabel(next.settings.key, next.os)));
            })
            .catch((error) => setProblem(error instanceof Error ? error.message : String(error)));
    };
    const accessRow = (why?: string) =>
        access && (
            <div class="oa-inner">
                <PermissionRows perms={perms} items={['accessibility']} look="onb" pictures why={why ? { accessibility: why } : undefined} />
            </div>
        );
    return (
        <div class="oa">
            <header class="oa-head">
                <h1 class="h2">{t.title}</h1>
                <p class="lead">{linux ? t.leadLinux : t.lead}</p>
            </header>
            <div class="oa-cols">
                <section class="oa-col" aria-labelledby="oa-perms">
                    {(rows.length > 0 || micWaits || !(here || linux)) && (
                        <h2 class="oa-cap" id="oa-perms">
                            {rows.length > 0 ? t.permsTitle : tr.permissions.microphone}
                        </h2>
                    )}
                    {view && !here && !linux ? (
                        <p class="small oa-note">{t.notHere}</p>
                    ) : rows.length > 0 ? (
                        <>
                            <PermissionRows perms={perms} items={left} look="onb" pictures />
                            {open.length > 1 ? (
                                <button type="button" class="k-btn k-btn-sm k-btn-dark oa-all" disabled={busy} onClick={() => void allowAll()}>
                                    {t.allowAll}
                                </button>
                            ) : (
                                open.length === 0 && (
                                    <p class="small oa-done" role="status">
                                        {t.allDone}
                                    </p>
                                )
                            )}
                        </>
                    ) : null}
                    {(here || linux) && !micWaits && (
                        <>
                            <h2 class="oa-cap oa-cap-next" id={rows.length > 0 ? undefined : 'oa-perms'}>
                                {tr.onbComputer.mic.title}
                            </h2>
                            <MicCheck />
                        </>
                    )}
                    {view?.os === 'mac' && <p class="small oa-note">{t.networkLater}</p>}
                </section>
                <section class="oa-col" aria-labelledby="oa-keys">
                    <h2 class="oa-cap" id="oa-keys">
                        {t.keysTitle}
                    </h2>
                    <Card class="oa-card">
                        <CardHead title={t.talkTitle} sub={t.talkSub} />
                        <KeyPicker />
                        {single && !dictationOn && accessRow(t.talkAccess)}
                    </Card>
                    {dictation?.app && (
                        <Card class={`oa-card${dictationOn ? ' is-on' : ''}`}>
                            <CardHead
                                title={t.dictation}
                                sub={dictationOn ? undefined : t.dictationSub}
                                end={<Toggle checked={dictationOn} label={t.dictation} onChange={dictate} />}
                            />
                            {dictationOn && (
                                <>
                                    <DictationKeys />
                                    {moved && (
                                        <p class="small oa-note" role="status">
                                            {moved}
                                        </p>
                                    )}
                                    {accessRow()}
                                </>
                            )}
                        </Card>
                    )}
                    {problem && (
                        <p class="small onb-problem" role="alert">
                            {problem}
                        </p>
                    )}
                </section>
            </div>
        </div>
    );
}
