// «Настройки» → «Управление экраном» (docs/plans/touch.md, stage 1): DuoWave clicks and types on this computer's screen with
// Dexter-1, a small model of Steelman Labs, while «Мышление» plans the steps. The page shows where the DuoWave app gave its
// hands (voice/touch.ts); everything on it goes to this computer's own gateway, past the pass. The card with the switch
// comes first, and off the page is only the card. A computer that cannot run the model has no switch: what it lacks, what
// it is and «Проверить снова» (docs/plans/touch-windows-linux.md). Under the card stand the work that acts and what is
// missing (macOS's permissions, the model), then the key, «Что можно на экране» and the word about a model over the
// internet. How to call it, how it works, the model and its removal are in «Дополнительно» (docs/plans/settings-simple.md).

import { useEffect, useRef, useState } from 'preact/hooks';

import { type TouchNotes, type TouchRights, type TouchRightsView, type TouchSettings, type TouchView, api, problemOf } from '../api';
import { tr } from '../i18n';
import { KMic, KShield, type KIcon, type KIconProps } from '../kit/icons';
import { More } from '../kit/more';
import { Button, Chip, DangerRow, Field, Input, Note, Progress, Row, RowGroup, Section, Select, SkeletonRows, State, TextArea, Tile, Toggle } from '../kit/parts';
import { usePanel } from '../shell/context';
import { ask } from '../ui/confirm';
import { Sheet, WinSection } from '../ui/sheet';
import { dictationKeyLabel } from '../voice/dictation';
import { keyFromPress, keyParts, sameKey } from '../voice/dictation-model';
import { setChoosingTalkKey } from '../voice/talk-key';
import { useAppVoice } from '../voice/app-voice';
import { ENOUGH_AFTER_MS, SCREEN_NAME, onTouchSetup, readTouch, setTouchView, touchStepsLeft, useTouch } from '../voice/touch';
import { TightRow, bringLabel, bringNote, lackLine, machineLine, modelOf, sizeOf, slowLine, touchFits } from './touch-fit';
import { TouchSetupWindow } from './touch-setup';
import { SetPage } from './set/page';
import { ScreenOrb } from '../kit/screen-orb';
import { RightRow } from './set/agent-machine';
import { KKeyboard } from './voice-icons';
import '../kit/areas/set-voice.css';
import '../kit/areas/set-features.css';

/** «Управление экраном» in the list: a pointer and the touch it leaves. */
export const KTouch: KIcon = ({ size = 18, class: cls }: KIconProps) => (
    <svg
        aria-hidden="true"
        class={cls}
        width={size}
        height={size}
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        stroke-width="1.75"
        stroke-linecap="round"
        stroke-linejoin="round"
    >
        <path d="M9 4l9 9-4 .8 2.4 4.6-2 1-2.4-4.6L9 17.5z" />
        <path d="M4.5 9.5a5 5 0 0 1 0-5M7 7a1.5 1.5 0 0 1 0-1" />
    </svg>
);

/** «Управление экраном»'s key unless another is chosen (the gateway's `KEY_DEFAULT`). */
const TOUCH_KEY = 'Ctrl+Alt+Space';
const STEPS = [10, 20, 30, 50, 100];
const MINUTES = [2, 4, 8, 15, 30];
/** «Модель засыпает»: minutes without commands, 0 — never. A number set elsewhere stays among them. */
const SLEEP = [10, 30, 60, 180, 0];
const sleepChoices = (now: number): number[] => (SLEEP.includes(now) ? SLEEP : [...SLEEP.slice(0, -1), now, 0].sort((a, b) => (a === 0 ? 1 : b === 0 ? -1 : a - b)));

/** The download's step in words, and its share when it is known. */
function stepOf(view: TouchView): { line: string; share?: number } {
    const t = tr.touch;
    const step = view.step;
    if (!step || step.step === 'checking') return { line: t.stepChecking };
    if (step.step === 'environment') return { line: step.server ? t.stepServer : t.stepClient };
    if (step.step === 'verifying') return { line: t.stepVerifying };
    if (step.step === 'trying') return { line: t.stepTrying };
    return { line: t.stepModel(sizeOf(step.bytes), sizeOf(step.total)), share: step.total ? (step.bytes / step.total) * 100 : undefined };
}

function phaseWords(view: TouchView): { text: string; tone: 'ok' | 'warn' | 'danger' | 'off' | 'run' } {
    const t = tr.touch;
    switch (view.phase) {
        case 'off':
            return { text: t.phaseOff, tone: 'off' };
        case 'missing':
            return { text: view.outdated ? t.phaseOutdated : t.phaseMissing, tone: view.outdated ? 'warn' : 'off' };
        case 'installing':
            return { text: t.phaseInstalling, tone: 'run' };
        case 'ready':
            return { text: t.phaseReady, tone: 'ok' };
        case 'starting':
            return { text: t.phaseStarting, tone: 'run' };
        case 'running':
            return { text: t.phaseRunning, tone: 'ok' };
        case 'failed':
            return { text: t.phaseFailed, tone: 'danger' };
    }
}

