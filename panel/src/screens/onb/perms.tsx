// The system's permissions in the first steps (docs/plans/onboarding-simple.md): on this computer they stand before the
// first phrase as a screen of their own, two large cards with a picture of the system's window each. A Mac asks for the
// microphone and Accessibility, Windows for the microphone, Linux for nothing: then the screen is not there. «Дальше» is
// grey until everything is allowed, and it can be pressed: the window says once more what will not work. Notifications
// and screen recording are asked when something needs them.

import { useEffect, useState } from 'preact/hooks';

import type { PermissionItem, PermissionRow, PermissionsView } from '../../api';
import { tr } from '../../i18n';
import { KCheck, KMic } from '../../kit/icons';
import { Button } from '../../kit/parts';
import { Sheet } from '../../ui/sheet';
import { type Permissions, PermissionPicture, actionable, needs } from '../../ui/permissions';
import { useStepNav } from './nav';
import '../../ui/onb-steps.css';

const ASKED: Record<PermissionsView['os'], PermissionItem[]> = { mac: ['microphone', 'accessibility'], windows: ['microphone'], linux: [] };

/** The permissions the first steps ask for on this system, in their order. */
export function permRows(view: PermissionsView | null): PermissionRow[] {
    if (!view || !actionable(view)) return [];
    return ASKED[view.os].map((item) => view.items.find((row) => row.item === item)).filter((row): row is PermissionRow => !!row);
}

/** Whether the screen is shown: something here is not allowed yet. Null: not known yet. */
export function usePermsShown(on: boolean, perms: Permissions): [boolean | null, (shown: boolean) => void] {
    const [shown, setShown] = useState<boolean | null>(on ? null : false);
    const rows = permRows(perms.view);
    useEffect(() => {
        if (shown !== null || !(perms.view || perms.failed)) return;
        setShown(rows.some(needs));
    }, [perms.view, perms.failed]);
    // An older gateway does not answer: the phrase itself, not an endless wait.
    useEffect(() => {
        if (shown !== null) return;
        const timer = window.setTimeout(() => setShown((now) => now ?? false), 4000);
        return () => window.clearTimeout(timer);
    }, [shown]);
    return [shown, setShown];
}

export function PermsScreen({ perms, onDone }: { perms: Permissions; onDone: () => void }) {
    const t = tr.onbSteps.perms;
    const view = perms.view;
    const mac = view?.os === 'mac';
    const rows = permRows(view);
    const left = rows.filter(needs);
    const all = rows.length > 0 && left.length === 0;
    const micOff = left.some((row) => row.item === 'microphone');
    const [asking, setAsking] = useState(false);
    useStepNav(
        {
            soft: !all,
            onNext: () => {
                if (all) onDone();
                else setAsking(true);
                return false;
            },
        },
        [all],
    );
    // Allowed while the window stood open: there is nothing to say any more.
    useEffect(() => {
        if (all) setAsking(false);
    }, [all]);
    const turn = left[0]?.item;
    const card = (row: PermissionRow) => {
        const given = !needs(row);
        const mic = row.item === 'microphone';
        // Asked and not answered yet: the system's window waits, and its settings are one press away.
        const waits = !given && !!perms.asked[row.item];
        const open = waits || row.action === 'open';
        return (
            <section key={row.item} class={`os-perm${given ? ' is-given' : row.item === turn ? ' is-turn' : ''}`}>
                <PermissionPicture item={row.item} os={view!.os} action={row.action} done={given} />
                <h2>{mic ? t.mic : t.access}</h2>
                <p>{mic ? t.micSub : t.accessSub}</p>
                {given ? (
                    <span class="os-perm-given" role="status">
                        <KCheck size={18} />
                        {t.allowed}
                    </span>
                ) : (
                    <button
                        type="button"
                        class={`dw-btn dw-btn-lg os-perm-btn ${row.item === turn ? 'dw-btn-accent' : 'dw-btn-light'}`}
                        disabled={perms.busy === row.item}
                        onClick={() => void perms.act(row, open ? 'open' : undefined)}
                    >
                        {!open ? t.allow : mac ? t.open : t.openOther}
                    </button>
                )}
                {waits && <span class="k-sub">{t.waiting}</span>}
            </section>
        );
    };
    return (
        <div class="os-perms">
            <header>
                <h1>{t.title(rows.length)}</h1>
                <p class="os-lead">{mac ? t.leadMac : t.leadOther}</p>
                <span class={`os-pill${all ? ' is-all' : ''}`} aria-live="polite">
                    {all && <KCheck size={14} />}
                    {all ? t.all : t.count(rows.length - left.length, rows.length)}
                </span>
            </header>
            <div class="os-perm-cards">{rows.map(card)}</div>
            <p class={`os-perm-line${all ? '' : ' is-warn'}`} role="status">
                {all ? t.thanks : micOff ? t.micOff : t.oneLeft}
            </p>
            {perms.problem && (
                <p class="k-sub onb-problem" role="alert">
                    {perms.problem}
                </p>
            )}
            {asking && left[0] && (
                <Sheet
                    title={micOff ? t.askMicTitle : t.askAccessTitle}
                    icon={<KMic size={20} />}
                    onClose={() => setAsking(false)}
                    footer={
                        <>
                            <Button kind="ghost" onClick={onDone}>
                                {t.anyway}
                            </Button>
                            <Button
                                kind="dark"
                                onClick={() => {
                                    setAsking(false);
                                    void perms.act(left[0], perms.asked[left[0].item] ? 'open' : undefined);
                                }}
                            >
                                {micOff ? t.askMicGo : t.allow}
                            </Button>
                        </>
                    }
                >
                    <p class="os-say">{micOff ? t.askMic : t.askAccess}</p>
                    <p class="k-sub">{t.later}</p>
                </Sheet>
            )}
        </div>
    );
}
