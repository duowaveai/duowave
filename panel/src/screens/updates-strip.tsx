// The strip over a place: a new version is out, it goes in, or it did not go in (docs/plans/hub-and-devices.md, stage 6;
// board `AHome`). «Обновить всё» starts it and opens «Обновления», where its way is seen; «×» hides the strip until
// something else happens, the dot at the settings stays. An urgent release is not hidden.

import { useState } from 'preact/hooks';

import { can } from '../api';
import { useNarrow } from '../chat/state';
import { useHome } from '../home-devices';
import { cardOf, inTurn, leftOf } from '../home-updates';
import { tr } from '../i18n';
import { KRefresh, KSparkle, KWarn } from '../kit/icons';
import { Banner, Button, Progress } from '../kit/parts';
import { usePanel } from '../shell/context';
import { pressed, updateHome, useHomeUpdates } from '../updates';
import { NotesWindow } from './set/updates';
import { doingLine, rowName, rowNames } from './updates-words';

const HIDDEN = 'glass-update-later';

function hiddenNow(): string | null {
    try {
        return localStorage.getItem(HIDDEN);
    } catch {
        return null;
    }
}

export function UpdatesStrip() {
    const t = tr.updates;
    const panel = usePanel();
    const narrow = useNarrow();
    const view = useHomeUpdates();
    const { view: home, several } = useHome();
    const [hidden, setHidden] = useState(hiddenNow);
    const [notes, setNotes] = useState(false);
    if (!view?.version || !can('system.update')) return null;
    const card = cardOf(view);
    // What waits for a computer to wake up has been decided already.
    if (card === 'fresh' || card === 'unread' || (card === 'asleep' && view.run)) return null;
    const { version, critical } = view;
    const urgent = !!critical && card !== 'going' && card !== 'failed';
    const mark = card === 'going' || card === 'failed' ? `${version} ${card}` : version;
    if (hidden === mark && !urgent) return null;
    const open = (): void => panel.go('settings', 'updates');
    const hide = (): void => {
        setHidden(mark);
        try {
            localStorage.setItem(HIDDEN, mark);
        } catch {
            // A private window: hidden until it is loaded again.
        }
    };
    const more = <Button onClick={open}>{t.open}</Button>;
    if (card === 'going') {
        const left = leftOf(view);
        const now = left.find((row) => row.state === 'going') ?? left[0];
        const doing = now && doingLine(now, view);
        return (
            <Banner
                label={t.strip}
                role="status"
                icon={<KRefresh size={16} />}
                title={t.goes(version)}
                short={t.goes(version)}
                text={doing && (several ? t.about(rowName(now, home), doing) : doing)}
                actions={
                    <>
                        {!narrow && now?.percent !== undefined && (
                            <span class="k-upd-far">
                                <Progress value={now.percent} label={doing ?? ''} />
                                <span class="k-upd-percent">{now.percent}%</span>
                            </span>
                        )}
                        {more}
                    </>
                }
                onHide={hide}
                hideLabel={t.hide}
            />
        );
    }
    if (card === 'failed') {
        const failed = view.devices.find((row) => row.state === 'failed');
        return (
            <Banner
                label={t.strip}
                role="status"
                tone="warn"
                icon={<KWarn size={16} />}
                title={t.failed}
                short={t.failed}
                text={failed?.why && (several ? t.about(rowName(failed, home), failed.why) : failed.why)}
                actions={more}
                onHide={hide}
                hideLabel={t.hide}
            />
        );
    }
    const order = inTurn(view);
    const start = (): void => {
        open();
        void pressed(() => updateHome());
    };
    const who = !several ? view.devices[0]?.version && t.now(view.devices[0].version) : order.length > 2 ? t.willCount(order.length) : order.length ? t.will(rowNames(order, home), order.length > 1) : undefined;
    return (
        <>
            <Banner
                label={t.strip}
                role={urgent ? 'alert' : undefined}
                tone={urgent ? 'danger' : undefined}
                icon={<KSparkle size={16} />}
                title={urgent ? t.urgent(version) : t.out(version)}
                short={urgent ? undefined : t.version(version)}
                text={urgent ? (view.auto ? t.urgentAuto : t.urgentManual) : who}
                actions={
                    <>
                        {view.notes && !narrow && <Button onClick={() => setNotes(true)}>{t.whatsNew}</Button>}
                        {card === 'new' ? (
                            <Button kind={urgent ? 'dark' : 'accent'} onClick={start}>
                                {order.length > 1 && !narrow ? t.all : t.one}
                            </Button>
                        ) : (
                            more
                        )}
                    </>
                }
                onHide={urgent ? undefined : hide}
                hideLabel={t.hide}
            />
            {notes && <NotesWindow view={view} onClose={() => setNotes(false)} />}
        </>
    );
}