/** On, and a command could not act yet: a step of the first enabling is left. */
export const touchUnready = (view: TouchView): boolean => touchStepsLeft(view) > 0 || !view.ready;

/** The gateway's `SLEEP_DEFAULT`. */
const SLEEP_USUAL = 30;
/** How many settings of the fold are not as they came (`TouchSettings::default` of the gateway). */
const changedOf = (settings: TouchSettings): number =>
    [settings.listenOn === false, settings.stations, settings.phones, settings.aloud === false, settings.sleepMinutes !== SLEEP_USUAL].filter(Boolean).length;

export function TouchSetPage() {
    const t = tr.touch;
    const s = tr.setFeatures;
    const panel = usePanel();
    const view = useTouch();
    const [busy, setBusy] = useState<string | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const [open, setOpen] = useState<'rights' | 'notes' | 'key' | null>(null);
    // The window of first steps: asked for by the island, the offer of «Первые шаги» or the card.
    const [setup, setSetup] = useState(false);
    useEffect(() => onTouchSetup(() => setSetup(true)), []);
    const [asked, setAsked] = useState(false);
    const [command, setCommand] = useState('');
    const [said, setSaid] = useState<string | null>(null);
    // «Управлять голосом» (docs/plans/touch-voice.md): the computer's ear tells whose session stands.
    const session = useAppVoice()?.state.session === 'touch';
    // When it began: «Хватит» takes its place, and a click on it in its first moments does nothing.
    const sessionSince = useRef(0);
    useEffect(() => {
        sessionSince.current = session ? Date.now() : 0;
    }, [session]);

    // The view moves by itself while the model comes down or starts, a permission is asked, a work acts: it is read
    // every 2 s then. Off, the page is only its switch and nothing moves.
    const permitted = !!view && view.permissions.accessibility && view.permissions.screenRecording;
    const moving =
        !!view &&
        view.app &&
        view.settings.on &&
        (view.phase === 'installing' || view.phase === 'starting' || !!view.acting || !permitted);
    useEffect(() => {
        if (!moving) return;
        const timer = window.setInterval(() => void readTouch(), 2_000);
        return () => window.clearInterval(timer);
    }, [moving]);

    if (!view) {
        return (
            <SetPage id="touch">
                <SkeletonRows rows={4} label={t.reading} />
            </SetPage>
        );
    }
    if (!view.app) {
        return (
            <SetPage id="touch">
                <Note>{t.notHere}</Note>
            </SetPage>
        );
    }

    const run = async (what: string, call: () => Promise<TouchView>): Promise<TouchView | null> => {
        setBusy(what);
        setProblem(null);
        try {
            const next = await call();
            setTouchView(next);
            return next;
        } catch (error) {
            setProblem(problemOf(error));
            return null;
        } finally {
            setBusy(null);
        }
    };
    const permission = (screen: boolean): void => {
        setAsked(true);
        void run(screen ? 'screen' : 'access', () => api.touchPermission(screen));
    };
    const remove = async (): Promise<void> => {
        if (!(await ask({ title: t.removeAsk(modelOf(view)), text: t.removeText, ok: t.remove, danger: true }))) return;
        void run('remove', api.removeTouchModel);
    };
    // The session begins or ends; what the ear does next comes by the live channel.
    const listen = async (on: boolean): Promise<void> => {
        if (!on && Date.now() - sessionSince.current < ENOUGH_AFTER_MS) return;
        setBusy('listen');
        setProblem(null);
        try {
            await (on ? api.touchListen() : api.touchListenStop());
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(null);
        }
    };
    // «Попробовать без нажатий» (docs/plans/touch-ux.md, item 9): planned once on the real screen, drawn, nothing pressed.
    const send = async (trying = false): Promise<void> => {
        const text = command.trim();
        if (!text) return;
        setBusy(trying ? 'try' : 'command');
        setProblem(null);
        setSaid(null);
        try {
            const begun = await (trying ? api.touchTry(text) : api.touchCommand(text));
            setSaid(begun.said);
            setCommand('');
            void readTouch();
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(null);
        }
    };

    const machine = view.machine;
    const fits = touchFits(view);
    const lack = lackLine(view);
    const note = bringNote(view);
    const slow = slowLine(view);
    const installed = view.phase === 'ready' || view.phase === 'starting' || view.phase === 'running' || view.phase === 'failed';
    const state = phaseWords(view);
    const installing = view.phase === 'installing' ? stepOf(view) : null;
    const thinking = view.thinking;
    const modelEnd = (() => {
        if (view.phase === 'installing') {
            return (
                <Button size="sm" busy={busy === 'cancel'} onClick={() => void run('cancel', api.cancelTouch)}>
                    {t.cancel}
                </Button>
            );
        }
        if (view.phase === 'missing') {
            return (
                <Button kind="dark" size="sm" busy={busy === 'install'} disabled={!fits || busy !== null} onClick={() => void run('install', api.installTouch)}>
                    {bringLabel(view)}
                </Button>
            );
        }
        if (view.phase === 'failed' || view.paused) {
            return (
                <Button size="sm" busy={busy === 'retry'} onClick={() => void run('retry', api.retryTouch)}>
                    {t.retry}
                </Button>
            );
        }
        return <State tone={state.tone}>{state.text}</State>;
    })();

    const key = dictationKeyLabel(view.settings.key, view.os);
    const example = view.os === 'mac' ? t.commandPlaceholder : t.commandPlaceholderPc;
    const left = touchStepsLeft(view);
    // The card on top (docs/plans/screenwave-look.md, decision 6; docs/plans/settings-simple.md): the state in a line, one
    // button for it and the switch. Turned on with steps left, it opens the window of first steps; «Продолжить» opens it
    // on the first of them. Ready: «Начать», as the key's tap. A work acts: its line and «Стоп». The computer cannot run
    // the model: what it lacks and «Проверить снова», no switch.
    const flip = async (on: boolean): Promise<void> => {
        const next = await run('on', () => api.setTouch({ on }));
        if (on && next && touchUnready(next)) setSetup(true);
    };
    const cardState = lack ? 'unfit' : !view.settings.on ? 'off' : view.acting ? 'working' : touchUnready(view) ? 'left' : 'ready';
    const card = (
        <section class={`k-touch-card is-${cardState}`} aria-label={SCREEN_NAME}>
            <TouchExample />
            <div class="k-touch-card-main">
                <ScreenOrb size={36} />
                <div class="k-touch-card-words">
                    <h2 class="k-touch-card-title">
                        {SCREEN_NAME}
                        <Chip>{t.cardTrial}</Chip>
                    </h2>
                    <p class="k-touch-card-sub">
                        {lack
                            ? lack
                            : cardState === 'off'
                              ? t.cardOffSub
                              : cardState === 'working'
                                ? `${t.actingLine(view.acting?.line ?? t.actingStarted, view.acting?.steps ?? 0)}. ${view.wayland ? t.mouseHint : t.escapeHint}`
                                : cardState === 'left'
                                  ? t.cardLeft(Math.max(left, 1))
                                  : session
                                    ? t.listeningSub
                                    : view.wayland
                                      ? t.cardReadyNoKeySub
                                      : t.cardReadySub(key)}
                    </p>
                </div>
                <span class="k-touch-card-actions">
                    {cardState === 'unfit' && (
                        <Button busy={busy === 'check'} disabled={busy !== null} onClick={() => void run('check', api.checkTouch)}>
                            {t.checkAgain}
                        </Button>
                    )}
                    {cardState === 'left' && (
                        <Button kind="dark" onClick={() => setSetup(true)}>
                            {t.cardContinue}
                        </Button>
                    )}
                    {cardState === 'ready' &&
                        (session ? (
                            <Button busy={busy === 'listen'} onClick={() => void listen(false)}>
                                {t.listenStop}
                            </Button>
                        ) : (
                            <Button kind="dark" busy={busy === 'listen'} disabled={busy !== null} onClick={() => void listen(true)}>
                                {t.cardStart}
                            </Button>
                        ))}
                    {cardState === 'working' && (
                        <Button kind="dark" busy={busy === 'stop'} onClick={() => void run('stop', api.stopTouch)}>
                            {t.stop}
                        </Button>
                    )}
                    {cardState !== 'unfit' && (
                        <Toggle checked={view.settings.on} label={SCREEN_NAME} busy={busy === 'on'} disabled={!!view.acting} onChange={(on) => void flip(on)} />
                    )}
                </span>
            </div>
        </section>
    );
    const windows = (
        <>
            {setup && (
                <TouchSetupWindow
                    view={view}
                    onClose={() => setSetup(false)}
                    onKey={() => setOpen('key')}
                />
            )}
            {open === 'key' && <TouchKeyWindow view={view} onClose={() => setOpen(null)} />}
        </>
    );
    const removal = (
        <Section group>
            <DangerRow disabled={busy !== null || !!view.acting} onClick={() => void remove()}>
                {t.remove}
            </DangerRow>
        </Section>
    );
    if (lack) {
        // A model that came down before (the card was taken out since) can still go.
        return (
            <SetPage id="touch">
                {card}
                {problem && <Note tone="danger">{problem}</Note>}
                <Section group>
                    <Row title={machineLine(view)} />
                </Section>
                {(installed || view.outdated) && removal}
            </SetPage>
        );
    }
    if (!view.settings.on) {
        return (
            <SetPage id="touch">
                {card}
                {problem && <Note tone="danger">{problem}</Note>}
                {windows}
            </SetPage>
        );
    }

    // The model, its sleep and the computer: in the fold while all is well, under the card while the model is not here,
    // did not start or waits.
    const modelTrouble = !installed || view.phase === 'failed' || view.paused;
    const model = (
        <Section title={t.modelSection}>
            <RowGroup>
                <Row
                    icon={
                        <Tile>
                            <KTouch size={16} />
                        </Tile>
                    }
                    title={modelOf(view)}
                    sub={
                        installing
                            ? installing.line
                            : view.phase === 'missing' || view.phase === 'failed' || view.paused
                              ? state.text
                              : t.onDisk(sizeOf(view.sizes.model + view.sizes.environments))
                    }
                    end={modelEnd}
                />
                {installing && (
                    <div class="k-row">
                        <span class="k-row-main">
                            <Progress value={installing.share} busy={installing.share === undefined} label={installing.line} />
                        </span>
                    </div>
                )}
                {installed && (
                    <Row
                        title={t.sleepTitle}
                        sub={machine.card ? (view.settings.sleepMinutes === 0 ? t.sleepNeverCardSub : t.sleepCardSub) : view.settings.sleepMinutes === 0 ? t.sleepNeverSub : t.sleepSub}
                        end={
                            <Select
                                aria-label={t.sleepTitle}
                                value={String(view.settings.sleepMinutes)}
                                disabled={busy !== null}
                                onChange={(event) => {
                                    const sleepMinutes = Number((event.currentTarget as HTMLSelectElement).value);
                                    void run('sleep', () => api.setTouch({ sleepMinutes }));
                                }}
                            >
                                {sleepChoices(view.settings.sleepMinutes).map((minutes) => (
                                    <option key={minutes} value={String(minutes)}>
                                        {minutes === 0 ? t.sleepNever : t.sleepAfter(minutes)}
                                    </option>
                                ))}
                            </Select>
                        }
                    />
                )}
                <Row
                    title={machineLine(view)}
                    end={
                        <Button size="sm" busy={busy === 'check'} disabled={busy !== null} onClick={() => void run('check', api.checkTouch)}>
                            {t.checkAgain}
                        </Button>
                    }
                />
            </RowGroup>
            {!installed && note && <p class="k-set-voice-note">{note}</p>}
            {slow && <Note tone="warn">{slow}</Note>}
            {machine.fit === 'tight' && (
                <RowGroup>
                    <TightRow view={view} busy={busy === 'tight'} onChange={(tightOk) => void run('tight', () => api.setTouch({ tightOk }))} />
                </RowGroup>
            )}
            {view.paused && !view.error && <Note tone="warn">{t.paused}</Note>}
        </Section>
    );
    // What thinks for the screen: a model there is none of, or one that sees no pictures, or one over the internet.
    const thinkingNotes = [!thinking && t.thinkingNone, thinking && !thinking.pictures && t.noPictures, thinking?.cloud && t.shotsOnline(thinking.title)].filter(
        (line): line is string => !!line,
    );

    return (
        <SetPage id="touch">
            {card}
            {view.acting && view.acting.trail.length > 0 && (
                <ol class="k-set-voice-note k-touch-trail" aria-label={t.trailTitle}>
                    {view.acting.trail.map((line, index) => (
                        <li key={index}>{line}</li>
                    ))}
                </ol>
            )}
            {problem && <Note tone="danger">{problem}</Note>}
            {view.error && <Note tone="danger">{view.error}</Note>}
            {view.keyProblem && <Note tone="danger">{view.keyProblem === 'taken' ? t.keyTaken : t.keyUnreadable}</Note>}
            {/* Permissions live in the window of steps; here only when one is missing. */}
            {!permitted && (
                <>
                    <Section title={t.permissionsSection} group>
                        <Row
                            title={t.accessibility}
                            sub={t.accessibilitySub}
                            end={
                                view.permissions.accessibility ? (
                                    <State tone="ok">{t.allowed}</State>
                                ) : (
                                    <Button size="sm" busy={busy === 'access'} onClick={() => permission(false)}>
                                        {t.allow}
                                    </Button>
                                )
                            }
                        />
                        <Row
                            title={t.screen}
                            sub={t.screenSub}
                            end={
                                view.permissions.screenRecording ? (
                                    <State tone="ok">{t.allowed}</State>
                                ) : (
                                    <Button size="sm" busy={busy === 'screen'} onClick={() => permission(true)}>
                                        {t.allow}
                                    </Button>
                                )
                            }
                        />
                    </Section>
                    {asked && !permitted && <p class="k-set-voice-note">{t.permissionHint}</p>}
                </>
            )}
            {modelTrouble && model}

            <RowGroup label={SCREEN_NAME}>
                {!view.wayland && (
                    <div class="k-row k-set-voice-wrap">
                        <Tile>
                            <KKeyboard size={16} />
                        </Tile>
                        <span class="k-row-main">
                            <span class="k-row-t">{tr.dictation.keySection}</span>
                            <span class="k-row-s">{s.touchKey}</span>
                        </span>
                        <span class="k-row-end">
                            <kbd class="k-set-voice-key">{key}</kbd>
                            <Button size="sm" onClick={() => setOpen('key')}>
                                {t.keyChange}
                            </Button>
                        </span>
                    </div>
                )}
                <Row
                    icon={
                        <Tile>
                            <KShield size={16} />
                        </Tile>
                    }
                    title={t.mayTitle}
                    sub={t.maySub}
                    onClick={() => setOpen('rights')}
                />
            </RowGroup>
            {thinkingNotes.length > 0 && (
                <Note tone="warn">
                    <div class="k-set-feat-note">
                        <span>
                            {thinkingNotes.map((line) => (
                                <p key={line}>{line}</p>
                            ))}
                        </span>
                        <Button size="sm" onClick={() => panel.go('settings', 'thinking')}>
                            {thinking ? s.change : s.choose}
                        </Button>
                    </div>
                </Note>
            )}

            <More id="touch" inside={s.moreTouch} changed={changedOf(view.settings)}>
                <Section title={t.callSection}>
                    <RowGroup>
                        <Row
                            icon={
                                <Tile>
                                    <KMic size={16} />
                                </Tile>
                            }
                            title={session ? t.listeningTitle : t.voiceTitle}
                            sub={session ? t.listeningSub : t.voiceSub}
                            end={
                                session ? (
                                    <Button busy={busy === 'listen'} onClick={() => void listen(false)}>
                                        {t.listenStop}
                                    </Button>
                                ) : (
                                    <Button kind="dark" busy={busy === 'listen'} disabled={busy !== null} onClick={() => void listen(true)}>
                                        {t.listen}
                                    </Button>
                                )
                            }
                        />
                        <Row
                            title={t.listenOnTitle}
                            sub={t.listenOnSub}
                            end={
                                <Toggle
                                    checked={view.settings.listenOn !== false}
                                    label={t.listenOnTitle}
                                    busy={busy === 'listenOn'}
                                    disabled={busy !== null}
                                    onChange={(listenOn) => void run('listenOn', () => api.setTouch({ listenOn }))}
                                />
                            }
                        />
                        <Row
                            title={t.whoTitle}
                            sub={view.settings.stations ? t.whoStationsSub : t.whoSub}
                            end={
                                <Select
                                    aria-label={t.whoTitle}
                                    value={view.settings.stations ? 'stations' : 'you'}
                                    disabled={busy !== null}
                                    onChange={(event) => {
                                        const stations = (event.currentTarget as HTMLSelectElement).value === 'stations';
                                        void run('who', () => api.setTouch({ stations }));
                                    }}
                                >
                                    <option value="you">{t.whoValue}</option>
                                    <option value="stations">{t.whoStations}</option>
                                </Select>
                            }
                        />
                        <Row
                            title={t.phonesTitle}
                            sub={t.phonesSub}
                            end={
                                <Toggle
                                    checked={view.settings.phones === true}
                                    label={t.phonesTitle}
                                    busy={busy === 'phones'}
                                    disabled={busy !== null}
                                    onChange={(phones) => void run('phones', () => api.setTouch({ phones }))}
                                />
                            }
                        />
                        {/* «Или напишите» (owner, 19.12): the field on its own line, the two buttons of one height under it on the
                            right. Nothing moves while typing or while a button waits (set-voice.css). */}
                        <form
                            class="k-row k-set-command"
                            onSubmit={(event) => {
                                event.preventDefault();
                                void send();
                            }}
                        >
                            <span class="k-row-t">{t.commandTitle}</span>
                            <Input
                                value={command}
                                placeholder={example}
                                title={example}
                                aria-label={t.commandTitle}
                                disabled={busy === 'command' || busy === 'try'}
                                onInput={(event) => setCommand((event.currentTarget as HTMLInputElement).value)}
                            />
                            <span class="k-set-command-end">
                                <Button
                                    size="sm"
                                    busy={busy === 'try'}
                                    disabled={!command.trim() || !!view.acting || busy !== null}
                                    title={t.commandTryHint}
                                    onClick={() => void send(true)}
                                >
                                    {t.commandTry}
                                </Button>
                                <Button size="sm" kind="dark" type="submit" busy={busy === 'command'} disabled={!command.trim() || !!view.acting}>
                                    {t.commandGo}
                                </Button>
                            </span>
                        </form>
                    </RowGroup>
                    {view.settings.stations && <Note tone="warn">{t.whoStationsWarn}</Note>}
                    {said && <p class="k-set-voice-note">{said}</p>}
                </Section>
                <Section title={s.works} group>
                    <Row
                        title={t.aloudTitle}
                        sub={t.aloudSub}
                        end={
                            <Toggle
                                checked={view.settings.aloud !== false}
                                label={t.aloudTitle}
                                busy={busy === 'aloud'}
                                disabled={busy !== null}
                                onChange={(aloud) => void run('aloud', () => api.setTouch({ aloud }))}
                            />
                        }
                    />
                    {/* The hearing and the voice are DuoWave's own, each on its page. */}
                    <Row title={s.touchVoice} sub={s.touchVoiceSub} onClick={() => panel.go('settings', 'persona')} />
                    <Row title={s.touchHearing} sub={s.touchHearingSub} onClick={() => panel.go('settings', 'talk')} />
                    <Row
                        title={t.thinkingTitle}
                        sub={
                            thinking ? (
                                <span class="k-set-voice-pair">
                                    {thinking.title} {thinking.cloud && <Chip tone="warn">{t.online}</Chip>} · {thinking.recipient}
                                </span>
                            ) : (
                                t.thinkingNone
                            )
                        }
                        onClick={() => panel.go('settings', 'thinking')}
                    />
                    <Row title={t.notesTitle} sub={t.notesSub} onClick={() => setOpen('notes')} />
                    <Row title={t.lastShotTitle} sub={t.lastShotSub} />
                </Section>
                {!modelTrouble && model}
                {installed && removal}
            </More>

            {open === 'rights' && <TouchRightsSheet onClose={() => setOpen(null)} />}
            {open === 'notes' && <TouchNotesSheet onClose={() => setOpen(null)} />}
            {windows}
        </SetPage>
    );
}

