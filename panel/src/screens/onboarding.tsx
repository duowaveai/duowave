// «Первые шаги» (docs/plans/onboarding.md; one onboarding since docs/plans/simpler-hub.md, stage 6): one screen over the
// whole panel, styled as the canvas «Онбординг» (ui/onboarding-canvas.css). The frame is here: the head with DiVi and
// the language, the step in the middle, the strip of steps and «Назад» · «Дальше» at the bottom. Four steps on every
// branch, three without a sign-in (onb/steps.ts, docs/plans/onboarding-simple.md); the branch is picked by itself from
// `GET /api/v1/machine` and where the panel runs. A step talks to the frame through screens/onb/nav.tsx. Where the person stopped is kept in the panel's memory
// (onb/record.ts): closed half way, the desk; «Вид» → «Пройти первые шаги ещё раз» opens them again.

import { useEffect, useRef, useState } from 'preact/hooks';

import { ApiError, FoundStation, MachineView, PairCodeAsked, PairCodeLook, StationGatewayView, api, can, problemOf, stationCall } from '../api';
import { drawingOf } from '../stations';
import { LANGUAGES, language, setLanguage, tr, useLanguage } from '../i18n';
import { KSliders } from '../kit/icons';
import { usePanel } from '../shell/context';
import { flushPanelMemory, recalled, remember } from '../shell/memory';
import { OnbRecord, RECORD, closeRecord, openRecord, patchRecord, readRecord } from './onb/record';
import { Boundary } from '../shell/slot';
import { noteVoiceInput } from '../voice-input';
import { AgentStep } from './onb/agent-step';
import { DictationStep } from './onb/dictation-step';
import { DoneStep } from './onb/done';
import { EntryStep } from './onb/entry';
import { FirstStep } from './onb/first';
import { adviceOf } from './onb/hearing-voice';
import { HiStep } from './onb/hi';
import { SpeakerHubStep } from './onb/speaker-hub';
import { type Branch, type StepId, branchOf, resumeAt, stepNamed, stepsOf } from './onb/steps';
import { Choice, OnboardingContext, StepNav, StepNavContext } from './onb/nav';
import { avoidStations, resumeLink } from './onb/speaker';
import { TurboStep } from './onb/turbo';
import { StatusStep } from './onb/status';
import { actionable, usePermissions } from '../ui/permissions';
import { ONBOARDING, TOP_VIA, VIA } from '../via';
import { InstallPill } from '../magicplace/pill';
import '../ui/onboarding-canvas.css';

/**
 * The onboarding's record (onb/record.ts): the branch, the step, the steps done and what goes on in the background.
 * No record: the steps are done or closed. It is written from the first screen: a language change recreates the panel
 * (main.tsx), a restart of the app or the gateway opens the steps again at the same step.
 */
type Saved = OnbRecord;
const KEY = RECORD;

const BRANCHES: Branch[] = ['computer', 'speaker', 'server'];
const isBranch = (value: unknown): value is Branch => BRANCHES.includes(value as Branch);

/**
 * «Пройти заново» over a home that is set up (remark 10 of the 19.11 test): the steps from «Привет», with what is done
 * marked: thinking chosen, a speaker connected. The home's data stay as they are.
 */
function againDone(panel: ReturnType<typeof usePanel>): StepId[] {
    const thinks = !!panel.health?.brain && panel.health.brain.provider !== 'none' && panel.health.brain.provider !== 'echo';
    return thinks ? ['hi'] : [];
}

/**
 * Open the first steps from «Вид» (or from anywhere): the panel listens for this event (app.tsx). In a speaker's window
 * on a Turbo they are not there: the computer's panel leads them, the window goes there with `?onboarding` (via.ts).
 */
export const OPEN_ONBOARDING = 'duowave:onboarding';
export function openOnboarding(): void {
    if (VIA) {
        const top = TOP_VIA ? window : (window.top ?? window);
        top.location.assign(`${location.pathname}?onboarding`);
        return;
    }
    // «Пройти заново»: over what already is. Steps not finished (a record) open as they were.
    if (!readRecord()) remember(KEY, { again: true } as Partial<Saved>);
    window.dispatchEvent(new Event(OPEN_ONBOARDING));
}

/** The first steps are not finished: after a reload the panel opens them again, at the same step. */
export function onboardingPending(): boolean {
    return !!recalled<Saved>(KEY);
}

// ─── Значки холста ─────────────────────────────────────────────

const ICONS = {
    laptop: (
        <>
            <rect x="3" y="5" width="18" height="11" rx="2" />
            <path d="M2 19h20" />
        </>
    ),
    speaker: (
        <>
            <rect x="6" y="3" width="12" height="18" rx="6" />
            <path d="M9.5 15h5" />
        </>
    ),
    speakerOnly: (
        <>
            <rect x="6" y="3" width="12" height="18" rx="6" />
            <path d="M9.5 15h5" />
            <circle cx="12" cy="9" r="1.2" />
        </>
    ),
    check: <path d="M5 12.5l4.5 4.5L19 7.5" />,
    warn: <path d="M12 7v6M12 16.5v.5" />,
    wave: <path d="M4 10v4M8 7v10M12 4v16M16 7v10M20 10v4" />,
    mic: (
        <>
            <rect x="9" y="3" width="6" height="11" rx="3" />
            <path d="M5 11a7 7 0 0 0 14 0M12 18v3" />
        </>
    ),
    spark: <path d="M12 3l1.8 5.2L19 10l-5.2 1.8L12 17l-1.8-5.2L5 10l5.2-1.8z" />,
    close: <path d="M6 6l12 12M18 6 6 18" />,
    down: <path d="M6 9.5l6 6 6-6" />,
};

