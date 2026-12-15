// «Подключить снаружи» on the hub and «Хабы снаружи» on a computer (docs/plans/self-host-stage3.md, 2.7 and 2.9). The hub
// shows a one-time key as a line and its QR; the computer takes the line, pairs through the relay and from then on calls
// the hub while it is away from home. A phone also finds the hub straight at home and in a private network
// (docs/plans/self-host-phone-spec.md, 10.3): its sheet works without the relay and lists the hub's paths. The hub lists
// who calls it and how, with «Отключить»; the computer lists the hubs it calls, with where each call stands and «Забыть».
// The gateway checks everything: the key is shown from home only, to an admin.

import { useEffect, useState } from 'preact/hooks';

import { ApiError, api, ownApi, problemOf } from '../api';
import type { DialHub, DialKey, DialPerson, DialState, Person } from '../api';
import { readHomeDevices } from '../home-devices';
import { readHelpers } from '../helpers';
import { tr } from '../i18n';
import { Button, Field, Input, Note, Row, Section, Select, SkeletonRows, State } from '../kit/parts';
import { usePoll } from '../poll';
import { clock, since } from '../time';
import { ask } from '../ui/confirm';
import { QrImage } from '../ui/qr-image';
import { Sheet } from '../ui/sheet';
import { Command } from './connect';
import { DevSub } from './device-parts';
import { OutsideGuide } from './outside-guide';

/** The key's 15 minutes, as the hub keeps them (`ARMED_FOR` in dial_in.rs). */
const ARMED_MS = 15 * 60_000;

/** The person a device acts as, as its row says it: whose it is, or that the person is gone. */
function whoseWords(person: DialPerson): string {
    return person.name ? tr.dial.whose(person.name) : tr.dial.whoseGone;
}

/**
 * «Подключить снаружи» on the hub: the key and its QR while it waits, and the devices that call the hub. On the phone's
 * path (`phone`) the admin first picks whose phone it is (docs/plans/self-host-phone-spec.md, 10.1): the app acts as
 * that person, and the hub keeps them with the phone.
 */
