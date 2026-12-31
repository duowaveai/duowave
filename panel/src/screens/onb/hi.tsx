// The first screen, «Привет» (docs/plans/onboarding-simple.md): DiVi says hello and shows the computer the hub runs on
// with its hearing and voice getting ready; at the right stands one card, the sign-in, because a model is the only thing
// DiVi cannot pick by itself. Everything else is in «Расширенные настройки» and in the window of the key. Under the card:
// «Пока без входа», and «Уже есть хаб DuoWave?», which makes this computer a Турбо of a hub that already is: the frame
// looks for it in this network, then today's `HelperStep` asks its 6 digits; when none is found, its address is typed
// here (`hub-address.ts`). On a speaker there is no card: who answers is asked on the next step.

import type { ComponentChildren } from 'preact';
import { useEffect, useState } from 'preact/hooks';

import { type MachineView, type PartNow, type VariantsView, api } from '../../api';
import { thisIsMac } from '../../device-word';
import { tr } from '../../i18n';
import { KApps, KCheck, KMemory, KTasks, KWarn, KWave } from '../../kit/icons';
import { Button, Input } from '../../kit/parts';
import { type Machine, MachineArt, SpeakerArt, useOwnSpeaker } from '../../machines';
import { DuoWaveMark } from '../../ui/duowave';
import { useBrainConnect } from '../brain-connect';
import { hearingWhy } from './hearing-voice';
import { type HubTyped, hubAddress } from './hub-address';
import { useOnboarding, useStepNav } from './nav';
import { NetworkAccess } from './net-access';
import { tapOwnSignIn, useOwnSignIn } from './own-sign-in';
import { SignInCard, type SignInWindow, SignInWindows, useSignedIn } from './sign-in-card';
import { type Branch, partShown, waitsForLanguage } from './steps';
import '../../ui/onboarding-canvas.css';
import '../../ui/onb-hi.css';
import '../../ui/onb-steps.css';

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

/** The picture of a computer: a laptop, a Mac as it looks, a Windows computer, a Linux server. */
function artOf(branch: Branch, machine: MachineView | null): Machine {
    if (machine?.kind !== 'computer') return branch === 'server' ? 'server' : 'laptop';
    if (machine.laptop) return 'laptop';
    if (machine.os === 'mac') return machine.form ?? 'imac';
    if (machine.os === 'windows') return 'pc';
    return 'server';
}

/** Hearing, thinking and voice now (`GET /api/v1/speech/variants`), read again while something gets ready or waits. */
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
                    const going = [next.hearing, next.voice].some((part) => part.state === 'preparing' || waitsForLanguage(part));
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

/** One part of the machine's card: «Слух готов» with a mark, or its percent over a thin line. */
function PartLine({ what, part }: { what: string; part: PartNow }) {
    const t = tr.onbSteps.hi;
    const ready = part.state === 'ready';
    const failed = part.state === 'failed' || part.state === 'missing';
    const percent = part.state === 'preparing' && part.progress !== undefined ? Math.round(part.progress) : null;
    return (
        <span class="os-part">
            <span class="os-part-line">
                <span>{what}</span>
                <span class={ready ? 'is-ready' : failed ? 'is-failed' : undefined}>
                    {ready ? t.partReady : failed ? t.partFailed : percent !== null ? `${percent}%` : t.partGoing}
                    {ready ? <KCheck size={13} /> : failed ? <KWarn size={13} /> : null}
                </span>
            </span>
            {!ready && !failed && (
                <span class={`os-bar${percent === null ? ' is-busy' : ''}`} aria-hidden="true">
                    <span style={percent === null ? undefined : { width: `${Math.max(3, percent)}%` }} />
                </span>
            )}
        </span>
    );
}