/**
 * «Что можно на экране»: the steps, the apps it opens, the last click that sends, buys or deletes (ask or never), the
 * screen shown to a model over the internet; the rules of the apps answered «Всегда», and the limits of a command.
 * Passwords and card details, DuoWave and the keepers of passwords are never, whatever the sheet says.
 */
function TouchRightsSheet({ onClose }: { onClose: () => void }) {
    const t = tr.touch;
    const [rights, setRights] = useState<TouchRightsView | null>(null);
    const [busy, setBusy] = useState<string | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    useEffect(() => {
        void api.touchRights().then(setRights, (error) => setProblem(problemOf(error)));
    }, []);
    const change = (what: string, patch: Partial<TouchRights>): void => {
        setBusy(what);
        setProblem(null);
        void api
            .setTouchRights(patch)
            .then(setRights)
            .catch((error) => setProblem(problemOf(error)))
            .finally(() => setBusy(null));
    };
    const limit = (title: string, value: number, choices: number[], pick: (next: number) => void) => (
        <div class="k-row k-set-voice-wrap">
            <span class="k-row-main">
                <span class="k-row-t">{title}</span>
            </span>
            <span class="k-row-end">
                <Select
                    aria-label={title}
                    value={String(value)}
                    disabled={busy !== null}
                    onChange={(event) => pick(Number((event.currentTarget as HTMLSelectElement).value))}
                >
                    {[...new Set([...choices, value])]
                        .sort((a, b) => a - b)
                        .map((choice) => (
                            <option key={choice} value={String(choice)}>
                                {choice}
                            </option>
                        ))}
                </Select>
            </span>
        </div>
    );
    return (
        <Sheet title={t.mayTitle} icon={<KShield size={20} />} onClose={onClose}>
            {!rights ? (
                !problem && <SkeletonRows rows={4} label={t.reading} />
            ) : (
                <>
                    <WinSection group>
                        <RightRow title={t.rightAct} sub={t.rightActSub} value={rights.act} disabled={busy !== null} onChange={(act) => change('act', { act })} />
                        <RightRow title={t.rightOpen} value={rights.open} disabled={busy !== null} onChange={(open) => change('open', { open })} />
                        <RightRow
                            title={t.rightDangerous}
                            sub={t.rightDangerousSub}
                            value={rights.dangerous === 'allow' ? 'ask' : rights.dangerous}
                            only={['ask', 'never']}
                            disabled={busy !== null}
                            onChange={(dangerous) => change('dangerous', { dangerous })}
                        />
                        <RightRow
                            title={t.rightOnline}
                            sub={t.rightOnlineSub}
                            value={rights.online}
                            disabled={busy !== null}
                            onChange={(online) => change('online', { online })}
                        />
                        <Row title={t.passwords} sub={t.passwordsSub} value={t.never} />
                    </WinSection>
                    <WinSection title={t.appsTitle} group={rights.apps.length > 0}>
                        {rights.apps.length === 0 ? (
                            <p class="k-set-voice-note">{t.appsNone}</p>
                        ) : (
                            rights.apps.map((rule) => (
                                <RightRow
                                    key={rule.bundle}
                                    title={rule.name || rule.bundle}
                                    sub={rule.bundle}
                                    value={rule.right}
                                    disabled={busy !== null}
                                    onChange={(right) =>
                                        change(rule.bundle, { apps: rights.apps.map((one) => (one.bundle === rule.bundle ? { ...one, right } : one)) })
                                    }
                                    after={
                                        <Button
                                            size="sm"
                                            kind="ghost"
                                            disabled={busy !== null}
                                            onClick={() => change(`-${rule.bundle}`, { apps: rights.apps.filter((one) => one.bundle !== rule.bundle) })}
                                        >
                                            {t.appRemove}
                                        </Button>
                                    }
                                />
                            ))
                        )}
                    </WinSection>
                    <p class="k-set-voice-note">{t.neverTouched}</p>
                    <WinSection title={t.limitsTitle} group>
                        {limit(t.steps, rights.steps, STEPS, (steps) => change('steps', { steps }))}
                        {limit(t.minutes, rights.minutes, MINUTES, (minutes) => change('minutes', { minutes }))}
                    </WinSection>
                </>
            )}
            {problem && <Note tone="danger">{problem}</Note>}
        </Sheet>
    );
}

