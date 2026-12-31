// Adding a speaker (docs/plans/one-interface-devices.md, stage D6; boards `DevAddSpeaker`, `SetAdd`): one flow in a
// window, on today's code (home-ears.tsx before). The hub looks for speakers in the home network itself; a speaker
// with plain Alice gets DuoWave over SSH and hears for the home at once (the move «в ухо», its steps shown); a speaker
// with its own DuoWave says a code, typed here; then only the room and who answers, and a check by voice. A speaker
// not in the list is connected by its address in the former connect window. Every call goes to this computer's
// gateway past the pass (`ownCall`): it is the computer that reaches the speaker. Nobody sees the word «ухо».

import { useEffect, useRef, useState } from 'preact/hooks';

import { ApiError, api, can, ownCall, problemOf } from '../api';
import type { FoundStation, HomeDevices, MoveJob, PairCodeAsked, PairCodeLook, PanelMode, Station } from '../api';
import { useFaceName } from '../face/state';
import { centreOf, readHomeDevices, useHomeDevices } from '../home-devices';
import { tr } from '../i18n';
import { ChoiceGroup, ChoiceRow, Done } from '../kit/areas/set-home';
import { KSpeakerPill } from '../kit/areas/set-home';
import { KCheck } from '../kit/icons';
import { Button, ChipButton, Chips, Field, Input, Note, Row, Section, SkeletonRows, State, Tile } from '../kit/parts';
import { usePanel } from '../shell/context';
import { drawingOf } from '../stations';
import { askAtOnce } from '../ui/permissions';
import { Sheet } from '../ui/sheet';
import { ConnectSheet } from './connect';
import { NetworkAccess } from './onb/net-access';
import { MoveProgress } from './placement';

interface Found extends FoundStation {
    /** Its own DuoWave answers (its /health is our gateway's). */
    gateway: boolean;
    port: number;
}

/** A speaker for people: the name it was given, else its model («Станция Лайт 2»), and only then its address. */
const nameOf = (station: FoundStation): string => station.name ?? (station.txt?.platform ? drawingOf(null, station.txt.platform).title : station.address);

/**
 * The speakers of the home network that are not in the home: found by this computer, each probed for its own DuoWave.
 * `asked`: the person began this search, so a Mac may ask about the home network now (docs/plans/permissions.md).
 */
function useFound(view: HomeDevices | undefined, round: number, asked = false): Found[] | null {
    const panel = usePanel();
    const [found, setFound] = useState<Found[] | null>(null);
    const known = (panel.stations ?? []).map((station) => station.lastAddress).filter(Boolean) as string[];
    const key = [...known].sort().join();
    // The hub on a speaker is no ear of itself, so it is not among the stations: the home's devices name it by its own
    // id (hand checks of 28.12, finding 74: the hub was offered to its own home).
    const ours = (view?.devices ?? []).map((device) => device.gatewayId).filter(Boolean) as string[];
    useEffect(() => {
        if (!can('stations.manage')) return;
        let alive = true;
        void (async () => {
            try {
                if (asked) await askAtOnce('localNetwork');
                const { stations } = await ownCall<{ stations: FoundStation[] }>('GET', `/api/v1/stations/connect/discover${asked ? '?asked=1' : ''}`);
                const outside = stations.filter((station) => !known.includes(station.address)).slice(0, 6);
                const probed = await Promise.all(
                    outside.map(async (station): Promise<Found | null> => {
                        const probe = await ownCall<{ gateway: boolean; id?: string | null; port: number }>('GET', `/api/v1/placement/probe?address=${encodeURIComponent(station.address)}`).catch(() => null);
                        if (probe?.id && ours.includes(probe.id)) return null;
                        return { ...station, gateway: !!probe?.gateway, port: probe?.port ?? 8790 };
                    }),
                );
                if (alive) setFound(probed.filter((station): station is Found => station !== null));
            } catch {
                if (alive) setFound([]);
            }
        })();
        return () => {
            alive = false;
        };
    }, [key, round, ours.join()]);
    return found;
}

