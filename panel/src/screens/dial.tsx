// «Подключить снаружи» on the hub and «Хабы снаружи» on a computer (docs/plans/self-host-stage3.md, 2.7 and 2.9). The hub
// shows a one-time key as a line and its QR; the computer takes the line, pairs through the relay and from then on calls
// the hub while it is away from home. A phone also finds the hub straight at home and in a private network
// (docs/plans/self-host-phone-spec.md, 10.3): its sheet works without the relay and lists the hub's paths. The hub lists
// who calls it and how, with «Отключить»; the computer lists the hubs it calls, with where each call stands and «Забыть».
// The gateway checks everything: the key is shown from home only, to an admin.

import { useEffect, useRef, useState } from 'preact/hooks';

import { ApiError, api, ownApi, problemOf } from '../api';
import type { DialHub, DialKey, DialPath, DialPerson, DialState, Person } from '../api';
import { readHomeDevices } from '../home-devices';
import { readHelpers } from '../helpers';
import { tr } from '../i18n';
import { Button, Field, Input, Note, Row, Section, Select, SkeletonRows, State } from '../kit/parts';
import { usePoll } from '../poll';
import { clock, since } from '../time';
import { ask } from '../ui/confirm';
import { QrImage } from '../ui/qr-image';
import { Sheet } from '../ui/sheet';
import '../kit/areas/dial.css';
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
 *
 * `simple`: the first steps (owner, 26.12). One person in the home, so nothing to pick: the code is shown at once, with
 * two lines beside it. «Подробнее» opens the whole window.
 */