/**
 * «Заметки к приложениям» (docs/plans/touch-ux.md, item 10): a few lines per app the planner reads while it works there
 * («В Telegram отвечай только в личных чатах»). The sheet lists only the apps that have notes, one row each; another
 * comes in by «Добавить приложение», from the apps a work was in and the ones the rights know (16.12: Mail, where a
 * work had just written, was missing while only the rights counted), so many apps never make a long page. One app
 * is edited at a time, below the list.
 */
function TouchNotesSheet({ onClose }: { onClose: () => void }) {
    const t = tr.touch;
    const [notes, setNotes] = useState<TouchNotes | null>(null);
    const [known, setKnown] = useState<{ bundle: string; name: string }[]>([]);
    const [editing, setEditing] = useState<{ bundle: string; name: string; text: string } | null>(null);
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    useEffect(() => {
        void Promise.all([api.touchNotes(), api.touchRights()]).then(
            ([stored, rights]) => {
                setNotes(stored);
                const names = new Map<string, string>();
                for (const app of stored.apps) names.set(app.bundle, app.name);
                for (const app of stored.seen ?? []) if (!names.has(app.bundle)) names.set(app.bundle, app.name);
                for (const rule of rights.apps) if (!names.has(rule.bundle)) names.set(rule.bundle, rule.name);
                setKnown([...names].map(([bundle, name]) => ({ bundle, name: name || bundle })).sort((a, b) => a.name.localeCompare(b.name)));
            },
            (error) => setProblem(problemOf(error)),
        );
    }, []);
    const store = (bundle: string, name: string, lines: string[]): void => {
        if (!notes) return;
        const others = notes.apps.filter((app) => app.bundle !== bundle);
        const next: TouchNotes = { apps: lines.length > 0 ? [...others, { bundle, name, notes: lines }] : others };
        setBusy(true);
        setProblem(null);
        void api
            .setTouchNotes(next)
            .then((saved) => {
                setNotes(saved);
                setEditing(null);
            })
            .catch((error) => setProblem(problemOf(error)))
            .finally(() => setBusy(false));
    };
    const save = (): void => {
        if (!editing) return;
        const lines = editing.text
            .split('\n')
            .map((line) => line.trim())
            .filter((line) => line.length > 0);
        store(editing.bundle, editing.name, lines);
    };
    const withNotes = notes ? [...notes.apps].sort((a, b) => (a.name || a.bundle).localeCompare(b.name || b.bundle)) : [];
    const addable = known.filter((app) => !withNotes.some((has) => has.bundle === app.bundle));
    return (
        <Sheet title={t.notesTitle} icon={<KShield size={20} />} onClose={onClose}>
            {!notes && !problem && <SkeletonRows rows={3} label={t.reading} />}
            {notes && (
                <>
                    <p class="k-set-voice-note">{t.notesHint}</p>
                    {withNotes.length > 0 && (
                        <WinSection title={t.notesWith} group>
                            {withNotes.map((app) => (
                                <Row
                                    key={app.bundle}
                                    title={app.name || app.bundle}
                                    sub={app.notes.join(' · ')}
                                    chevron
                                    disabled={busy}
                                    onClick={() => setEditing({ bundle: app.bundle, name: app.name || app.bundle, text: app.notes.join('\n') })}
                                />
                            ))}
                        </WinSection>
                    )}
                    {!editing &&
                        (addable.length > 0 ? (
                            <Field label={t.notesAdd}>
                                {(id) => (
                                    <Select
                                        id={id}
                                        value=""
                                        disabled={busy}
                                        onChange={(event) => {
                                            const bundle = (event.currentTarget as HTMLSelectElement).value;
                                            const app = addable.find((one) => one.bundle === bundle);
                                            if (app) setEditing({ bundle: app.bundle, name: app.name, text: '' });
                                        }}
                                    >
                                        <option value="" disabled>
                                            {t.notesPick}
                                        </option>
                                        {addable.map((app) => (
                                            <option key={app.bundle} value={app.bundle}>
                                                {app.name}
                                            </option>
                                        ))}
                                    </Select>
                                )}
                            </Field>
                        ) : (
                            withNotes.length === 0 && <p class="k-set-voice-note">{t.notesNoApps}</p>
                        ))}
                    {editing && (
                        <>
                            <Field label={editing.name}>
                                {(id) => (
                                    <TextArea
                                        id={id}
                                        rows={4}
                                        placeholder={t.notesPlaceholder}
                                        value={editing.text}
                                        disabled={busy}
                                        onInput={(event) => {
                                            const text = (event.currentTarget as HTMLTextAreaElement).value;
                                            setEditing((now) => (now ? { ...now, text } : now));
                                        }}
                                    />
                                )}
                            </Field>
                            <div class="k-win-x-actions">
                                <Button kind="dark" busy={busy} disabled={busy} onClick={save}>
                                    {t.notesSave}
                                </Button>
                                <Button disabled={busy} onClick={() => setEditing(null)}>
                                    {t.notesCancel}
                                </Button>
                                {withNotes.some((app) => app.bundle === editing.bundle) && (
                                    <Button kind="danger" disabled={busy} onClick={() => store(editing.bundle, editing.name, [])}>
                                        {t.notesDelete}
                                    </Button>
                                )}
                            </div>
                        </>
                    )}
                </>
            )}
            {problem && <Note tone="danger">{problem}</Note>}
        </Sheet>
    );
}