/** «На ней обычная Алиса», «На ней уже DuoWave со своим домом», «Нужен root…». */
function foundLine(station: Found): string {
    const t = tr.device;
    if (station.gateway) return t.foundOwn;
    return station.ssh === null ? t.foundRoot : t.foundPlain;
}

/** The body of its model, known by its firmware; its colour nobody has told yet. */
function FoundPicture({ station }: { station: Found }) {
    const { Small, drawn } = drawingOf(null, station.txt?.platform);
    return drawn ? <Small /> : <KSpeakerPill size={16} />;
}

/** «Нашёл в сети» of the list (board `SetDevices`): each speaker found with «Добавить в дом». None found — no part. */
export function FoundRows({ view, onAdd }: { view: HomeDevices; onAdd: (address: string) => void }) {
    const found = useFound(view, 0);
    if (!found || found.length === 0) return null;
    return (
        <Section title={tr.device.foundTitle} group>
            {found.map((station) => (
                <Row
                    key={station.address}
                    icon={<Tile><FoundPicture station={station} /></Tile>}
                    title={nameOf(station)}
                    sub={foundLine(station)}
                    end={
                        station.gateway || station.ssh !== null ? (
                            <Button size="sm" onClick={() => onAdd(station.address)}>
                                {tr.device.addToHome}
                            </Button>
                        ) : undefined
                    }
                />
            ))}
        </Section>
    );
}

type Step = { kind: 'install'; station: Found } | { kind: 'code'; station: Found } | { kind: 'room'; address: string; name: string } | { kind: 'manual'; address?: string } | { kind: 'root' };

/**
 * «Добавить колонку»: the speakers found, then the way that fits the chosen one, then its room and who answers.
 * `first` — the address of a speaker chosen in the list: its step opens at once.
 */
export function AddSpeakerWindow({ first, onClose }: { first?: string; onClose: () => void }) {
    const t = tr.device;
    const [round, setRound] = useState(0);
    const [step, setStep] = useState<Step | null>(null);
    const opened = useRef(false);
    // A speaker goes on as an ear only of a hub that is a speaker. A hub that is a computer connects plain Alice by the
    // connect window, the speaker's voice sent to it (owner's hand check 01.12: «Хаб дома не на колонке» on «Поставить»).
    const { view } = useHomeDevices();
    const found = useFound(view, round, true);
    const again = (): void => setRound((n) => n + 1);
    const hubOnSpeaker = centreOf(view)?.kind === 'station';
    const pick = (station: Found): void => {
        if (station.gateway) setStep({ kind: 'code', station });
        else if (station.ssh === null) setStep({ kind: 'root' });
        else if (!hubOnSpeaker) setStep({ kind: 'manual', address: station.address });
        else setStep({ kind: 'install', station });
    };
    useEffect(() => {
        if (opened.current || !first || !found) return;
        const station = found.find((entry) => entry.address === first);
        if (station) {
            opened.current = true;
            pick(station);
        }
    }, [found, first]);
    const joined = (station: Found): void => {
        void readHomeDevices();
        setStep({ kind: 'room', address: station.address, name: nameOf(station) });
    };
    return (
        <>
            <Sheet title={t.addSpeaker} about={found ? t.foundCount(found.length) : t.searching} onClose={onClose}>
                <NetworkAccess onAllowed={again} />
                {!found ? (
                    <SkeletonRows rows={2} icon label={t.searching} />
                ) : (
                    found.length > 0 && (
                        <Section title={t.found} group>
                            {found.map((station, index) => (
                                <Row
                                    key={station.address}
                                    icon={<Tile><FoundPicture station={station} /></Tile>}
                                    title={nameOf(station)}
                                    sub={foundLine(station)}
                                    end={
                                        station.gateway || station.ssh !== null ? (
                                            <Button size="sm" kind={index === 0 ? 'dark' : 'plain'} aria-label={`${t.add} ${nameOf(station)}`} onClick={() => pick(station)}>
                                                {t.add}
                                            </Button>
                                        ) : (
                                            <Button size="sm" kind="ghost" onClick={() => pick(station)}>
                                                {t.whatIsIt}
                                            </Button>
                                        )
                                    }
                                />
                            ))}
                        </Section>
                    )
                )}
                <Section group>
                    <Row title={t.notListed} value={t.notListedValue} onClick={() => setStep({ kind: 'manual' })} />
                    {found && (
                        <Row title={t.searchAgain} onClick={again} chevron={false} />
                    )}
                </Section>
            </Sheet>
            {step?.kind === 'install' && <InstallStep station={step.station} onDone={() => joined(step.station)} onClose={() => setStep(null)} />}
            {step?.kind === 'code' && <CodeStep station={step.station} onDone={() => joined(step.station)} onClose={() => setStep(null)} />}
            {step?.kind === 'room' && <RoomStep address={step.address} name={step.name} onDone={onClose} onClose={() => setStep(null)} />}
            {step?.kind === 'root' && (
                <Sheet title={t.whatIsIt} onClose={() => setStep(null)}>
                    <Note>{t.rootAbout}</Note>
                </Sheet>
            )}
            {step?.kind === 'manual' && (
                <ConnectSheet
                    initial={step.address ? { address: step.address, gateway: '' } : undefined}
                    onClose={() => setStep(null)}
                    onConnected={() => {
                        void readHomeDevices();
                        onClose();
                    }}
                    onOpenBrain={() => setStep(null)}
                />
            )}
        </>
    );
}

