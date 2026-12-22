// One onboarding → «Привет» (docs/plans/simpler-hub.md, stage 6f, decision 32): DiVi's live face greets in the system's
// language (the choice is in the head), what DiVi can do as one row of marks, a card of the machine the hub runs on with
// its picture, and, on this computer, hearing and voice getting ready as a progress card (stage 6c). The quiet row
// «Уже есть дом DuoWave?» makes this computer a Турбо of a home that already is: the frame looks for the hub in this
// network, then today's `HelperStep` asks its 6 digits; when none is found, the hub's address is typed here
// (`hub-address.ts`).

import type { ComponentChildren } from 'preact';
import { useEffect, useState } from 'preact/hooks';


import { type MachineView, type PartNow, type VariantsView, api } from '../../api';
import { tr } from '../../i18n';
import { KCheck, KMemory, KMic, KTasks, KApps, KWarn } from '../../kit/icons';
import { Chip, Progress, Row } from '../../kit/parts';
import { DuoWaveMark } from '../../ui/duowave';
import { hubAddress } from './hub-address';
import { useStepNav } from './nav';
import { NetworkAccess } from './net-access';
import type { Branch } from './steps';
import '../../ui/onboarding-canvas.css';
import '../../ui/onb-hi.css';

/** «Apple M4 · 16 ГБ ОЗУ · ноутбук»: what the hub runs on; nothing for a speaker or an older gateway. */
export function machineLine(machine: MachineView | null): string | null {
    if (!machine || machine.kind !== 'computer') return null;
    const t = tr.onbHub.machine;
    const parts = [
        machine.chip ?? machine.arch,
        machine.ramGb !== null ? t.ram(machine.ramGb) : null,
        machine.laptop === true ? t.laptop : null,
        machine.tier === 'weak' ? t.weak : null,
    ];
    return parts.filter(Boolean).join(' · ');
}


/**
 * DiVi's face: the live DuoWave mark of the site and the panel's header (mascot/src/characters/deevi/mark.ts, DIVI.md),
 * the same poses and timings. «Привет» plays the hello scene on appearing (looks aside, blinks, winks, smiles with a
 * hop) and then stays lively: looks one way and the other and blinks, sometimes the whole scene again. «Готово»
 * rejoices with a hop at once. With reduced motion the mark stands still. The face fills the box `.oh1-face` sizes.
 */
export function LiveFace({ pose = 'open' }: { pose?: 'open' | 'happy' }) {
    return (
        <span class="oh1-face" aria-hidden="true">
            <DuoWaveMark live size={104} idle="lively" cheer={pose === 'happy'} />
        </span>
    );
}

type Art = 'laptop' | 'imac' | 'pc' | 'server' | 'station';

/** The picture of the machine: a Mac laptop, a Mac on a desk, a Windows computer, a Linux server, a speaker. */
function artOf(branch: Branch, machine: MachineView | null): Art {
    if (branch === 'speaker' || machine?.kind === 'station') return 'station';
    if (!machine) return branch === 'server' ? 'server' : 'laptop';
    if (machine.laptop) return 'laptop';
    if (machine.os === 'mac') return 'imac';
    if (machine.os === 'windows') return 'pc';
    return 'server';
}

/** DiVi on the machine's screen: the accent's one detail of the picture. */
function ScreenFace({ x, y }: { x: number; y: number }) {
    return (
        <>
            <rect x={x} y={y} width="12" height="12" rx="4" fill="var(--k-accent)" />
            <circle cx={x + 4} cy={y + 5} r="1.1" fill="var(--k-on-accent)" />
            <circle cx={x + 8} cy={y + 5} r="1.1" fill="var(--k-on-accent)" />
        </>
    );
}