function Ico({ name, size = '' }: { name: keyof typeof ICONS; size?: 'sm' | 'lg' | '' }) {
    return (
        <svg class={`ico${size ? ` ico-${size}` : ''}`} viewBox="0 0 24 24" aria-hidden="true">
            {ICONS[name]}
        </svg>
    );
}

/** ДиВи холста: лайм и глаза-капсулы, моргает. */
export function Divi({ size = 26, mood = 'blink' }: { size?: number; mood?: 'blink' | 'think' | 'hop' | 'sleep' }) {
    return (
        <span class={`divi ${mood}`} style={{ width: `${size}px`, height: `${size}px` }}>
            <svg viewBox="0 0 256 256" aria-hidden="true">
                <path class="divi-body" d="M116 40H140A68 68 0 0 1 208 108V148A68 68 0 0 1 140 216H116A68 68 0 0 1 48 148V108A68 68 0 0 1 116 40Z" />
                <path class="divi-eye divi-eyes" d="M98 110V138M158 110V138" />
            </svg>
        </span>
    );
}

/**
 * A language was picked in the head of these steps: the home has it already. Kept outside the component: a change of
 * the language recreates the panel.
 */
let homeLanguagePicked = false;

/**
 * A new home begins in the computer's own language, and fetches no hearing for it until these steps settle it: on
 * leaving «Привет», or once this computer joined a home. A language settled before stays.
 */
async function settleGuess(): Promise<void> {
    if (!can('settings.edit')) return;
    await api
        .language()
        .then((home) => (home.guessed ? api.settleLanguage() : undefined))
        .catch(() => undefined);
}

// ─── Рамка ─────────────────────────────────────────────────────