/** 2а. Plain Alice on the speaker: what changes, then DuoWave goes on it over SSH and it hears for the home. */
function InstallStep({ station, onDone, onClose }: { station: Found; onDone: () => void; onClose: () => void }) {
    const t = tr.device;
    const [job, setJob] = useState<MoveJob | null>(null);
    const [error, setError] = useState<string | null>(null);
    useEffect(() => {
        if (!job) return;
        if (job.status === 'done') return onDone();
        if (job.status !== 'running') return;
        const timer = window.setInterval(() => {
            void ownCall<MoveJob>('GET', `/api/v1/placement/move/${encodeURIComponent(job.id)}`)
                .then(setJob)
                .catch(() => undefined);
        }, 1500);
        return () => window.clearInterval(timer);
    }, [job?.id, job?.status]);
    const start = async (): Promise<void> => {
        setError(null);
        try {
            setJob(await ownCall<MoveJob>('POST', '/api/v1/placement/move', { to: 'ear', address: station.address }));
        } catch (e) {
            setError(problemOf(e));
        }
    };
    const running = job?.status === 'running';
    return (
        <Sheet
            title={nameOf(station)}
            onClose={onClose}
            dismissable={!running}
            footer={
                !job || job.status === 'failed' ? (
                    <>
                        <span class="k-win-grow" />
                        <Button onClick={onClose}>{t.cancel}</Button>
                        <Button kind="dark" onClick={() => void start()}>
                            {t.install}
                        </Button>
                    </>
                ) : undefined
            }
        >
            {/* What happens, before the button (memory: checks before the action). */}
            <Section title={t.changes} group>
                <Row icon={<Tile><KCheck size={16} /></Tile>} title={t.changeInstall} sub={t.changeInstallSub} />
                <Row icon={<Tile><KCheck size={16} /></Tile>} title={t.changeVoice} sub={t.changeVoiceSub} />
                <Row icon={<Tile><KCheck size={16} /></Tile>} title={t.changeBack} sub={t.changeBackSub} />
            </Section>
            {job && (
                <Section title={t.progress}>
                    <MoveProgress job={job} />
                </Section>
            )}
            {error && <Note tone="danger">{error}</Note>}
        </Sheet>
    );
}