/** The flat style of «Добавить устройство» (kit/areas/set-home.tsx KindArt): body in the chip colour, quiet lines. */
function MachineArt({ art }: { art: Art }) {
    const body = { fill: 'var(--k-chip)', stroke: 'var(--k-sub)', 'stroke-opacity': 0.55, 'stroke-width': 1.5 };
    return (
        <svg class="oh1-art" viewBox="0 0 120 72" aria-hidden="true" fill="none" stroke-linecap="round" stroke-linejoin="round">
            {art === 'laptop' && (
                <>
                    <ellipse cx="60" cy="66" rx="46" ry="3" fill="var(--k-line-soft)" />
                    <rect x="24" y="8" width="72" height="46" rx="4" {...body} />
                    <rect x="29" y="13" width="62" height="36" rx="2" fill="var(--k-surface)" />
                    <path d="M16 56h88l-6 7H22z" {...body} />
                    <ScreenFace x={54} y={25} />
                </>
            )}
            {art === 'imac' && (
                <>
                    <ellipse cx="60" cy="66" rx="28" ry="3" fill="var(--k-line-soft)" />
                    <path d="M53 50l-3 13h20l-3-13" {...body} />
                    <rect x="20" y="4" width="80" height="48" rx="4" {...body} />
                    <rect x="25" y="9" width="70" height="34" rx="2" fill="var(--k-surface)" />
                    <ScreenFace x={54} y={20} />
                </>
            )}
            {art === 'pc' && (
                <>
                    <ellipse cx="60" cy="66" rx="46" ry="3" fill="var(--k-line-soft)" />
                    <rect x="14" y="8" width="64" height="42" rx="4" {...body} />
                    <rect x="19" y="13" width="54" height="32" rx="2" fill="var(--k-surface)" />
                    <path d="M46 50v8M36 60h20" stroke="var(--k-sub)" stroke-width="1.5" />
                    <rect x="84" y="10" width="24" height="54" rx="4" {...body} />
                    <path d="M90 18h12M90 23h12" stroke="var(--k-sub)" stroke-width="1.5" />
                    <circle cx="96" cy="54" r="2.2" fill="var(--k-sub)" />
                    <ScreenFace x={40} y={23} />
                </>
            )}
            {art === 'server' && (
                <>
                    <ellipse cx="60" cy="66" rx="30" ry="3" fill="var(--k-line-soft)" />
                    <rect x="32" y="6" width="56" height="18" rx="3" {...body} />
                    <rect x="32" y="26" width="56" height="18" rx="3" {...body} />
                    <rect x="32" y="46" width="56" height="18" rx="3" {...body} />
                    <path d="M40 15h3M40 35h3M40 55h3" stroke="var(--k-accent-text)" stroke-width="3" />
                    <path d="M62 12v6M67 12v6M72 12v6M77 12v6M62 32v6M67 32v6M72 32v6M77 32v6M62 52v6M67 52v6M72 52v6M77 52v6" stroke="var(--k-sub)" stroke-width="1.5" />
                </>
            )}
            {art === 'station' && (
                <>
                    <ellipse cx="60" cy="64" rx="17" ry="3" fill="var(--k-line-soft)" />
                    <rect x="44" y="6" width="32" height="58" rx="16" {...body} />
                    <ellipse cx="60" cy="14" rx="10" ry="3.2" stroke="var(--k-accent-text)" stroke-width="2" />
                    <path d="M54 46h12M54 51h12M54 56h12" stroke="var(--k-sub)" stroke-width="1.5" />
                </>
            )}
        </svg>
    );
}

const OS_NAME = { mac: 'macOS', windows: 'Windows', linux: 'Linux' } as const;