/** «Клавиша управления экраном»: a combination with ⌃, ⌥ or ⌘, recorded by pressing it. */
export function TouchKeyWindow({ view, onClose }: { view: TouchView; onClose: () => void }) {
    const t = tr.touch;
    const key = view.settings.key;
    const [recording, setRecording] = useState(false);
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);

    const pick = async (next: string): Promise<void> => {
        setBusy(true);
        setProblem(null);
        try {
            setTouchView(await api.setTouch({ key: next }));
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(false);
        }
    };

    // A press is the choice, not «Сказать»: the panel's own talk key keeps quiet meanwhile.
    useEffect(() => {
        if (!recording) return;
        setChoosingTalkKey(true);
        const away = (): void => setRecording(false);
        const onKey = (event: KeyboardEvent) => {
            event.preventDefault();
            event.stopPropagation();
            if (event.code === 'Escape') return setRecording(false);
            const next = keyFromPress(event);
            if (!next) return;
            const needsModifier = view.os === 'mac' ? t.keyNeedsModifier : t.keyNeedsModifierPc;
            if ('problem' in next) return setProblem(next.problem === 'unknown' ? t.keyUnknown : needsModifier);
            const parts = keyParts(next.key);
            if (!parts.modifiers.some((modifier) => modifier !== 'Shift')) return setProblem(needsModifier);
            setRecording(false);
            void pick(next.key);
        };
        window.addEventListener('keydown', onKey, true);
        window.addEventListener('blur', away);
        return () => {
            window.removeEventListener('keydown', onKey, true);
            window.removeEventListener('blur', away);
            setChoosingTalkKey(false);
        };
    }, [recording]);

    return (
        <Sheet title={t.keyWindow} icon={<KKeyboard size={20} />} onClose={onClose}>
            <WinSection group>
                <div class="k-row k-set-voice-wrap">
                    <span class="k-row-main">
                        <kbd class={`k-set-voice-key${recording ? ' is-waiting' : ''}`}>{recording ? t.keyPress : dictationKeyLabel(key, view.os)}</kbd>
                    </span>
                    <span class="k-row-end">
                        <Button
                            size="sm"
                            disabled={busy}
                            onClick={() => {
                                setProblem(null);
                                setRecording(!recording);
                            }}
                        >
                            {recording ? t.keyCancel : t.keyRecord}
                        </Button>
                        {!recording && !sameKey(key, TOUCH_KEY) && (
                            <Button size="sm" disabled={busy} onClick={() => void pick(TOUCH_KEY)}>
                                {t.keyDefault(dictationKeyLabel(TOUCH_KEY, view.os))}
                            </Button>
                        )}
                    </span>
                </div>
            </WinSection>
            <p class="k-set-voice-note">{t.keySub}</p>
            {problem && <Note tone="danger">{problem}</Note>}
            {view.keyProblem && <Note tone="danger">{view.keyProblem === 'taken' ? t.keyTaken : t.keyUnreadable}</Note>}
        </Sheet>
    );
}

/**
 * A small example over the card (docs/plans/screenwave-look.md, decision 6): two steps in a loop. The island writes the
 * step, the ring goes from the Dock to a button and flashes. It stands still under «Уменьшить движение» (set-voice.css).
 */
export function TouchExample() {
    const t = tr.touch;
    return (
        <div class="k-touch-example" role="img" aria-label={`${t.exampleLabel}: ${t.exampleCommand}. ${t.exampleStep1}, ${t.exampleStep2}.`}>
            <span class="k-touch-example-island" aria-hidden="true">
                <ScreenOrb size={16} />
                <span class="k-touch-example-name">{SCREEN_NAME}</span>
                <span class="k-touch-example-steps">
                    <span class="is-first">{t.exampleStep1}</span>
                    <span class="is-second">{t.exampleStep2}</span>
                </span>
            </span>
            <span class="k-touch-example-window" aria-hidden="true">
                <span class="k-touch-example-button" />
            </span>
            <span class="k-touch-example-dock" aria-hidden="true">
                <span />
                <span class="is-mail" />
                <span />
                <span />
            </span>
            <span class="k-touch-example-ring" aria-hidden="true" />
            <span class="k-touch-example-label">{t.exampleLabel}</span>
        </div>
    );
}