export function Onboarding({ onClose }: { onClose: () => void }) {
    const panel = usePanel();
    const current = useLanguage();
    const onStation = panel.health?.placement?.role === 'station';
    const [saved] = useState(() => readRecord());
    // «Пройти заново»: the record says so and no step is open yet; the address `?onboarding` with no record too.
    const [again] = useState(() => (saved?.again && !saved.step) || (ONBOARDING && !saved));
    // The branch (decision 28): the machine's facts, and whether the panel runs in the app on the hub's own computer.
    // An older gateway without `/machine` (404): what the panel knows. A record's branch stays.
    const [machine, setMachine] = useState<MachineView | null | undefined>(undefined);
    useEffect(() => {
        api.machine().then(setMachine, () => setMachine(null));
    }, []);
    const [step, setStepNow] = useState<StepId | null>(null);
    const savedBranch = isBranch(saved?.branch) ? saved.branch : null;
    const [permsSettled, setPermsSettled] = useState(onStation || !!savedBranch);
    const perms = usePermissions(!onStation && (!permsSettled || step === 'first' || step === 'dictation'));
    useEffect(() => {
        if (perms.view || perms.failed) setPermsSettled(true);
    }, [perms.view, perms.failed]);
    // An older gateway does not answer the list quickly: no wait longer.
    useEffect(() => {
        const timer = window.setTimeout(() => setPermsSettled(true), 3000);
        return () => window.clearTimeout(timer);
    }, []);
    const branch: Branch | null = savedBranch ?? (machine !== undefined && permsSettled ? branchOf(machine, onStation, actionable(perms.view)) : null);
    // «Пока без входа»: the steps without the agent and the first phrase (onb/steps.ts).
    const [later, setLater] = useState(!again && !!saved?.later);
    const steps = branch ? stepsOf(branch, later) : [];
    const [done, setDone] = useState<StepId[]>([]);
    // The steps are open: the panel remembers it at once, before «Дальше» (see Saved).
    useEffect(() => {
        if (again) remember(KEY, { ...saved, choice: 'computer', step: 'hi', again: true } satisfies Saved);
        else openRecord({ choice: 'computer', step: 'hi' });
    }, []);
    // The first step once the branch is known: «Привет», or where a record stopped (an old record at its first step not
    // done).
    useEffect(() => {
        if (!branch || step !== null) return;
        const list = stepsOf(branch, later);
        const first = again ? 'hi' : resumeAt(list, saved);
        const passed = again ? againDone(panel) : [...new Set((saved?.done ?? []).map((id) => stepNamed(id, list)).filter((id): id is StepId => !!id))];
        setStepNow(first);
        setDone(passed);
        patchRecord({ branch, step: first, done: passed });
    }, [branch]);
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const [nav, setNav] = useState<StepNav | null>(null);
    // This computer joined a home by its code: «Что даёт этот компьютер», then «Ваш дом» and the home's desk. The
    // record keeps the place (`joined`): a sign-in again after the home's copy goes on from here.
    const [turbo, setTurboNow] = useState<{ key: string; name: string; status?: boolean } | null>(again ? null : (saved?.joined ?? null));
    const setTurbo = (next: { key: string; name: string; status?: boolean }) => {
        setTurboNow(next);
        patchRecord({ joined: next });
        void settleGuess();
    };
    const main = useRef<HTMLElement>(null);

    // The speaker's connection and move are led by the panel (screens/onb/speaker.tsx): a reload goes on by its mark.
    useEffect(() => void resumeLink().catch(() => undefined), []);

    // «Подключиться к дому» on «Привет»: the search of this network runs only once asked (macOS asks for the local
    // network then, not before).
    const [joining, setJoining] = useState(false);
    const scan = useScan(joining && step === 'hi');
    const [byAddress, setByAddress] = useState<Found | null>(null);
    const helper = byAddress ?? (joining ? scan.withGateway[0] : undefined);
    const helperShown = step === 'hi' && !!helper && (!!byAddress || !scan.helperDeclined);

    // This computer is already in a home (set up in the speaker's panel, then signed in here): straight to «Ваш дом»;
    // a centre that is a computer — straight to the desk. Not on «Пройти заново»: there the person walks the steps.
    const helperKey = panel.role.role === 'helper' ? (panel.role.station?.key ?? null) : undefined;
    useEffect(() => {
        if (onStation || again || turbo || helperKey === undefined || step !== 'hi' || done.length > 0) return;
        if (helperKey === null) {
            finish();
            panel.go('home');
            return;
        }
        setTurbo({ key: helperKey, name: panel.role.station?.name ?? '', status: true });
    }, [helperKey, step === null]);

    const index = Math.max(0, step ? steps.indexOf(step) : 0);
    const go = (next: StepId, list: StepId[] = steps) => {
        // A step passed by «Дальше» goes into the record: after a restart the strip shows its ✓.
        const passed = step && list.indexOf(next) > index && !done.includes(step) ? [...done, step] : done;
        setStepNow(next);
        setDone(passed);
        setProblem(null);
        setNav(null);
        patchRecord({ branch: branch ?? undefined, step: next, done: passed });
        main.current?.scrollTo({ top: 0 });
    };
    /** The end, finished or skipped, to the gateway (`setup.done`): the branch, the language and the choices. */
    const report = (outcome: 'finished' | 'skipped') => {
        if (!branch || !can('settings.edit')) return;
        const picks = readRecord()?.picks ?? [];
        const at = outcome === 'skipped' ? (step ?? undefined) : undefined;
        void api
            .models()
            .then(
                (view) => {
                    const now = adviceOf(view, language());
                    return picks.map((pick) =>
                        pick.what === 'hearing' && now.hearing ? { ...pick, picked: now.hearing.card.model } : pick.what === 'voice' && now.voice ? { ...pick, picked: now.voice.card.id } : pick,
                    );
                },
                () => picks,
            )
            .then((all) => api.setupDone({ branch, outcome, at, lang: language(), picks: all }))
            .catch(() => undefined);
    };
    const finish = () => {
        closeRecord();
        // At once, not after a pause: a reload right after × would bring the steps back otherwise.
        void flushPanelMemory();
        // A speaker may hold a record from the computer's panel: done there too, or its panel (a phone) opens them.
        const station = panel.role.role === 'helper' ? panel.role.station?.key : undefined;
        if (station) void stationCall(station, 'PATCH', '/api/v1/panel/state', { [KEY]: null }).catch(() => undefined);
        onClose();
    };
    /**
     * The language in the head is the panel's and the home's together (owner, 25.12): an English panel over a Russian
     * home offered Russian voices, and they read the English sample. The home first: refused, neither changes. A
     * computer that joined a home leaves that home's language alone, and so does a person who may not set it up.
     */
    const pickLanguage = async (code: string): Promise<void> => {
        setProblem(null);
        try {
            if (can('settings.edit') && !turbo && panel.role.role !== 'helper') {
                await api.setLanguage(code);
                homeLanguagePicked = true;
            }
            await setLanguage(code);
        } catch (error) {
            setProblem(problemOf(error));
        }
    };
    /**
     * This computer's hub listens by itself: the home's language is settled, the voice comes from this computer
     * (the old door «Начать»). Said on leaving «Привет» and on × there.
     */
    const settleHere = async () => {
        if (branch !== 'computer' || !can('station.mode')) return settleGuess();
        if (!homeLanguagePicked) await api.settleLanguage().catch(() => undefined);
        await api
            .setTalkInput('computer')
            .then((answer) => noteVoiceInput(answer.input))
            .catch(() => undefined);
    };
    /** On from the sign-in, or without one: the steps are other ones, and each list goes on from its second step. */
    const signed = async (yes: boolean) => {
        if (!branch) return;
        if (step === 'hi') await settleHere();
        setLater(!yes);
        patchRecord({ later: !yes || undefined });
        const list = stepsOf(branch, !yes);
        go(list[1], list);
    };
    // The last step's button says «Открыть стол» (decision 38): the desk, where DiVi waits at the bottom.
    const forward = () => {
        if (index < steps.length - 1) return go(steps[index + 1]);
        report('finished');
        finish();
        panel.go('desk');
    };
    const closeSteps = async (): Promise<void> => {
        if (step === 'hi' && !done.includes('hi')) await settleHere();
        report('skipped');
        finish();
    };

    /** «Дальше»: the step's own first. */
    const next = async () => {
        setBusy(true);
        setProblem(null);
        try {
            if (nav?.onNext) {
                const stay = (await nav.onNext()) === false;
                if (stay) return;
            }
            if (step === 'hi') await settleHere();
            forward();
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(false);
        }
    };
    const back = () => {
        if (nav?.onBack && nav.onBack() === false) return;
        if (index > 0) go(steps[index - 1]);
    };

    const choice: Choice = branch === 'speaker' ? 'station' : 'computer';
    const labels = steps.map((id) => tr.onbSteps.names[id]);
    const last = index === steps.length - 1;
    return (
        <OnboardingContext.Provider
            value={{
                choice,
                wake: branch === 'speaker' ? 'station' : 'computer',
                next: forward,
                leave: (section) => (finish(), section && panel.go(section)),
                goTo: (to) => {
                    const named = stepNamed(to, steps);
                    if (named) go(named);
                },
                signed: (yes) => void signed(yes),
            }}
        >
            <StepNavContext.Provider value={setNav}>
                <div class="onb" role="dialog" aria-modal="true" aria-label={tr.onboarding.title}>
                    <header class="onb-top">
                        <span class="ob-brand">
                            <Divi />
                            DuoWave
                        </span>
                        {/* A folded install: no dock in the first steps, its course is here. */}
                        <InstallPill place="onb" />
                        {/* The language as one button with its list (owner, 19.12): fourteen names did not fit a row. */}
                        <label class="ob-lang">
                            <select aria-label={tr.settings.languageLabel} value={current} onChange={(event) => void pickLanguage((event.currentTarget as HTMLSelectElement).value)}>
                                {LANGUAGES.map((language) => (
                                    <option key={language.code} value={language.code} lang={language.code}>
                                        {language.name}
                                    </option>
                                ))}
                            </select>
                            <Ico name="down" size="sm" />
                        </label>
                        <button type="button" class="round-btn onb-x" aria-label={tr.onboarding.close} title={tr.onboarding.close} onClick={() => void closeSteps()}>
                            <Ico name="close" size="sm" />
                        </button>
                    </header>

                    <main class="onb-main" ref={main}>
                        {(saved?.again || again) && index === 0 && (
                            <p class="small onb-again" role="status">
                                {tr.onboarding.againLead}
                            </p>
                        )}
                        {/* A built-in part fell (a field missing in the gateway's answer): the step says so, «Дальше» works. */}
                        <Boundary key={step} name={`onboarding.${step}`} fallback={<p class="card small">{tr.onboarding.stepFailed}</p>}>
                            {turbo?.status ? (
                                <StatusStep
                                    centre={turbo.key}
                                    onDone={() => {
                                        finish();
                                        panel.go('home');
                                    }}
                                />
                            ) : turbo ? (
                                <TurboStep station={turbo.key} name={turbo.name} onDone={() => setTurbo({ ...turbo, status: true })} />
                            ) : helperShown ? (
                                <HelperStep
                                    key={helper.address}
                                    found={helper}
                                    onNo={() => {
                                        // A typed hub: «нет» only closes it.
                                        if (byAddress) {
                                            setByAddress(null);
                                            return;
                                        }
                                        // «Это новый дом»: a speaker in another home is not touched.
                                        avoidStations(scan.withGateway.map((station) => station.address));
                                        scan.declineHelper();
                                    }}
                                    onLinked={(joined) => {
                                        // The centre is a computer: it leads this Turbo by itself, no speaker's steps.
                                        if (joined.computer) {
                                            report('finished');
                                            finish();
                                            panel.go('home');
                                        } else setTurbo(joined);
                                    }}
                                />
                            ) : !branch || step === null ? (
                                <p class="small" role="status">
                                    {tr.onboarding.searching}
                                </p>
                            ) : step === 'hi' ? (
                                <HiStep
                                    branch={branch}
                                    machine={machine ?? null}
                                    join={joining ? { searching: !scan.done, none: scan.done && scan.withGateway.length === 0 } : null}
                                    onJoin={(on) => {
                                        setJoining(on);
                                        if (on) scan.again();
                                    }}
                                    onAddress={(hub) =>
                                        setByAddress({ address: hub.address, name: hub.address, txt: { role: 'centre' }, gatewayPort: hub.port, computer: true, typed: true })
                                    }
                                />
                            ) : step === 'speaker' ? (
                                <SpeakerHubStep />
                            ) : step === 'entry' ? (
                                <EntryStep />
                            ) : step === 'agent' ? (
                                <AgentStep machine={machine ?? null} />
                            ) : step === 'dictation' ? (
                                <DictationStep perms={perms} machine={machine ?? null} />
                            ) : step === 'first' ? (
                                <FirstStep branch={branch} perms={perms} />
                            ) : (
                                <DoneStep branch={branch} machine={machine ?? null} />
                            )}
                        </Boundary>
                    </main>

                    {!helperShown && !turbo && branch && step !== null && (
                        <footer class={`onb-foot${nav?.secondary ? ' crowded' : ''}`}>
                            <div class="steps" aria-label={tr.onboarding.title}>
                                {labels.map((label, at) => {
                                    // Passed: before the current one or marked in the record (after a restart, «Пройти заново»).
                                    const passed = at < index || done.includes(steps[at]);
                                    const now = at === index;
                                    return (
                                        <span key={label} class="onb-step-wrap">
                                            <span class={`step${passed && !now ? ' done' : now ? ' now' : ''}`} aria-current={now ? 'step' : undefined}>
                                                <i>{passed && !now ? '✓' : at + 1}</i>
                                                {label}
                                            </span>
                                            {at < labels.length - 1 && <span class="step-gap" />}
                                        </span>
                                    );
                                })}
                            </div>
                            <div class="onb-dots" aria-hidden="true">
                                {steps.map((id, at) => (
                                    <i key={id} class={at < index ? 'done' : at === index ? 'now' : ''} />
                                ))}
                            </div>
                            <nav class="ob-nav">
                                {problem && (
                                    <span class="small onb-problem" role="alert">
                                        {problem}
                                    </span>
                                )}
                                {nav?.advanced && (
                                    <button type="button" class="btn-ghost onb-adv" onClick={nav.advanced}>
                                        <KSliders size={16} />
                                        {tr.onbSteps.advanced}
                                    </button>
                                )}
                                {(index > 0 || nav?.onBack) && !nav?.hideBack && (
                                    <button type="button" class="btn-ghost" onClick={back}>
                                        {tr.onboarding.back}
                                    </button>
                                )}
                                {nav?.secondary && (
                                    <button type="button" class="dw-btn dw-btn-lg dw-btn-light" onClick={nav.secondary.onClick}>
                                        {nav.secondary.label}
                                    </button>
                                )}
                                {!nav?.hideNext && (
                                    <button
                                        type="button"
                                        class={`dw-btn dw-btn-lg ${nav?.soft ? 'dw-btn-light is-soft' : 'dw-btn-accent'} onb-next`}
                                        disabled={busy || !!nav?.disabled || !!nav?.busy}
                                        aria-busy={nav?.busy || undefined}
                                        onClick={() => void next()}
                                    >
                                        {nav?.busy && <span class="mark mark-busy onb-next-spin" aria-hidden="true" />}
                                        {nav?.label ?? (last ? tr.onbSteps.done.open : tr.onboarding.next)}
                                    </button>
                                )}
                            </nav>
                        </footer>
                    )}
                </div>
            </StepNavContext.Provider>
        </OnboardingContext.Provider>
    );
}