export function DialSheet({ onClose, phone = false }: { onClose: () => void; phone?: boolean }) {
    const t = tr.dial;
    const [view, setView] = useState<DialKey | null>(null);
    const [failure, setFailure] = useState<string | null>(null);
    const [people, setPeople] = useState<Person[] | null>(null);
    const [whose, setWhose] = useState('');
    const [busy, setBusy] = useState<'arm' | 'disarm' | string | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [expired, setExpired] = useState(false);
    // «Подключить пересылку»: the window «Внешний пульт» with its relay step only. A hub without the door takes no relay.
    const [guide, setGuide] = useState(false);
    const [door, setDoor] = useState(true);
    const take = (fresh: DialKey): void => {
        setView(fresh);
        setExpired(false);
    };
    const read = (alive: () => boolean): void => {
        api.dialKey().then(
            (fresh) => alive() && take(fresh),
            // A hub without the door (on a speaker) has no outside name either.
            (e) => {
                if (!alive()) return;
                if (e instanceof ApiError && e.status === 404) {
                    setDoor(false);
                    take({ devices: [] });
                } else setFailure(problemOf(e));
            },
        );
    };
    useEffect(() => {
        let alive = true;
        read(() => alive);
        return () => {
            alive = false;
        };
    }, []);
    // «Чей телефон»: the people of the home who are not switched off. With one, they are picked already.
    useEffect(() => {
        if (!phone) return;
        let alive = true;
        api.people().then(
            (list) => {
                if (!alive) return;
                const active = list.filter((person) => person.status === 'active');
                setPeople(active);
                if (active.length === 1) setWhose(active[0].id);
            },
            (e) => alive && setFailure(problemOf(e)),
        );
        return () => {
            alive = false;
        };
    }, [phone]);
    // The key stops being taken at `until` by the hub's clock: never later than 15 minutes from now by this one.
    useEffect(() => {
        if (!view?.until) return;
        const left = Date.parse(view.until) - Date.now();
        const timer = setTimeout(() => setExpired(true), left > 0 ? Math.min(left, ARMED_MS) : ARMED_MS);
        return () => clearTimeout(timer);
    }, [view]);
    const run = async (what: string, job: () => Promise<DialKey>): Promise<void> => {
        setBusy(what);
        setError(null);
        try {
            take(await job());
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(null);
        }
    };
    const remove = async (id: string, name: string): Promise<void> => {
        if (!(await ask({ title: t.removeTitle(name), text: t.removeText, ok: t.remove, danger: true }))) return;
        await run(id, async () => {
            await api.removeHelper(id);
            void readHelpers(true);
            void readHomeDevices();
            return api.dialKey();
        });
    };
    const shown = !!view?.key && !!view.line && !expired;
    // A computer calls through the relay only. A phone also calls the hub's addresses straight.
    const paths = phone ? (view?.paths ?? []) : [];
    const ready = !!view?.name || paths.length > 0;
    const footer =
        ready && !failure ? (
            <button
                class="btn btn-main"
                disabled={busy !== null || (phone && !whose)}
                aria-busy={busy === 'arm' || undefined}
                onClick={() => void run('arm', () => api.armDial(phone ? whose : undefined))}
            >
                {shown || expired ? t.newKey : t.show}
            </button>
        ) : undefined;
    return (
        <Sheet
            title={phone ? t.phoneTitle : t.title}
            meta={shown && view?.until ? <span class="pill pill-own">{tr.helpers.keyArmedChip(clock(view.until))}</span> : undefined}
            onClose={onClose}
            footer={footer}
        >
            <p class="win-lead">{phone ? t.phoneLead : t.lead}</p>
            {failure ? (
                <p class="win-callout m-0" role="alert">
                    {failure}
                </p>
            ) : !view ? (
                <SkeletonRows rows={3} label={t.reading} />
            ) : (
                <>
                    {/* Warnings first. */}
                    {!ready ? (
                        <>
                            <p class="win-callout m-0">{phone ? t.phoneNoWay : t.noName}</p>
                            {door && (
                                <div>
                                    <Button kind="dark" onClick={() => setGuide(true)}>
                                        {t.connectRelay}
                                    </Button>
                                </div>
                            )}
                        </>
                    ) : (
                        <>
                            <p class="win-callout m-0">{phone ? t.phoneCare : t.care}</p>
                            {phone && !view.name && <p class="win-callout m-0">{t.phoneHomeOnly}</p>}
                            {/* Home only: the relay is what takes the phone outside, the same window as above. */}
                            {phone && !view.name && (
                                <div>
                                    <Button onClick={() => setGuide(true)}>{t.connectRelay}</Button>
                                </div>
                            )}
                            {phone && !shown && (
                                <Field label={t.whoseLabel} note={t.whoseHint}>
                                    {(id) =>
                                        people === null ? (
                                            <SkeletonRows rows={1} label={t.reading} />
                                        ) : people.length === 0 ? (
                                            <p class="win-note">{t.whoseNoPeople}</p>
                                        ) : (
                                            <Select id={id} value={whose} disabled={busy !== null} onChange={(event) => setWhose((event.target as HTMLSelectElement).value)}>
                                                <option value="" disabled>
                                                    {t.whosePick}
                                                </option>
                                                {people.map((person) => (
                                                    <option key={person.id} value={person.id}>
                                                        {person.name}
                                                    </option>
                                                ))}
                                            </Select>
                                        )
                                    }
                                </Field>
                            )}
                            {shown && view.line ? (
                                <>
                                    {view.person && <p class="win-note">{t.keyFor(view.person.name ?? view.person.id)}</p>}
                                    <QrImage text={view.line} label={t.qr} />
                                    <Command text={view.line} label={t.lineLabel} />
                                    <div>
                                        <Button size="sm" kind="ghost" busy={busy === 'disarm'} disabled={busy !== null} onClick={() => void run('disarm', () => api.disarmDial())}>
                                            {t.hide}
                                        </Button>
                                    </div>
                                </>
                            ) : expired ? (
                                <p class="win-callout m-0" role="status">
                                    {t.expired}
                                </p>
                            ) : (
                                <p class="win-note">{t.showSub}</p>
                            )}
                            {phone && (
                                <Section title={t.pathsTitle} group>
                                    {paths.map((path) => (
                                        <Row
                                            key={`${path.kind} ${path.addr}`}
                                            title={t.path[path.kind]}
                                            value={<span class="k-mono">{path.addr}</span>}
                                        />
                                    ))}
                                    {view.name && <Row title={t.path.relay} value={<span class="k-mono">{view.name}</span>} />}
                                </Section>
                            )}
                            {paths.length > 0 && <p class="win-note">{t.firewall}</p>}
                        </>
                    )}
                    {error && (
                        <p class="win-callout m-0 wrap-anywhere" role="alert">
                            {error}
                        </p>
                    )}
                    <Section title={t.devices} group>
                        {view.devices.length === 0 ? (
                            <Row title={t.noDevices} />
                        ) : (
                            view.devices.map((device) => (
                                <Row
                                    key={device.id}
                                    title={device.name}
                                    sub={[
                                        device.person ? whoseWords(device.person) : device.gives ? t.turbo : t.window,
                                        device.via && t.via[device.via],
                                        t.since(since(device.since)),
                                    ]
                                        .filter(Boolean)
                                        .join(' · ')}
                                    value={<State tone={device.online ? 'ok' : device.enabled ? 'warn' : 'off'}>{device.online ? t.online : device.enabled ? t.offline : t.off}</State>}
                                    end={
                                        <Button size="sm" kind="ghost" busy={busy === device.id} disabled={busy !== null} onClick={() => void remove(device.id, device.name)}>
                                            {t.remove}
                                        </Button>
                                    }
                                />
                            ))
                        )}
                    </Section>
                </>
            )}
            {guide && (
                <OutsideGuide
                    relayOnly
                    onClose={() => {
                        setGuide(false);
                        read(() => true);
                    }}
                />
            )}
        </Sheet>
    );
}