/** The machine the hub runs on: its picture, name, chip and RAM, and hearing and voice getting ready. */
function MachineCard({ branch, machine }: { branch: Branch; machine: MachineView | null }) {
    const t = tr.onbSteps.hi;
    const speaker = branch === 'speaker' || machine?.kind === 'station';
    // The hub's own speaker in its own look: the one it names, or the only one there is yet.
    const own = useOwnSpeaker();
    const view = useParts(!speaker);
    const computer = machine?.kind === 'computer' ? machine : null;
    const name = speaker ? t.speaker : branch === 'server' ? t.server : t.thisComputer;
    const facts = computer ? [computer.chip ?? computer.arch, computer.ramGb !== null ? tr.onbHub.machine.ram(computer.ramGb) : null].filter(Boolean).join(' · ') : null;
    const light = !!view?.hearing.title && hearingWhy(view.hearing.title) === 'whisperSmall';
    const parts = view
        ? ([[light ? t.lightHearing : t.hearing, view.hearing], [t.voice, view.voice]] as const).filter(([, part]) => partShown(part))
        : [];
    return (
        <div class="os-machine">
            {speaker ? <SpeakerArt class="oh1-art" look={own?.look} model={own?.deviceModel} lit /> : <MachineArt machine={artOf(branch, machine)} class="oh1-art" />}
            <span class="os-machine-text">
                <b>{name}</b>
                {(speaker ? t.speakerSub : facts) && <span>{speaker ? t.speakerSub : facts}</span>}
            </span>
            {parts.length > 0 && (
                <span class="os-parts" aria-live="polite">
                    {parts.map(([what, part]) => (
                        <PartLine key={what} what={what} part={part} />
                    ))}
                </span>
            )}
        </div>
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
    const t = tr.onbSteps.hi;
    const marks: Array<[ComponentChildren, string]> = [
        [<KWave size={16} />, t.canTalk],
        [<KApps size={16} />, t.canApps],
        [<KTasks size={16} />, t.canTasks],
        [<KMemory size={16} />, t.canMemory],
    ];
    return (
        <ul class="os-can" aria-label={t.canLabel}>
            {marks.map(([icon, word]) => (
                <li key={word}>
                    {icon}
                    {word}
                </li>
            ))}
        </ul>
    );
}

/** «Подключиться к хабу»: the search in this network, then the hub's address by hand. */
function JoinCard({ join, onAgain, onBack, onAddress }: { join: Join; onAgain: () => void; onBack: () => void; onAddress: (hub: HubTyped) => Promise<void> }) {
    const t = tr.onbSteps.join;
    const ob = tr.onboarding;
    const [typed, setTyped] = useState('');
    const [wrong, setWrong] = useState(false);
    const [asking, setAsking] = useState(false);
    const go = () => {
        const hub = hubAddress(typed);
        setWrong(!hub);
        if (!hub) return;
        setAsking(true);
        void onAddress(hub).finally(() => setAsking(false));
    };
    return (
        <section class="os-card" aria-label={t.title}>
            <h2>{t.title}</h2>
            <p>{t.about}</p>
            {/* The hub is looked for in the home network: what keeps it out shows here, with its way back. */}
            <NetworkAccess onAllowed={onAgain} />
            {join.searching ? (
                <div class="oh1-part-line" role="status">
                    <span class="oh1-part-mark" aria-hidden="true">
                        <span class="oh1-spin" />
                    </span>
                    <span class="oh1-part-title">{t.searching}</span>
                </div>
            ) : (
                <form
                    class="oh1-field"
                    onSubmit={(event) => {
                        event.preventDefault();
                        go();
                    }}
                >
                    <label for="onb-hub-address">{join.none ? t.none : t.address}</label>
                    <span class="os-line">
                        <Input
                            id="onb-hub-address"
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
                        <Button type="submit" kind="dark" busy={asking} disabled={!typed.trim()}>
                            {ob.byAddressGo}
                        </Button>
                    </span>
                    <span class={wrong ? 'small onb-code-shy' : 'small'} role={wrong ? 'alert' : undefined}>
                        {wrong ? ob.byAddressWrong : ob.byAddressNote}
                    </span>
                </form>
            )}
            <span class="os-line">
                <button type="button" class="btn-ghost oh1-back" onClick={onBack}>
                    {tr.onbSteps.back}
                </button>
                {!join.searching && (
                    <button type="button" class="btn-ghost oh1-back" onClick={onAgain}>
                        {ob.searchAgain}
                    </button>
                )}
            </span>
        </section>
    );
}

export function HiStep({ branch, machine, join, onJoin, onAddress }: { branch: Branch; machine: MachineView | null; join: Join | null; onJoin: (on: boolean) => void; onAddress: (hub: HubTyped) => Promise<void> }) {
    const t = tr.onbSteps.hi;
    const { signed } = useOnboarding();
    const speaker = branch === 'speaker';
    const brain = useBrainConnect();
    const own = useOwnSignIn(!!brain.workingOn('duowave'));
    const [win, setWin] = useState<SignInWindow | null>(null);
    // A model answers after what was done here: the steps go on by themselves.
    const { acted } = useSignedIn(brain, () => {
        setWin(null);
        signed?.(true);
    });
    useStepNav(
        speaker
            ? {}
            : {
                  hideNext: !brain.answering,
                  onNext: () => (signed?.(true), false),
                  advanced: join ? undefined : () => setWin('advanced'),
              },
        [speaker, brain.answering, !!join],
    );
    return (
        <div class={`os-hi${speaker ? ' is-one' : ''}`}>
            <section class="os-hello">
                {/* Eight presses on the face show DuoWave's own sign-in (own-sign-in.ts): a hidden option, so no button. */}
                <span class="os-face" onClick={() => tapOwnSignIn()}>
                    <LiveFace />
                </span>
                <h1>{t.title}</h1>
                <p class="os-lead">{t.lead}</p>
                <CanRow />
                <MachineCard branch={branch} machine={machine} />
            </section>
            {!speaker && (
                <section class="os-side">
                    {join ? (
                        <JoinCard join={join} onAgain={() => onJoin(true)} onBack={() => onJoin(false)} onAddress={onAddress} />
                    ) : (
                        <>
                            <SignInCard
                                brain={brain}
                                own={own}
                                title={t.cardTitle}
                                text={branch === 'server' ? t.cardTextServer : t.cardText}
                                onAct={acted}
                                onWindow={setWin}
                            />
                            {!brain.answering && (
                                <p class="os-under">
                                    <button type="button" class="os-link" onClick={() => signed?.(false)}>
                                        {t.later}
                                    </button>
                                    <span>{branch === 'server' ? t.laterNoteServer : t.laterNote}</span>
                                </p>
                            )}
                            <p class="os-under is-row">
                                <span>{t.joinAsk}</span>
                                <button type="button" class="os-link" onClick={() => onJoin(true)}>
                                    {t.join}
                                </button>
                            </p>
                        </>
                    )}
                    <SignInWindows
                        brain={brain}
                        own={own}
                        server={branch === 'server'}
                        mac={thisIsMac()}
                        win={win}
                        onAct={acted}
                        onWindow={setWin}
                    />
                </section>
            )}
        </div>
    );
}