// ─── Поиск колонок ─────────────────────────────────────────────

interface Found extends FoundStation {
    /** Порт и версия шлюза DuoWave на колонке, если он там есть. */
    gatewayPort?: number;
    version?: string | null;
    /** Центр дома — компьютер или сервер (его объявление `_duowave._tcp`), а не колонка. */
    computer?: boolean;
    /** Хаб введён по адресу (docs/plans/self-host.md, этап 1): этот компьютер ему окно, «Помогать» выключено. */
    typed?: boolean;
}

interface Scan {
    done: boolean;
    /** Колонки в сети. */
    found: FoundStation[];
    /** Колонки, на которых уже работает шлюз DuoWave. */
    withGateway: Found[];
    helperDeclined: boolean;
    declineHelper: () => void;
    /**
     * «Искать снова»: поиск идёт при открытии шага, а хаб, что включили позже, без него был виден только после
     * перезапуска (находка 6 проверки шага 11).
     */
    again: () => void;
    /** Почему поиск ничего не мог найти: на Mac — нет «Локальной сети» у DuoWave, на Windows — брандмауэр. */
    whyNone: string | null;
}

function useScan(enabled: boolean): Scan {
    const panel = usePanel();
    const [found, setFound] = useState<FoundStation[] | null>(null);
    const [withGateway, setWithGateway] = useState<Found[]>([]);
    const [declined, setDeclined] = useState(false);
    const [round, setRound] = useState(0);
    const [whyNone, setWhyNone] = useState<string | null>(null);
    // Компьютер уже связан с колонкой — помогать нечему предлагать.
    const linked = !!panel.health?.placement?.station || panel.role.role === 'helper';
    useEffect(() => {
        if (!enabled || !can('stations.manage')) {
            setFound([]);
            return;
        }
        let alive = true;
        // Поиск начинается (в том числе после шага «Разрешения» или «Назад» на него): «Ищу…», а не прошлое «не нашлось».
        setFound(null);
        void (async () => {
            try {
                const { stations, homes = [], whyNone: why } = await api.discoverStations(true);
                if (!alive) return;
                setFound(stations);
                setWithGateway([]);
                setWhyNone(why ?? null);
                if (linked) return;
                const probed = await Promise.all(
                    stations.slice(0, 6).map(async (station): Promise<Found | null> => {
                        const probe = await api.probeStation(station.address).catch(() => null);
                        if (!probe?.gateway) return null;
                        // Ухо дома (этап 6): дом — у его центра, его и предлагаем, а не ухо.
                        if (probe.earOf) {
                            const centre = await api.probeStation(probe.earOf.address, probe.earOf.port).catch(() => null);
                            return centre?.gateway
                                ? { address: probe.earOf.address, name: undefined, txt: {}, ssh: null, gatewayPort: centre.port, version: centre.version }
                                : null;
                        }
                        return { ...station, gatewayPort: probe.port, version: probe.version };
                    }),
                );
                // Центр на компьютере или сервере: его объявление говорит роль, порт и версию.
                const computers: Found[] = homes
                    .filter((home) => home.txt.role === 'centre')
                    .map((home) => ({
                        ...home,
                        name: home.txt.name || home.txt.home || home.name,
                        gatewayPort: Number(home.txt.port) || undefined,
                        version: home.txt.version ?? null,
                        computer: true,
                    }));
                const all = [...probed.filter((entry): entry is Found => entry !== null), ...computers];
                const unique = all.filter((entry, at) => all.findIndex((other) => other.address === entry.address) === at);
                if (alive) setWithGateway(unique);
            } catch {
                if (alive) setFound([]);
            }
        })();
        return () => {
            alive = false;
        };
    }, [enabled, round]);
    return {
        done: found !== null,
        found: found ?? [],
        withGateway,
        helperDeclined: declined,
        declineHelper: () => setDeclined(true),
        whyNone,
        again: () => {
            setFound(null);
            setRound((now) => now + 1);
        },
    };
}