export function DialSheet({ onClose, phone = false, simple = false }: { onClose: () => void; phone?: boolean; simple?: boolean }) {
    const t = tr.dial;
    const [more, setMore] = useState(false);
    const [view, setView] = useState<DialKey | null>(null);
    const [failure, setFailure] = useState<string | null>(null);
    const [people, setPeople] = useState<Person[] | null>(null);
    const [whose, setWhose] = useState('');
    const [busy, setBusy] = useState<'arm' | 'disarm' | string | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [expired, setExpired] = useState(false);
    // «Подключить пересылку»: the window «Внешний пульт» with its relay step only. A hub without the door takes no relay.
    const [guide, setGuide] = useState(false);
    // The device that took the key while it was shown (owner 19.12): the hub spends the key at the pairing, so the
    // window hides it and says who joined.
    const [joined, setJoined] = useState<string | null>(null);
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
    // While the key is shown, look every few seconds whether a device took it: the key is gone and a device is new.
    useEffect(() => {
        if (!shown || !view) return;
        const before = new Set(view.devices.map((device) => device.id));
        const timer = setInterval(() => {
            api.dialKey().then(
                (fresh) => {
                    if (fresh.key) return;
                    const added = fresh.devices.find((device) => !before.has(device.id));
                    if (added) setJoined(added.name);
                    take(fresh);
                },
                () => undefined,
            );
        }, 3000);
        return () => clearInterval(timer);
    }, [shown, view]);
    // A computer calls through the relay only. A phone also calls the hub's addresses straight.
    const paths = phone ? (view?.paths ?? []) : [];
    const ready = !!view?.name || paths.length > 0;
    const arm = () => {
        setJoined(null);
        void run('arm', () => api.armDial(phone ? whose : undefined));
    };
    const quick = simple && phone && !more && !failure && (!view || !people || (ready && people.length === 1));
    // The simple window was opened for the code: it asks for the key by itself, once.
    const asked = useRef(false);
    useEffect(() => {
        if (!quick || !view || !whose || asked.current) return;
        asked.current = true;
        if (!view.key) arm();
    }, [quick, view, whose]);
    // The key's button stands in step 2 (owner 20.12); the window's foot has a button only once a device took the key.
    const footer = quick ? (
        joined ? (
            <Button kind="dark" onClick={onClose}>
                {tr.onbHub.more.done}
            </Button>
        ) : (
            <Button kind="ghost" onClick={() => setMore(true)}>
                {t.phoneMore}
            </Button>
        )
    ) : ready && !failure && joined ? (
            <button class="btn btn-main" disabled={busy !== null || (phone && !whose)} aria-busy={busy === 'arm' || undefined} onClick={arm}>
                {phone ? t.anotherPhone : t.anotherComputer}
            </button>
        ) : undefined;
    return (
        <Sheet
            title={phone ? t.phoneTitle : t.title}
            wide={!quick}
            onClose={onClose}
            footer={footer}
        >
            {quick ? (
                <PhoneQuick view={view} shown={shown} joined={joined} expired={expired} busy={busy === 'arm'} error={error} onArm={arm} />
            ) : (
            <PairBody
                phone={phone}
                view={view}
                failure={failure}
                door={door && !view?.homeOnly}
                shown={shown}
                joined={joined}
                expired={expired}
                ready={ready}
                paths={paths}
                people={people}
                whose={whose}
                busy={busy}
                error={error}
                onWhose={setWhose}
                onGuide={() => setGuide(true)}
                onHide={() => void run('disarm', () => api.disarmDial())}
                onArm={arm}
                onRemove={(id, name) => void remove(id, name)}
            />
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

/** The phone's code and what to do with it, nothing else: the first steps' window. */
function PhoneQuick({ view, shown, joined, expired, busy, error, onArm }: { view: DialKey | null; shown: boolean; joined: string | null; expired: boolean; busy: boolean; error: string | null; onArm: () => void }) {
    const t = tr.dial;
    if (joined) return <State tone="ok">{t.phoneJoined(joined)}</State>;
    return (
        <>
            <div class="k-dial-pair">
                <div class={`k-dial-qr${shown ? ' is-on' : ''}`}>
                    {shown && view?.line ? (
                        <QrImage text={view.line} label={t.qr} size={176} />
                    ) : expired || error ? (
                        <Button size="sm" busy={busy} onClick={onArm}>
                            {t.newKey}
                        </Button>
                    ) : (
                        <span class="k-spinner" role="status" aria-label={t.reading} />
                    )}
                </div>
                <ol class="k-dial-steps">
                    <li>
                        <Mark n={1} done={false} />
                        <span class="k-dial-step-t">{tr.setHome.phoneAppInstall}</span>
                    </li>
                    <li>
                        <Mark n={2} done={false} />
                        <div class="k-dial-step">
                            <span class="k-dial-step-t">{t.phoneScanStep}</span>
                            <span class="k-dial-step-s">
                                {expired ? t.expired : shown && view?.until ? t.phoneQuickCare(clock(view.until)) : null}
                            </span>
                        </div>
                    </li>
                </ol>
            </div>
            {view && !view.name && <p class="k-sub m-0">{view.homeOnly ? t.phoneSpeaker : t.phoneQuickHome}</p>}
            {error && <Note tone="danger">{error}</Note>}
        </>
    );
}

/** A step's number, a tick once a phone took the key. */
function Mark({ n, done }: { n: number; done: boolean }) {
    return (
        <span class={`k-dial-mark${done ? ' is-done' : ''}`} aria-hidden="true">
            {done ? (
                <svg
                    width="14"
                    height="14"
                    viewBox="0 0 24 24"
                    fill="none"
                    stroke="currentColor"
                    stroke-width="2.5"
                    stroke-linecap="round"
                    stroke-linejoin="round"
                >
                    <path d="M5 12.5l4.5 4.5L19 7.5" />
                </svg>
            ) : (
                n
            )}
        </span>
    );
}

/**
 * «Подключить телефон», laid out to be read at a glance (owner 19.12: «очень нечитаемое окно»): the QR on the left (a
 * place for it until the key is shown), three numbered steps on the right, the care as one small line under them. Then
 * where the phone finds the hub as short rows, and the phones that call it. The line under the QR is copied with a
 * button, not shown: a phone takes the QR.
 */
function PairBody({
    phone,
    view,
    failure,
    door,
    shown,
    joined,
    expired,
    ready,
    paths,
    people,
    whose,
    busy,
    error,
    onWhose,
    onGuide,
    onHide,
    onArm,
    onRemove,
}: {
    phone: boolean;
    view: DialKey | null;
    failure: string | null;
    door: boolean;
    shown: boolean;
    joined: string | null;
    expired: boolean;
    ready: boolean;
    paths: DialPath[];
    people: Person[] | null;
    whose: string;
    busy: string | null;
    error: string | null;
    onWhose: (id: string) => void;
    onGuide: () => void;
    onHide: () => void;
    onArm: () => void;
    onRemove: (id: string, name: string) => void;
}) {
    const t = tr.dial;
    const [copied, setCopied] = useState(false);
    if (failure)
        return (
            <p class="win-callout m-0" role="alert">
                {failure}
            </p>
        );
    if (!view) return <SkeletonRows rows={3} label={t.reading} />;
    if (!ready)
        return (
            <>
                <p class="k-dial-lead">{phone ? (view.homeOnly ? t.phoneSpeaker : t.phoneLeadShort) : t.leadShort}</p>
                <p class="win-callout m-0">{phone ? (view.homeOnly ? t.phoneSpeakerOff : t.phoneNoWay) : t.noName}</p>
                {door && (
                    <div>
                        <Button kind="dark" onClick={onGuide}>
                            {t.connectRelay}
                        </Button>
                    </div>
                )}
            </>
        );
    const copy = (): void => {
        if (!view.line) return;
        void navigator.clipboard?.writeText(view.line).then(() => {
            setCopied(true);
            setTimeout(() => setCopied(false), 1600);
        });
    };
    // The phone's window lists phones, the computer's the computers that call the hub.
    const listed = view.devices.filter((device) => (device.device === 'phone' || !!device.person) === phone);
    return (
        <>
            <p class="k-dial-lead">{phone ? (view.homeOnly ? t.phoneSpeaker : t.phoneLeadShort) : t.leadShort}</p>
            <div class="k-dial-pair">
                <div class={`k-dial-qr${shown ? ' is-on' : ''}${joined ? ' is-joined' : ''}`}>
                    {joined && !shown ? (
                        <span class="k-dial-qr-done" role="status">
                            <span class="k-dial-qr-tick" aria-hidden="true">
                                <svg
                                    width="26"
                                    height="26"
                                    viewBox="0 0 24 24"
                                    fill="none"
                                    stroke="currentColor"
                                    stroke-width="2.25"
                                    stroke-linecap="round"
                                    stroke-linejoin="round"
                                >
                                    <path d="M5 12.5l4.5 4.5L19 7.5" />
                                </svg>
                            </span>
                            <span class="k-dial-qr-done-t">{phone ? t.phoneJoined(joined) : t.computerJoined(joined)}</span>
                            <span class="k-dial-qr-for">{t.keySpent}</span>
                        </span>
                    ) : shown && view.line && !phone ? (
                        <>
                            {/* A computer takes the line, pasted in its «Хабы снаружи»: the line itself, to copy. */}
                            <span class="k-dial-line k-mono">{view.line}</span>
                            <span class="k-dial-qr-for">{view.until ? tr.helpers.keyArmedChip(clock(view.until)) : ''}</span>
                            <span class="k-dial-qr-acts">
                                <Button size="sm" kind="dark" onClick={copy}>
                                    {copied ? t.copied : t.copyShort}
                                </Button>
                                <Button size="sm" kind="ghost" busy={busy === 'disarm'} disabled={busy !== null} onClick={onHide}>
                                    {t.hide}
                                </Button>
                            </span>
                        </>
                    ) : shown && view.line ? (
                        <>
                            <QrImage text={view.line} label={t.qr} size={176} />
                            <span class="k-dial-qr-for">
                                {view.person ? `${t.keyForShort(view.person.name ?? view.person.id)} · ` : ''}
                                {view.until ? tr.helpers.keyArmedChip(clock(view.until)) : ''}
                            </span>
                            <span class="k-dial-qr-acts">
                                <Button size="sm" kind="ghost" onClick={copy}>
                                    {copied ? t.copied : t.copyLine}
                                </Button>
                                <Button size="sm" kind="ghost" busy={busy === 'disarm'} disabled={busy !== null} onClick={onHide}>
                                    {t.hide}
                                </Button>
                            </span>
                        </>
                    ) : (
                        <span class="k-dial-qr-wait" role={expired ? 'status' : undefined}>
                            <svg
                                viewBox="0 0 48 48"
                                width="56"
                                height="56"
                                aria-hidden="true"
                                fill="none"
                                stroke="currentColor"
                                stroke-width="2"
                                stroke-linecap="round"
                            >
                                <path d="M6 16V9a3 3 0 0 1 3-3h7M32 6h7a3 3 0 0 1 3 3v7M42 32v7a3 3 0 0 1-3 3h-7M16 42H9a3 3 0 0 1-3-3v-7" />
                                {phone ? (
                                    <>
                                        <rect x="15" y="15" width="7" height="7" rx="1.5" />
                                        <rect x="26" y="15" width="7" height="7" rx="1.5" />
                                        <rect x="15" y="26" width="7" height="7" rx="1.5" />
                                        <path d="M27 27h2M31 31h2" />
                                    </>
                                ) : (
                                    <path d="M15 19h18M15 24h18M15 29h11" />
                                )}
                            </svg>
                            {expired ? t.expired : phone ? t.qrWaits : t.lineWaits}
                        </span>
                    )}
                </div>
                <ol class="k-dial-steps">
                    {phone ? (
                        <li>
                            <Mark n={1} done={!!joined} />
                            <div class="k-dial-step">
                                <span class="k-dial-step-t">{t.whoseLabel}</span>
                                {people === null ? (
                                    <SkeletonRows rows={1} label={t.reading} />
                                ) : people.length === 0 ? (
                                    <span class="k-dial-step-s">{t.whoseNoPeople}</span>
                                ) : (
                                    <Select
                                        aria-label={t.whoseLabel}
                                        value={whose}
                                        disabled={busy !== null}
                                        onChange={(event) => onWhose((event.target as HTMLSelectElement).value)}
                                    >
                                        <option value="" disabled>
                                            {t.whosePick}
                                        </option>
                                        {people.map((person) => (
                                            <option key={person.id} value={person.id}>
                                                {person.name}
                                            </option>
                                        ))}
                                    </Select>
                                )}
                                <span class="k-dial-step-s">{t.whoseHint}</span>
                            </div>
                        </li>
                    ) : (
                        <li>
                            <Mark n={1} done={!!joined} />
                            <div class="k-dial-step">
                                <span class="k-dial-step-t">{t.computerOpenStep}</span>
                                <span class="k-dial-step-s">{t.computerOpenSub}</span>
                            </div>
                        </li>
                    )}
                    <li>
                        <Mark n={2} done={!!joined} />
                        <div class="k-dial-step">
                            <span class="k-dial-step-t">{shown ? t.newKeyStep : t.show}</span>
                            <span class="k-dial-step-s">{t.showSub}</span>
                            {!joined && (
                                <div class="k-dial-step-act">
                                    <Button size="sm" kind="accent" disabled={busy !== null || (phone && !whose)} busy={busy === 'arm'} onClick={onArm}>
                                        {shown || expired ? t.newKey : t.show}
                                    </Button>
                                </div>
                            )}
                        </div>
                    </li>
                    <li>
                        <Mark n={3} done={!!joined} />
                        <div class="k-dial-step">
                            <span class="k-dial-step-t">{phone ? t.phoneScanStep : t.computerPasteStep}</span>
                            <span class="k-dial-step-s">{phone ? t.phoneCare : t.care}</span>
                        </div>
                    </li>
                </ol>
            </div>
            {phone && !view.name && !view.homeOnly && (
                <div class="k-dial-note">
                    <span>{t.phoneHomeOnly}</span>
                    <Button size="sm" onClick={onGuide}>
                        {t.connectRelay}
                    </Button>
                </div>
            )}
            {error && (
                <p class="win-callout m-0 wrap-anywhere" role="alert">
                    {error}
                </p>
            )}
            <div class="k-dial-rows">
                {phone && (
                <Section title={t.pathsTitle} group>
                    {paths.map((path) => (
                        <Row
                            key={`${path.kind} ${path.addr}`}
                            compact
                            title={t.path[path.kind]}
                            value={<span class="k-mono">{path.addr}</span>}
                        />
                    ))}
                    {view.name && <Row compact title={t.path.relay} value={<span class="k-mono">{view.name}</span>} />}
                </Section>
                )}
                {paths.length > 0 && !view.homeOnly && <p class="k-dial-foot">{t.firewall}</p>}
                <Section title={phone ? t.phonesTitle : t.devices} group>
                    {listed.length === 0 ? (
                        <Row compact title={t.noDevices} />
                    ) : (
                        listed.map((device) => (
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
                                value={
                                    <State tone={device.online ? 'ok' : device.enabled ? 'warn' : 'off'}>
                                        {device.online ? t.online : device.enabled ? t.offline : t.off}
                                    </State>
                                }
                                end={
                                    <Button
                                        size="sm"
                                        kind="ghost"
                                        busy={busy === device.id}
                                        disabled={busy !== null}
                                        onClick={() => onRemove(device.id, device.name)}
                                    >
                                        {t.remove}
                                    </Button>
                                }
                            />
                        ))
                    )}
                </Section>
            </div>
        </>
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
