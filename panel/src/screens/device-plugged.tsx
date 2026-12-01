// «Подключено к компьютерам» (docs/plans/turbo-devices.md, «Пульт»): what is plugged into the home's computers. Since
// the devices round (docs/plans/one-interface-devices.md, stage D4) it stands in a computer's window, «Подключено к
// нему», with that computer's things alone.

import { useState } from 'preact/hooks';

import { ApiError, api, problemOf } from '../api';
import type { PluggedKind, PluggedPlace, PluggedView } from '../api';
import { usePluggedTurn } from '../home-devices';
import { tr } from '../i18n';
import { Button, Note, Row, Section, SkeletonRows, State } from '../kit/parts';
import { usePoll } from '../poll';

/** Waking a computer: waking, woke, slept on, or the centre's refusal. */
type Waking = { state: 'waking' } | { state: 'woke' } | { state: 'slept' } | { state: 'failed'; why: string };

/**
 * «Подключено к компьютерам» (docs/plans/turbo-devices.md, «Пульт»; the owner's decision 8): what is plugged into the
 * home's computers, by kind, each thing with its computer: «Keystation 49 · Mac». A sleeping computer is grey, with
 * «Разбудить» when the centre can wake it. Read with the page, on the news of plugged things and once a minute. An older
 * centre or a sign-in without the right to use apps: no part.
 */
export function Plugged({ place: only, bare = false }: { place?: string; bare?: boolean } = {}) {
    const turn = usePluggedTurn();
    /** undefined — still reading, null — no part. */
    const [view, setView] = useState<PluggedView | null>();
    const [error, setError] = useState<string | null>(null);
    const [waking, setWaking] = useState<Record<string, Waking>>({});
    const reread = usePoll({
        every: 60_000,
        version: turn,
        read: (signal) =>
            api.homePlugged(signal).then(
                (fresh) => {
                    if (signal.aborted) return;
                    setView(fresh);
                    setError(null);
                },
                (e) => {
                    if (signal.aborted) return;
                    if (e instanceof ApiError && (e.status === 403 || e.status === 404)) setView(null);
                    else setError(problemOf(e));
                },
            ),
    });
    if (view === null) return null;
    const wake = async (place: PluggedPlace): Promise<void> => {
        const set = (next: Waking): void => setWaking((now) => ({ ...now, [place.place]: next }));
        set({ state: 'waking' });
        try {
            set({ state: (await api.wakePlace(place.place)).awake ? 'woke' : 'slept' });
        } catch (e) {
            set({ state: 'failed', why: problemOf(e) });
        }
        reread();
    };
    // One computer's things (its window): the kinds with a place there, that place alone.
    const kinds = !view
        ? []
        : only === undefined
          ? view.kinds
          : view.kinds.flatMap((kind) => {
                const places = kind.places.filter((entry) => entry.place === only);
                return places.length ? [{ ...kind, places }] : [];
            });
    const body = (
        <>
            {!view ? (
                error ? <Note tone="danger">{error}</Note> : <SkeletonRows rows={1} label={tr.devices.pluggedReading} />
            ) : kinds.length === 0 ? (
                <Note>{only === undefined ? tr.devices.pluggedNone : tr.device.nothingPluggedHere}</Note>
            ) : (
                kinds.map((kind) => (
                    <PluggedKindRows key={kind.kind} kind={kind} wakeable={view.wakeable} waking={waking} onWake={(place) => void wake(place)} />
                ))
            )}
            {view && error && <Note tone="danger">{error}</Note>}
        </>
    );
    if (bare) return body;
    return (
        <Section title={tr.devices.pluggedTitle} aside={tr.devices.pluggedSub}>
            {body}
        </Section>
    );
}

/**
 * One kind: a row a place, what is plugged there and whose computer it is. Ready at two places or more — «Делать на: Mac
 * · ПК»: where the home does the things of this kind from now on (decision 1). Which place does it now the centre does
 * not say: nothing is marked until chosen here, and the chosen one is confirmed by its name in the centre's answer.
 */
