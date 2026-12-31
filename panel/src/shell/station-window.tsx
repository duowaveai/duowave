// A speaker's or a hub's panel through this computer (`?via=`, via.ts) that refused this computer: the window says why
// (docs/plans/desk.md, stage 4). The rest of the former speaker window (the frame on the helper's desk, the strip over
// it) went away with the devices round (docs/plans/one-interface-devices.md, stage D7): a second computer shows the
// whole home in the one shell.

import { useEffect, useState } from 'preact/hooks';

import { Health, api, ownCall, problemOf, viaRefusal } from '../api';
import { toOwnPanel, useOwnSide } from '../hub-back-run';
import { tr } from '../i18n';
import { HubBackSheet } from '../screens/placement';
import { RelinkFields } from '../ui/relink-fields';
import { VIA, VIA_LINK } from '../via';

const refusals = () => ({
    'signed-out': {
        title: tr.shell.refusalSignedOutTitle,
        text: tr.shell.refusalSignedOutText,
    },
    pair: {
        title: tr.shell.refusalPairTitle,
        text: tr.shell.refusalPairText,
    },
    setup: {
        title: tr.shell.refusalSetupTitle,
        text: tr.shell.refusalSetupText,
    },
    other: {
        title: tr.shell.refusalOtherTitle,
        text: tr.shell.refusalOtherText,
    },
});

/**
 * Окно колонки, которое не пустили (docs/plans/desk.md, этап 4). Вход здесь не спрашивается: он у пульта компьютера, а
 * пароль колонки окну ни к чему. Окно говорит, в чём дело: кончился вход компьютера или колонка не узнала ключ пары.
 *
 * The computer's own panel opens from here only to sign in: with a home at the speaker it leads straight back. The hub is
 * taken back from here instead, except from a speaker without people: it would bring the computer an empty home.
 */
export function ViaRefused({ setup, top = false }: { setup: boolean; top?: boolean }) {
    const [why, setWhy] = useState<{ kind: keyof ReturnType<typeof refusals>; message?: string; manage?: boolean } | null>(
        setup ? { kind: 'setup' } : null,
    );
    const [panel, setPanel] = useState<string | null>(null);
    useEffect(() => {
        if (setup) return;
        let alive = true;
        void viaRefusal().then((found) => alive && setWhy(found));
        return () => {
            alive = false;
        };
    }, [setup]);
    const own = useOwnSide(why?.kind === 'pair' || why?.kind === 'other');
    const [back, setBack] = useState(false);
    // Колонка не узнала ключ: её пульт — по адресу из записи компьютера о ней (пароль вводят там или здесь же).
    const pair = why?.kind === 'pair';
    const atSpeaker = pair || setup;
    useEffect(() => {
        if (!atSpeaker || !VIA) return;
        let alive = true;
        void ownCall<Health>('GET', '/health')
            .then((health) => {
                const placed = health?.placement?.stations ?? (health?.placement?.station ? [health.placement.station] : []);
                const station = placed.find((entry) => entry.key === VIA && entry.placement !== 'pc');
                if (alive && station) setPanel(`http://${station.address}:${station.port ?? 8790}/panel`);
            })
            .catch(() => undefined);
        return () => {
            alive = false;
        };
    }, [atSpeaker]);
    const said = why && refusals()[why.kind];
    const station = VIA && !VIA_LINK ? VIA : null;
    return (
        <div class="station-window">
            <div class="station-window-body">
                <section class="card glass flex flex-col gap-10" role="alert">
                    {said ? (
                        <>
                            <h2 class="t-title-xs m-0">{said.title}</h2>
                            <p class="t-caption m-0">{why?.message ?? said.text}</p>
                            {pair && station && (why?.manage ? <Relink station={station} /> : <p class="t-caption m-0">{tr.shell.relinkByAdmin}</p>)}
                            <div class="flex gap-8 flex-wrap">
                                <button class="w-btn" onClick={() => location.reload()}>
                                    {tr.shell.tryAgain}
                                </button>
                                {atSpeaker && panel && (
                                    <a class="w-btn" href={panel} target="_blank" rel="noreferrer">
                                        {tr.shell.openStationPanel}
                                    </a>
                                )}
                                {top && why?.kind === 'signed-out' && (
                                    <button class="w-btn" onClick={toOwnPanel}>
                                        {tr.shell.openComputerPanel}
                                    </button>
                                )}
                                {top && own.place === 'here' && (
                                    <button class="w-btn" onClick={() => setBack(true)}>
                                        {tr.placement.moveToPc}
                                    </button>
                                )}
                            </div>
                            {back && <HubBackSheet onClose={() => setBack(false)} />}
                        </>
                    ) : (
                        <p class="t-caption m-0">{tr.shell.refusedWhy}</p>
                    )}
                </section>
            </div>
        </div>
    );
}

/** «Связать заново» прямо в окне колонки (issue #11): пароль её пульта, компьютер берёт новый ключ, окно открывается снова. */
function Relink({ station }: { station: string }) {
    const t = tr.placement;
    const [password, setPassword] = useState('');
    const [name, setName] = useState('');
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const relink = async () => {
        setBusy(true);
        setError(null);
        try {
            await api.relinkStation(station, password, name.trim());
            location.reload();
        } catch (e) {
            setError(problemOf(e));
            setBusy(false);
        }
    };
    return (
        <form
            class="flex flex-col gap-10"
            onSubmit={(event) => {
                event.preventDefault();
                if (password && !busy) void relink();
            }}
        >
            <RelinkFields name={name} password={password} onName={setName} onPassword={setPassword} />
            {error && <p class="t-caption m-0">{error}</p>}
            <div class="flex gap-8 flex-wrap">
                <button class="w-btn" type="submit" disabled={busy || password.length === 0}>
                    {busy ? t.linking : t.relink}
                </button>
            </div>
        </form>
    );
}