/** 2б. Its own DuoWave on the speaker: its home gives way to this one; the speaker says a code, typed here. */
function CodeStep({ station, onDone, onClose }: { station: Found; onDone: () => void; onClose: () => void }) {
    const t = tr.device;
    const [asked, setAsked] = useState<PairCodeAsked | null>(null);
    const [digits, setDigits] = useState<string[]>(['', '', '', '', '', '']);
    const [busy, setBusy] = useState<'ask' | 'enter' | 'say' | null>(null);
    const [error, setError] = useState<string | null>(null);
    const boxes = useRef<Array<HTMLInputElement | null>>([]);
    const ask = async (): Promise<void> => {
        setError(null);
        setBusy('ask');
        try {
            setAsked(await ownCall<PairCodeAsked>('POST', '/api/v1/placement/pair-code', { address: station.address, port: station.port, kind: 'ear' }));
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(null);
        }
    };
    useEffect(() => {
        void ask();
    }, []);
    useEffect(() => {
        if (!asked) return;
        let alive = true;
        const timer = window.setInterval(() => {
            void ownCall<PairCodeLook>('GET', `/api/v1/placement/pair-code/${encodeURIComponent(asked.id)}`)
                .then((look) => {
                    if (!alive) return;
                    if (look.joined) onDone();
                    else if (look.status === 'denied' || look.status === 'closed') setError(look.why ?? null);
                })
                .catch(() => undefined);
        }, 2500);
        return () => {
            alive = false;
            window.clearInterval(timer);
        };
    }, [asked?.id]);
    const code = digits.join('');
    const enter = async (): Promise<void> => {
        if (!asked || busy || code.length !== 6) return;
        setBusy('enter');
        setError(null);
        try {
            await ownCall('POST', `/api/v1/placement/pair-code/${encodeURIComponent(asked.id)}`, { code });
            onDone();
        } catch (e) {
            setError(problemOf(e));
            if (!(e instanceof ApiError && e.status === 403)) setDigits(['', '', '', '', '', '']);
        } finally {
            setBusy(null);
        }
    };
    const say = async (): Promise<void> => {
        if (!asked) return;
        setBusy('say');
        try {
            await ownCall('POST', `/api/v1/placement/pair-code/${encodeURIComponent(asked.id)}/say`, {});
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(null);
        }
    };
    const put = (index: number, value: string): void => {
        const typed = value.replace(/\D/g, '');
        const next = digits.slice();
        if (typed.length > 1) {
            // A pasted code fills the boxes from this one on.
            typed.split('').slice(0, 6 - index).forEach((digit, at) => (next[index + at] = digit));
            setDigits(next);
            boxes.current[Math.min(5, index + typed.length)]?.focus();
            return;
        }
        next[index] = typed;
        setDigits(next);
        if (typed && index < 5) boxes.current[index + 1]?.focus();
    };
    return (
        <Sheet
            title={nameOf(station)}
            onClose={onClose}
            footer={
                <>
                    <span class="k-win-grow" />
                    <Button onClick={onClose}>{t.cancel}</Button>
                    <Button kind="dark" busy={busy === 'enter'} disabled={!asked || code.length !== 6} onClick={() => void enter()}>
                        {t.connect}
                    </Button>
                </>
            }
        >
            <Note tone="warn">
                <p class="k-h3">{t.ownHomeTitle}</p>
                <p class="k-text">{t.ownHomeText}</p>
            </Note>
            <Section title={t.codeSection}>
                <div class="k-group k-dev-code-box">
                    <p class="k-text">{asked?.told?.spoken === false ? t.codeSilent : t.codeLead}</p>
                    <div class="k-dev-digits" role="group" aria-label={t.codeSection}>
                        {digits.map((digit, index) => (
                            <input
                                key={index}
                                ref={(element) => {
                                    boxes.current[index] = element;
                                }}
                                class="k-input is-mono k-dev-digit"
                                inputMode="numeric"
                                autocomplete={index === 0 ? 'one-time-code' : 'off'}
                                aria-label={t.codeDigit(index + 1)}
                                value={digit}
                                disabled={!asked || busy === 'enter'}
                                onInput={(event) => put(index, (event.currentTarget as HTMLInputElement).value)}
                                onKeyDown={(event) => {
                                    if (event.key === 'Backspace' && !digits[index] && index > 0) boxes.current[index - 1]?.focus();
                                    if (event.key === 'Enter') void enter();
                                }}
                            />
                        ))}
                    </div>
                    <div class="k-dev-code-foot">
                        <span class="k-sub">{t.codeTime}</span>
                        <Button size="sm" busy={busy === 'say'} disabled={!asked} onClick={() => void say()}>
                            {t.sayAgain}
                        </Button>
                    </div>
                </div>
            </Section>
            {!asked && busy === 'ask' && <SkeletonRows rows={1} label={t.reading} />}
            {error && <Note tone="danger">{error}</Note>}
        </Sheet>
    );
}