function PluggedKindRows({ kind, wakeable, waking, onWake }: { kind: PluggedKind; wakeable: string[]; waking: Record<string, Waking>; onWake: (place: PluggedPlace) => void }) {
    const t = tr.devices;
    const ready = kind.places.filter((place) => place.state === 'ready');
    const [chosen, setChosen] = useState<{ place: string; name: string } | null>(null);
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    // The one chosen here, while it is among the ready places; gone — nothing marked again.
    const picked = ready.length >= 2 && chosen && ready.some((place) => place.place === chosen.place) ? chosen : null;
    const choose = async (place: PluggedPlace): Promise<void> => {
        setBusy(true);
        setError(null);
        try {
            const answer = await api.choosePlugged(kind.kind, place.place);
            setChosen({ place: answer.place, name: answer.name });
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    return (
        <div class="k-group" role="group" aria-label={kind.title}>
            {kind.places.map((place) => (
                <PluggedRow
                    key={place.place}
                    kind={kind}
                    place={place}
                    waking={waking[place.place]}
                    onWake={place.state === 'asleep' && wakeable.includes(place.place) ? () => onWake(place) : undefined}
                />
            ))}
            {ready.length >= 2 && (
                <div class="k-row k-set-home-wrap">
                    <span class="k-row-main">
                        <span class="k-row-t">{t.actOn}</span>
                        {picked && (
                            <span class="k-row-s" role="status">
                                {t.actingOn(picked.name)}
                            </span>
                        )}
                        {error && (
                            <span class="k-row-s k-set-home-warn" role="alert">
                                {error}
                            </span>
                        )}
                    </span>
                    <div class="k-set-home-control">
                        <div class="k-seg" role="group" aria-label={t.actOnLabel(kind.title)}>
                            {ready.map((place) => (
                                <button
                                    key={place.place}
                                    type="button"
                                    class={`k-seg-item${picked?.place === place.place ? ' is-on' : ''}`}
                                    aria-pressed={picked?.place === place.place}
                                    disabled={busy}
                                    onClick={() => void choose(place)}
                                >
                                    {place.name}
                                </button>
                            ))}
                        </div>
                    </div>
                </div>
            )}
        </div>
    );
}

/** «Keystation 49 · Mac»; not ready — grey, with why; asleep — «Разбудить» when the centre can. */
function PluggedRow({ kind, place, waking, onWake }: { kind: PluggedKind; place: PluggedPlace; waking?: Waking; onWake?: () => void }) {
    const t = tr.devices;
    const ready = place.state === 'ready';
    // A computer's screen names itself as its kind: then the row is the computer alone.
    const things = place.instances.map((thing) => thing.title).filter((title) => title && title !== kind.title);
    const why = place.state === 'unplugged' ? t.pluggedUnplugged(place.name) : place.state === 'away' ? t.pluggedAway(place.name) : place.state === 'asleep' ? t.pluggedAsleep(place.name) : null;
    const asleep = place.state === 'asleep';
    // What «Разбудить» ended with, while it is still true: woke while awake, slept on or refused while asleep.
    const result =
        waking?.state === 'woke' && !asleep
            ? { ok: true, text: t.woke }
            : waking?.state === 'slept' && asleep
              ? { ok: true, text: t.notWoke }
              : waking?.state === 'failed' && asleep
                ? { ok: false, text: waking.why }
                : null;
    const lines = [things.length > 0 ? place.name : null, why, place.cloud ? t.pluggedCloud : null].filter(Boolean).join(' · ');
    return (
        <Row
            icon={<State tone={ready ? 'ok' : 'off'}>{''}</State>}
            title={things.length > 0 ? things.join(', ') : place.name}
            sub={
                lines || result ? (
                    <span class="k-set-home-lines">
                        {lines && <span>{lines}</span>}
                        {result && (
                            <span class={result.ok ? undefined : 'k-set-home-warn'} role={result.ok ? 'status' : 'alert'}>
                                {result.text}
                            </span>
                        )}
                    </span>
                ) : undefined
            }
            end={
                onWake && (
                    <Button size="sm" busy={waking?.state === 'waking'} onClick={onWake}>
                        {waking?.state === 'waking' ? t.waking : t.wake}
                    </Button>
                )
            }
        />
    );
}