/** A call's state as words, and its tone: on the line, at home (no call needed), trying, or stopped for a reason. */
function callWords(state: DialState): { words: string; tone: 'ok' | 'warn' | 'danger' | 'off' } {
    const words = tr.dial.state[state] ?? state;
    if (state === 'up' || state === 'home') return { words, tone: 'ok' };
    if (state === 'refused' || state === 'foreign' || state === 'version') return { words, tone: 'danger' };
    return { words, tone: 'warn' };
}

/** The hubs this computer calls from outside, at its own gateway; null — a gateway without them (before M2). */
export function useDialHubs(): [DialHub[] | null | undefined, (next: DialHub[]) => void, () => void] {
    const [hubs, setHubs] = useState<DialHub[] | null>();
    const reread = usePoll({
        every: 15_000,
        read: (signal) =>
            ownApi.dialHubs(signal).then(
                (answer) => !signal.aborted && setHubs(answer),
                (e) => !signal.aborted && e instanceof ApiError && e.status === 404 && setHubs(null),
            ),
    });
    return [hubs, setHubs, reread];
}

/** «Хабы снаружи» on «Этот компьютер»: the line from a hub, and the hubs this computer calls with «Забыть». */
export function DialHubsWindow({ onClose }: { onClose: () => void }) {
    const t = tr.dial;
    const [hubs, setHubs, reread] = useDialHubs();
    const [line, setLine] = useState('');
    const [busy, setBusy] = useState<string | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [done, setDone] = useState<string | null>(null);
    const add = async (): Promise<void> => {
        setBusy('add');
        setError(null);
        setDone(null);
        try {
            const answer = await ownApi.addDialHub(line.trim());
            setHubs(answer.dials);
            setLine('');
            setDone(t.added(answer.dial?.home ?? ''));
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(null);
        }
    };
    const forget = async (hub: DialHub): Promise<void> => {
        if (!(await ask({ title: t.forgetTitle(hub.home || hub.hub), text: t.forgetText, ok: t.forget, danger: true }))) return;
        setBusy(hub.id);
        setError(null);
        try {
            setHubs(await ownApi.forgetDialHub(hub.id));
        } catch (e) {
            setError(problemOf(e));
            reread();
        } finally {
            setBusy(null);
        }
    };
    return (
        <DevSub title={t.hubsTitle} about={t.hubsLead} onClose={onClose}>
            <form
                class="k-set-home-step-form"
                onSubmit={(event) => {
                    event.preventDefault();
                    if (line.trim()) void add();
                }}
            >
                <Field label={t.addLabel} note={t.addHint} error={error}>
                    {(id) => (
                        <Input
                            id={id}
                            mono
                            value={line}
                            placeholder="duowave://dial?…"
                            autocomplete="off"
                            spellcheck={false}
                            disabled={busy !== null}
                            onInput={(event) => setLine((event.currentTarget as HTMLInputElement).value)}
                        />
                    )}
                </Field>
                <div>
                    <Button kind="dark" type="submit" busy={busy === 'add'} disabled={busy !== null || !line.trim()}>
                        {busy === 'add' ? t.adding : t.addButton}
                    </Button>
                </div>
            </form>
            {done && <Note>{done}</Note>}
            {hubs === undefined ? (
                <SkeletonRows rows={1} label={t.reading} />
            ) : !hubs || hubs.length === 0 ? (
                <Note>{t.hubsEmpty}</Note>
            ) : (
                <Section group>
                    {hubs.map((hub) => {
                        const call = callWords(hub.state);
                        return (
                            <Row
                                key={hub.id}
                                title={hub.home || hub.hub}
                                sub={`${hub.host} · ${hub.helps ? t.helps : t.windowOnly}`}
                                value={<State tone={call.tone}>{call.words}</State>}
                                end={
                                    <Button size="sm" kind="ghost" busy={busy === hub.id} disabled={busy !== null} onClick={() => void forget(hub)}>
                                        {t.forget}
                                    </Button>
                                }
                            />
                        );
                    })}
                </Section>
            )}
        </DevSub>
    );
}