/**
 * 3. Two questions and a check: the room (its name is the speaker's name) and who answers there, then «Скажите:
 * «Алиса, как дела?»». The speaker's record is found by its address once the hub has it.
 */
function RoomStep({ address, name, onDone, onClose }: { address: string; name: string; onDone: () => void; onClose: () => void }) {
    const panel = usePanel();
    const t = tr.device;
    const character = useFaceName(panel.version, tr.onbTry.wake.computer, can('station.view'));
    const [station, setStation] = useState<Station | null>(null);
    const [room, setRoom] = useState<string | null>(null);
    const [own, setOwn] = useState('');
    const [mode, setMode] = useState<PanelMode | null>(null);
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [saved, setSaved] = useState(false);
    useEffect(() => {
        let alive = true;
        const read = (): void => {
            api.stations().then(
                (list) => {
                    if (!alive) return;
                    const found = list.find((entry) => entry.lastAddress === address);
                    if (found) setStation(found);
                },
                () => undefined,
            );
        };
        read();
        const timer = window.setInterval(() => !station && read(), 3000);
        return () => {
            alive = false;
            window.clearInterval(timer);
        };
    }, [address]);
    const rooms = t.rooms;
    const chosenName = room === 'own' ? own.trim() : room;
    const save = async (): Promise<void> => {
        if (!station) return onDone();
        setBusy(true);
        setError(null);
        try {
            if (chosenName) await api.updateStation(station.device, { name: chosenName });
            if (mode) await api.setHomeRoom(station.device, { mode });
            await readHomeDevices();
            setSaved(true);
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    return (
        <Sheet
            title={t.roomTitle}
            about={name}
            onClose={onClose}
            footer={
                <>
                    <span class="k-win-grow" />
                    {saved ? (
                        <Button kind="dark" onClick={onDone}>
                            {t.done}
                        </Button>
                    ) : (
                        <Button kind="dark" busy={busy} onClick={() => void save()}>
                            {t.done}
                        </Button>
                    )}
                </>
            }
        >
            {!station && <SkeletonRows rows={1} label={t.reading} />}
            <Section title={t.room}>
                <Chips label={t.room}>
                    {rooms.map((entry) => (
                        <ChipButton key={entry} filter selected={room === entry} onClick={() => setRoom(entry)}>
                            {entry}
                        </ChipButton>
                    ))}
                    <ChipButton filter selected={room === 'own'} onClick={() => setRoom('own')}>
                        {t.roomOwn}
                    </ChipButton>
                </Chips>
                {room === 'own' && (
                    <Field label={t.roomOwnLabel}>{(id) => <Input id={id} value={own} data-autofocus onInput={(event) => setOwn((event.currentTarget as HTMLInputElement).value)} />}</Field>
                )}
            </Section>
            <Section title={t.whoAnswers}>
                <ChoiceGroup label={t.whoAnswers}>
                    <ChoiceRow checked={mode === 'relay'} title={t.modeRelay} sub={t.answersAlice} onPick={() => setMode('relay')} />
                    <ChoiceRow checked={mode === 'gateway' || mode === null} title={t.modeGateway} sub={t.answersBoth(character)} onPick={() => setMode('gateway')} />
                    <ChoiceRow checked={mode === 'own'} title={t.modeOwn} sub={t.answersOwn(character)} onPick={() => setMode('own')} />
                </ChoiceGroup>
            </Section>
            <Section title={t.check}>
                <div class="k-note">
                    <div>
                        <p class="k-text">{t.checkSay(mode === 'own' ? character : tr.wizard.alice)}</p>
                        {saved ? <Done>{t.checkWaiting}</Done> : <State tone="off">{t.checkWaiting}</State>}
                    </div>
                </div>
            </Section>
            {error && <Note tone="danger">{error}</Note>}
        </Sheet>
    );
}