/**
 * Колонка для людей: имя, что ей дали, а без него — модель («Станция Лайт 2»), и только потом адрес. Метку прошивки
 * `YandexIOReceiver-<серийный>` поиск именем не считает (gateway/src/stations/connect/discovery.rs; первые шаги 24.11).
 */
const nameOf = (station: FoundStation): string =>
    station.name ?? (station.txt?.platform ? drawingOf(null, station.txt.platform).title : station.address);

// ─── Схема «Как это будет» ─────────────────────────────────────

/** Карточка схемы: лайм — своё дома, янтарь — через интернет, пунктир — не нужно. */
interface MapNode {
    x: number;
    y: number;
    w: number;
    title: string;
    sub: string;
    tone: 'own' | 'out' | 'dim';
}

type MapLink = [number, number, number, number, boolean, string];

/** Схема доски: дом и облако, четыре карточки, связи, точки бегут по связям, ДиВи — где он живёт. */
export function PlaceMap({ nodes, links, badge, home, label }: { nodes: MapNode[]; links: MapLink[]; badge: { x: number; y: number }; home: string; label: string }) {
    const m = tr.onboarding.map;
    return (
        <svg class="map" viewBox="0 0 360 244" role="img" aria-label={label}>
            <rect class="zone-home" x="4" y="22" width="214" height="200" rx="20" />
            <rect class="zone-cloud" x="228" y="22" width="128" height="200" rx="20" />
            <text class="zt" x="16" y="42">
                {m.home}
            </text>
            <text class="zs" x="16" y="55">
                {home}
            </text>
            <text class="zt" x="292" y="42" text-anchor="middle">
                {m.cloud}
            </text>
            <text class="zs" x="292" y="55" text-anchor="middle">
                {m.viaInternet}
            </text>
            {links.map(([x1, y1, x2, y2, own]) => (
                <line key={`${x1}-${y1}-${x2}-${y2}`} class={own ? 'ln-own' : 'ln-net'} x1={x1} y1={y1} x2={x2} y2={y2} />
            ))}
            {nodes.map((node) => (
                <g key={node.title}>
                    <rect class={node.tone === 'dim' ? 'nd-dim' : `nd nd-${node.tone}`} x={node.x} y={node.y} width={node.w} height="56" rx="15" />
                    <text class={node.tone === 'dim' ? 'nt-dim' : 'nt'} x={node.x + 10} y={node.y + 26}>
                        {node.title}
                    </text>
                    <text class={node.tone === 'dim' ? 'ns-dim' : 'ns'} x={node.x + 10} y={node.y + 42}>
                        {node.sub}
                    </text>
                </g>
            ))}
            {links.map(([x1, y1, x2, y2, own, run]) => (
                <circle key={run} class={`${own ? 'pk' : 'pk-out'} ${run}`} cx={(x1 + x2) / 2} cy={(y1 + y2) / 2} r="4" />
            ))}
            <circle class="badge-ring" cx={badge.x} cy={badge.y} r="13" />
            <svg x={badge.x - 11} y={badge.y - 11} width="22" height="22" viewBox="0 0 256 256" aria-hidden="true">
                <path class="divi-body" d="M116 40H140A68 68 0 0 1 208 108V148A68 68 0 0 1 140 216H116A68 68 0 0 1 48 148V108A68 68 0 0 1 116 40Z" />
                <path class="divi-eye" d="M98 110V138M158 110V138" />
            </svg>
        </svg>
    );
}