/** The card of the machine the hub runs on: its picture, its name, chip and RAM, system and kind. */
function MachineCard({ branch, machine }: { branch: Branch; machine: MachineView | null }) {
    const t = tr.onbHub.hi;
    const m = tr.onbHub.machine;
    const art = artOf(branch, machine);
    const computer = machine?.kind === 'computer' ? machine : null;
    const name =
        art === 'station' ? t.nameSpeaker : branch === 'server' ? t.nameServer : computer?.os === 'mac' ? t.nameMac : t.nameComputer;
    const facts = computer ? [computer.chip ?? computer.arch, computer.ramGb !== null ? m.ram(computer.ramGb) : null].filter(Boolean).join(' · ') : null;
    const sub = art === 'station' ? t.speakerSub : branch === 'server' ? t.serverSub : null;
    return (
        <div class="oh1-machine">
            <MachineArt art={art} />
            <div class="oh1-machine-text">
                <b class="k-h3">{name}</b>
                {facts && <span class="k-sub">{facts}</span>}
                {sub && <span class="k-sub">{sub}</span>}
                {computer && (
                    <span class="oh1-tags">
                        <Chip>{OS_NAME[computer.os]}</Chip>
                        {computer.laptop !== null && <Chip>{computer.laptop ? m.laptop : m.desktop}</Chip>}
                        {computer.tier === 'weak' && <Chip tone="warn">{m.weak}</Chip>}
                    </span>
                )}
            </div>
        </div>
    );
}

/** Hearing, thinking and voice now (`GET /api/v1/speech/variants`), read again while something gets ready. */
export function useParts(on = true): VariantsView | null | undefined {
    const [view, setView] = useState<VariantsView | null | undefined>(undefined);
    useEffect(() => {
        if (!on) return;
        let alive = true;
        let timer = 0;
        const read = () =>
            api.variants().then(
                (next) => {
                    if (!alive) return;
                    setView(next);
                    const going = [next.hearing, next.voice].some((part) => part.state === 'preparing');
                    if (going) timer = window.setTimeout(read, 2500);
                },
                () => alive && setView(null),
            );
        void read();
        return () => {
            alive = false;
            window.clearTimeout(timer);
        };
    }, [on]);
    return view;
}

/** One part of the card «Слух и голос»: its name and model, then the percent, «готов» or what failed. */
function PartLine({ what, part }: { what: string; part: PartNow }) {
    const t = tr.onbHub.hi;
    const ready = part.state === 'ready';
    const failed = part.state === 'failed' || part.state === 'missing';
    const title = part.title ? `${what} · ${part.title}` : what;
    return (
        <div class="oh1-part">
            <div class="oh1-part-line">
                <span class={`oh1-part-mark${ready ? ' is-ready' : failed ? ' is-failed' : ''}`} aria-hidden="true">
                    {ready ? <KCheck size={14} /> : failed ? <KWarn size={14} /> : <span class="oh1-spin" />}
                </span>
                <span class="oh1-part-title">{title}</span>
                <span class="k-sub">{ready ? t.prepReady : failed ? t.prepFailed : part.progress !== undefined ? `${Math.round(part.progress)}%` : t.prepGoing}</span>
            </div>
            {part.state === 'preparing' && <Progress value={part.progress} busy={part.progress === undefined} label={title} />}
        </div>
    );
}

/** Hearing and voice getting ready while the person reads: the progress the hub reports, or one busy line. */
function PrepareCard() {
    const t = tr.onbHub.hi;
    const view = useParts();
    const parts = view ? ([[t.prepHearing, view.hearing], [t.prepVoice, view.voice]] as const).filter(([, part]) => part.side !== 'none' || part.state !== 'missing') : [];
    return (
        <section class="oh1-card oh1-prep" aria-label={t.prepTitle} aria-live="polite">
            <b class="oh1-card-title">{t.prepTitle}</b>
            {parts.length > 0 ? (
                parts.map(([what, part]) => <PartLine key={what} what={what} part={part} />)
            ) : (
                <>
                    <span class="k-sub">{t.preparing}</span>
                    {view === undefined && <Progress busy label={t.prepTitle} />}
                </>
            )}
        </section>
    );
}

export interface Join {
    /** The search for a hub runs. */
    searching: boolean;
    /** It ended with no hub: the address is typed. */
    none: boolean;
}