// ─── «На колонке уже работает DuoWave» (доска Helper) ──────────

function HelperStep({
    found,
    onNo,
    onLinked,
}: {
    found: Found;
    onNo: () => void;
    onLinked: (station: { key: string; name: string; computer?: boolean }) => void;
}) {
    const t = tr.onboarding;
    const m = t.map;
    const name = nameOf(found);
    const port = found.gatewayPort ?? 8790;
    // Код вместо пароля пульта (этапы 2–3 плана home-setup-flow): компьютер просит дом, центр говорит код. Колонка со
    // старым DuoWave кода не знает — тогда пароль её пульта, как раньше.
    const [mode, setMode] = useState<'code' | 'password'>('code');
    const [asked, setAsked] = useState<PairCodeAsked | null>(null);
    const [look, setLook] = useState<PairCodeLook | null>(null);
    const [code, setCode] = useState('');
    const [password, setPassword] = useState('');
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    // Центр-компьютер связывается с этим компьютером сам (ключ подключения): своей колонки тут нет — шаги закончены.
    const linked = (view: StationGatewayView | { helper?: boolean; key?: string }) =>
        onLinked({ key: 'key' in view && view.key ? view.key : '', name, computer: 'helper' in view && !!view.helper });
    const askNow = async (): Promise<void> => {
        setError(null);
        setWrong(null);
        setCodeShy(false);
        setLook(null);
        setCode('');
        try {
            setAsked(await api.pairCode(found.address, port, undefined, found.typed));
        } catch (e) {
            setAsked(null);
            setError(problemOf(e));
        }
    };
    useEffect(() => {
        if (mode === 'code' && !asked) void askNow();
    }, [mode]);
    // Пока ждём: «Разрешить» в пульте дома впускает без кода — компьютер узнаёт об этом сам.
    useEffect(() => {
        if (!asked || mode !== 'code') return;
        let alive = true;
        const timer = window.setInterval(() => {
            void api
                .pairCodeLook(asked.id)
                .then((fresh) => {
                    if (!alive) return;
                    setLook(fresh);
                    if (fresh.joined && fresh.station) linked(fresh.station);
                })
                .catch(() => undefined);
        }, 2500);
        return () => {
            alive = false;
            window.clearInterval(timer);
        };
    }, [asked?.id, mode]);
    const digits = code.replace(/\D/g, '');
    const closed = !!look && (look.status === 'denied' || look.status === 'closed');
    /**
     * «Подключить к дому» с пустым или неполным кодом (замечание 13 после 0.18.1: кнопка была выключена, и нажатие
     * молчало): поле подсвечено, под ним — что ввести и где этот код взять. Начали вводить снова — подсветка уходит.
     */
    const [codeShy, setCodeShy] = useState(false);
    /**
     * Код не подошёл (замечание 13: неверный код тоже молчал — ответ дома был мелко внизу, а поле пустело): ответ — под
     * полем, поле подсвечено, введённое остаётся выделенным, чтобы поправить цифру. Третий неверный закрывает запрос —
     * тогда строка «закрыт» и что делать дальше.
     */
    const [wrong, setWrong] = useState<string | null>(null);
    const codeWhere = !asked
        ? ''
        : asked.told?.spoken
          ? t.helperCodeWhereSpoken(name)
          : asked.told?.window
            ? t.helperCodeWhereWindow
            : asked.told?.printed
              ? t.helperCodeWherePrinted
              : t.helperCodeWhereSilent;
    const enter = async (): Promise<void> => {
        if (!asked || busy) return;
        if (digits.length !== 6) {
            setCodeShy(true);
            document.getElementById('onb-code')?.focus();
            return;
        }
        setBusy(true);
        setError(null);
        try {
            linked(await api.pairCodeEnter(asked.id, digits));
        } catch (e) {
            const fresh = await api.pairCodeLook(asked.id).catch(() => null);
            if (fresh) setLook(fresh);
            if (e instanceof ApiError && e.status === 403) {
                // Закрыт третьим неверным — это скажет строка «закрыт»; иначе — сколько попыток осталось.
                if (fresh?.status !== 'closed' && fresh?.status !== 'denied')
                    setWrong(fresh?.status === 'pending' ? t.helperCodeWrong(fresh.triesLeft) : problemOf(e));
            } else setError(problemOf(e));
            window.setTimeout(() => (document.getElementById('onb-code') as HTMLInputElement | null)?.select(), 0);
        } finally {
            setBusy(false);
        }
    };
    const sayAgain = async (): Promise<void> => {
        if (!asked) return;
        await api.pairCodeSay(asked.id).catch((e) => setError(problemOf(e)));
    };
    const byPassword = async (): Promise<void> => {
        setBusy(true);
        setError(null);
        try {
            linked(await api.pairStation(found.address, port, password, ''));
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    const lead = !asked
        ? t.helperAsking
        : asked.told?.spoken
          ? t.helperCodeLead(name)
          : asked.told?.window
            ? t.helperCodeWindow
            : asked.told?.printed
              ? t.helperCodePrinted
              : t.helperCodeSilent(name);
    return (
        <div class="onb-split">
            <section class="onb-col" style={{ maxWidth: '540px', gap: '16px' }}>
                <div class="scan" style={{ alignSelf: 'flex-start' }}>
                    <span class="dot dot-ok" />
                    <span>
                        {t.helperFound} <b>«{name}»</b>
                        {found.version ? ` · ${t.helperVersion(found.version)}` : ''}
                    </span>
                </div>
                <h1 class="h2">{found.computer ? t.helperTitleComputer(name) : t.helperTitle(name)}</h1>
                <p class="lead" style={{ fontSize: '15px', lineHeight: 1.55 }}>
                    {t.helperAbout}
                </p>
                <div class="card card-tight" style={{ padding: '4px 18px' }}>
                    <ul class="checks">
                        {(
                            [
                                ['wave', t.helperVoice, t.helperVoiceSub],
                                ['mic', t.helperEar, t.helperEarSub],
                                ['spark', t.helperHeavy, t.helperHeavySub],
                            ] as const
                        ).map(([icon, title, sub]) => (
                            <li key={title}>
                                <span class="mark mark-ok">
                                    <Ico name={icon} size="sm" />
                                </span>
                                <span>
                                    <span class="t">{title}</span>
                                    <br />
                                    <span class="s">{sub}</span>
                                </span>
                            </li>
                        ))}
                    </ul>
                </div>
                <p class="small" style={{ margin: 0 }}>
                    {t.helperStays}
                </p>
            </section>

            <section class="card onb-col" style={{ maxWidth: '480px', gap: '14px', padding: '24px' }}>
                <PlaceMap
                    nodes={[
                        { x: 36, y: 60, w: 150, title: m.stationNamed(name), sub: m.stationMain, tone: 'own' },
                        { x: 36, y: 148, w: 150, title: m.thisComputer, sub: m.helper, tone: 'own' },
                        { x: 232, y: 60, w: 120, title: m.models, sub: m.modelsSub, tone: 'out' },
                        { x: 232, y: 148, w: 120, title: m.alice, sub: m.aliceMusic, tone: 'out' },
                    ]}
                    links={[
                        [111, 88, 111, 176, true, 'pk-sc'],
                        [111, 88, 292, 88, false, 'pk-sm'],
                    ]}
                    badge={{ x: 176, y: 60 }}
                    home={m.homeHelper}
                    label={t.helperTitle(name)}
                />
                {mode === 'code' ? (
                    <>
                        <p class="small" role="status" style={{ margin: 0 }}>
                            {closed ? (look?.why ?? t.helperAskAgain) : lead}
                        </p>
                        {closed ? (
                            <>
                                <button type="button" class="dw-btn dw-btn-light" onClick={() => void askNow()}>
                                    {t.helperAskAgain}
                                </button>
                                <p class="small" style={{ margin: 0 }}>
                                    {t.helperClosedNext}
                                </p>
                            </>
                        ) : (
                            <div class="field">
                                <label for="onb-code">{t.helperCodeLabel}</label>
                                {/* DESIGN.md «number»: 22 px, цифры одной ширины. */}
                                <input
                                    id="onb-code"
                                    name="one-time-code"
                                    class="input"
                                    inputMode="numeric"
                                    autocomplete="one-time-code"
                                    maxLength={8}
                                    placeholder="•• •• ••"
                                    disabled={!asked || busy}
                                    value={code}
                                    aria-invalid={codeShy || !!wrong || undefined}
                                    aria-describedby={codeShy || wrong ? 'onb-code-shy' : undefined}
                                    style={{ fontSize: '22px', lineHeight: '26px', letterSpacing: '0.2em', fontVariantNumeric: 'tabular-nums' }}
                                    onInput={(event) => {
                                        setCode((event.target as HTMLInputElement).value);
                                        setCodeShy(false);
                                        setWrong(null);
                                    }}
                                    onKeyDown={(event) => event.key === 'Enter' && void enter()}
                                />
                                {(codeShy || wrong) && (
                                    <span id="onb-code-shy" class="small onb-code-shy" role="alert">
                                        {wrong ?? (digits.length ? t.helperCodeShort(digits.length) : t.helperCodeEmpty)} {codeWhere}
                                    </span>
                                )}
                                <span class="small">
                                    {/* После неверного кода — сколько попыток осталось (ответ дома: «Код не подошёл. Осталось попыток: 2.»). */}
                                    {look && look.triesLeft < 3 ? t.helperCodeTries(look.triesLeft) : t.helperCodeHint}
                                    {look ? ` · ${t.helperWaiting}` : ''}
                                </span>
                            </div>
                        )}
                        <div class="onb-row-between" style={{ flexWrap: 'wrap', gap: '8px' }}>
                            <button type="button" class="btn-ghost" style={{ padding: 0 }} disabled={!asked || closed} onClick={() => void sayAgain()}>
                                {t.helperSayAgain}
                            </button>
                            <button type="button" class="btn-ghost" style={{ padding: 0 }} onClick={() => (setError(null), setMode('password'))}>
                                {t.helperByPassword}
                            </button>
                        </div>
                        <p class="small" style={{ margin: 0 }}>
                            {t.helperNotHeard}
                        </p>
                    </>
                ) : (
                    <>
                        <div class="field">
                            <label for="onb-stpw">{t.helperPassword(name)}</label>
                            {/* Пароль другого устройства — пульта колонки, не входа сюда: менеджер паролей не должен ни
                                подставлять пароль этого компьютера, ни сохранять этот вместо него (как SecretField на столе). */}
                            <input
                                id="onb-stpw"
                                name="speaker-password"
                                class="input"
                                type="password"
                                placeholder={t.helperPasswordHint}
                                autocomplete="off"
                                value={password}
                                onInput={(event) => setPassword((event.target as HTMLInputElement).value)}
                                onKeyDown={(event) => event.key === 'Enter' && password && void byPassword()}
                            />
                        </div>
                        <button type="button" class="btn-ghost" style={{ padding: 0, alignSelf: 'flex-start' }} onClick={() => (setError(null), setMode('code'))}>
                            {t.helperByCode}
                        </button>
                    </>
                )}
                {error && (
                    <p class="small" role="alert" style={{ margin: 0, color: 'var(--bad)' }}>
                        {error}
                    </p>
                )}
                <p class="small" style={{ margin: 0 }}>
                    {t.helperLinkNote}
                </p>
                <div class="onb-row-between">
                    <button type="button" class="btn-ghost" style={{ padding: 0 }} onClick={onNo}>
                        {t.helperNo}
                    </button>
                    <button
                        type="button"
                        class="dw-btn dw-btn-lg dw-btn-accent"
                        disabled={busy || (mode === 'code' ? !asked || closed : !password)}
                        aria-busy={busy || undefined}
                        onClick={() => void (mode === 'code' ? enter() : byPassword())}
                    >
                        {t.helperYes}
                    </button>
                </div>
            </section>
        </div>
    );
}