/** What DiVi can do, one row of marks. */
function CanRow() {
    const t = tr.onbHub.hi;
    const marks: Array<[ComponentChildren, string]> = [
        [<KMic size={15} />, t.canTalk],
        [<KApps size={15} />, t.canApps],
        [<KTasks size={15} />, t.canTasks],
        [<KMemory size={15} />, t.canMemory],
    ];
    return (
        <ul class="oh1-can" aria-label={t.canLabel}>
            {marks.map(([icon, word]) => (
                <li key={word}>
                    {icon}
                    {word}
                </li>
            ))}
        </ul>
    );
}

export function HiStep({ branch, machine, join, onJoin, onAddress }: { branch: Branch; machine: MachineView | null; join: Join | null; onJoin: (on: boolean) => void; onAddress: (hub: { address: string; port: number }) => void }) {
    const t = tr.onbHub.hi;
    const ob = tr.onboarding;
    const [typed, setTyped] = useState('');
    const [wrong, setWrong] = useState(false);
    useStepNav({}, []);
    const go = () => {
        const hub = hubAddress(typed);
        setWrong(!hub);
        if (hub) onAddress(hub);
    };
    return (
        <div class="oh1">
            <section class="oh1-hello">
                <LiveFace />
                <h1 class="h1 oh1-title">{t.title}</h1>
                <p class="lead">{t.lead}</p>
                <CanRow />
            </section>
            <section class="oh1-side">
                <span class="oh1-cap">{branch === 'computer' ? t.computer : branch === 'speaker' ? t.speaker : t.server}</span>
                <div class="oh1-card">
                    <MachineCard branch={branch} machine={machine} />
                </div>
                {branch === 'computer' && <PrepareCard />}
                {branch !== 'speaker' &&
                    (!join ? (
                        <div class="oh1-join">
                            <Row title={t.joinTitle} sub={t.joinSub} onClick={() => onJoin(true)} />
                        </div>
                    ) : (
                        <section class="oh1-card" aria-label={t.joinTitle}>
                            <b class="oh1-card-title">{t.joinTitle}</b>
                            {/* The hub is looked for in the home network: what keeps it out shows here, with its way back. */}
                            <NetworkAccess pictures={false} />
                            {join.searching ? (
                                <div class="oh1-part-line" role="status">
                                    <span class="oh1-part-mark" aria-hidden="true">
                                        <span class="oh1-spin" />
                                    </span>
                                    <span class="oh1-part-title">{t.joinSearching}</span>
                                </div>
                            ) : (
                                <form
                                    class="oh1-field"
                                    onSubmit={(event) => {
                                        event.preventDefault();
                                        go();
                                    }}
                                >
                                    <label for="onb-hub-address">{join.none ? t.joinNone : ob.byAddressLabel}</label>
                                    <input
                                        id="onb-hub-address"
                                        class="input"
                                        autoFocus
                                        autocomplete="off"
                                        spellcheck={false}
                                        placeholder="100.101.102.103"
                                        value={typed}
                                        aria-invalid={wrong || undefined}
                                        onInput={(event) => {
                                            setTyped((event.target as HTMLInputElement).value);
                                            setWrong(false);
                                        }}
                                    />
                                    <span class={wrong ? 'small onb-code-shy' : 'small'} role={wrong ? 'alert' : undefined}>
                                        {wrong ? ob.byAddressWrong : ob.byAddressNote}
                                    </span>
                                    <div class="oh1-actions">
                                        <button type="submit" class="dw-btn dw-btn-light" disabled={!typed.trim()}>
                                            {ob.byAddressGo}
                                        </button>
                                        <button type="button" class="btn-ghost" onClick={() => onJoin(false)}>
                                            {t.joinBack}
                                        </button>
                                    </div>
                                </form>
                            )}
                            {join.searching && (
                                <button type="button" class="btn-ghost oh1-back" onClick={() => onJoin(false)}>
                                    {t.joinBack}
                                </button>
                            )}
                        </section>
                    ))}
            </section>
        </div>
    );
}
