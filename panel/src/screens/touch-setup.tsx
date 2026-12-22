// ScreenWave's first steps (docs/plans/screenwave-look.md, decision 5): a window of its own in the middle of the screen,
// opened by the page's card, by ScreenWave on the island while it is not ready (`settings:touch-setup`) and by the offer
// at the end of «Первые шаги» on a Mac. The gateway lists the steps (`TouchView.setup`): on a Mac the model, Screen
// Recording, Accessibility, the key and a try; elsewhere the model, the key and the try. The download goes on while the
// person walks the other steps. The warnings of the internet and of memory stand above the first button. The try is an
// instant command («Прокрути вниз»): no model and no Screen Recording are needed for it, only Accessibility. DuoWave
// steps aside for it, and it scrolls the app behind. Opened while ScreenWave is off, the window turns it on: every way
// in (the island, the dock, «Первые шаги») means «set it up».

import { useEffect, useState } from 'preact/hooks';

import { type TouchSetupStep, type TouchView, api, problemOf } from '../api';
import { tr } from '../i18n';
import { Button, Note, Progress, Row, State, Toggle } from '../kit/parts';
import { sizeText } from '../ui/needs';
import { Sheet, WinSection } from '../ui/sheet';
import { dictationKeyLabel } from '../voice/dictation';
import { SCREEN_NAME, readTouch, setTouchView } from '../voice/touch';

const sizeOf = (bytes: number): string => sizeText(bytes / (1024 * 1024));

/** The first step not done yet; the last one when all are. */
export function firstOpen(steps: TouchSetupStep[]): number {
    const open = steps.findIndex((step) => !step.done);
    return open < 0 ? Math.max(0, steps.length - 1) : open;
}

export function TouchSetupWindow({ view, onClose, onKey }: { view: TouchView; onClose: () => void; onKey: () => void }) {
    const t = tr.touch;
    const steps = view.setup ?? [];
    const [at, setAt] = useState(() => firstOpen(steps));
    const [tried, setTried] = useState(false);
    const [busy, setBusy] = useState<string | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const [asked, setAsked] = useState(false);

    // The download and the permissions move by themselves: the view is read every 2 s while the window is open.
    useEffect(() => {
        const timer = window.setInterval(() => void readTouch(), 2_000);
        return () => window.clearInterval(timer);
    }, []);
    // Opened while off: it is turned on, as «Включить» of the card does.
    useEffect(() => {
        if (view.settings.on) return;
        api.setTouch({ on: true })
            .then(setTouchView)
            .catch((error) => setProblem(problemOf(error)));
    }, []);

    const tryCommand = view.tryCommand || t.setupTryCommand;
    const step = steps[Math.min(at, steps.length - 1)];
    if (!step) return null;
    const last = at >= steps.length - 1;

    const run = async (what: string, call: () => Promise<TouchView | void>): Promise<void> => {
        setBusy(what);
        setProblem(null);
        try {
            const next = await call();
            if (next) setTouchView(next);
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(null);
        }
    };

    const machine = view.machine;
    const fits = machine.fit === 'fits' || (machine.fit === 'tight' && view.settings.tightOk);
    const installing = view.phase === 'installing' && view.step;
    const share = installing && view.step && view.step.step === 'model' && view.step.total ? (view.step.bytes / view.step.total) * 100 : undefined;

    const body = (() => {
        switch (step.id) {
            case 'model':
                return (
                    <>
                        {/* The warnings before the button (memory: checks before the action). */}
                        <p class="k-set-voice-note">{view.outdated ? t.updateNote(sizeOf(view.sizes.environments)) : t.downloadNote(sizeOf(view.sizes.toCome))}</p>
                        {machine.fit === 'notHere' && <Note tone="danger">{t.notThisMac}</Note>}
                        {machine.fit === 'lowMemory' && <Note tone="danger">{t.lowMemory}</Note>}
                        {machine.fit === 'tight' && (
                            // A Mac with little memory: the download waits for the person's «да» here, as on the page.
                            <WinSection group>
                                <Row
                                    title={t.tightOn}
                                    sub={t.tightText(machine.memoryGb ?? 0)}
                                    end={
                                        <Toggle
                                            checked={view.settings.tightOk}
                                            label={t.tightOn}
                                            busy={busy === 'tight'}
                                            onChange={(tightOk) => void run('tight', () => api.setTouch({ tightOk }))}
                                        />
                                    }
                                />
                            </WinSection>
                        )}
                        <WinSection group>
                            <Row
                                title={t.setupModelTitle}
                                sub={t.setupModelSub}
                                end={
                                    step.done ? (
                                        <State tone="ok">{t.phaseReady}</State>
                                    ) : installing ? (
                                        <State tone="run">{t.phaseInstalling}</State>
                                    ) : (
                                        <Button kind="dark" size="sm" busy={busy === 'install'} disabled={!fits || busy !== null} onClick={() => void run('install', api.installTouch)}>
                                            {(view.outdated ? t.update : t.download)(sizeOf(view.sizes.toCome))}
                                        </Button>
                                    )
                                }
                            />
                            {installing && (
                                <div class="k-row">
                                    <span class="k-row-main">
                                        <Progress value={share} busy={share === undefined} label={t.phaseInstalling} />
                                    </span>
                                </div>
                            )}
                        </WinSection>
                        {installing && <p class="k-set-voice-note">{t.setupModelGoOn}</p>}
                    </>
                );
            case 'screen':
            case 'access': {
                const screen = step.id === 'screen';
                return (
                    <>
                        <WinSection group>
                            <Row
                                title={screen ? t.setupScreenTitle : t.setupAccessTitle}
                                sub={screen ? t.screenSub : t.accessibilitySub}
                                end={
                                    step.done ? (
                                        <State tone="ok">{t.allowed}</State>
                                    ) : (
                                        <Button
                                            kind="dark"
                                            size="sm"
                                            busy={busy === step.id}
                                            onClick={() => {
                                                setAsked(true);
                                                void run(step.id, () => api.touchPermission(screen));
                                            }}
                                        >
                                            {t.allow}
                                        </Button>
                                    )
                                }
                            />
                        </WinSection>
                        {asked && !step.done && <p class="k-set-voice-note">{t.permissionHint}</p>}
                    </>
                );
            }
            case 'key':
                return (
                    <>
                        <WinSection group>
                            <div class="k-row k-set-voice-wrap">
                                <span class="k-row-main">
                                    <kbd class="k-set-voice-key">{dictationKeyLabel(view.settings.key, view.os)}</kbd>
                                </span>
                                <span class="k-row-end">
                                    <Button size="sm" onClick={onKey}>
                                        {t.keyChange}
                                    </Button>
                                </span>
                            </div>
                            <Row title={t.setupKeyTap} />
                            <Row title={t.setupKeyHold} />
                        </WinSection>
                        {view.keyProblem && <Note tone="danger">{view.keyProblem === 'taken' ? t.keyTaken : t.keyUnreadable}</Note>}
                    </>
                );
            case 'try':
                return (
                    <>
                        <p class="k-set-voice-note">{t.setupTrySub}</p>
                        <WinSection group>
                            <Row
                                title={`«${tryCommand}»`}
                                end={
                                    tried ? (
                                        <State tone="ok">{t.phaseReady}</State>
                                    ) : (
                                        <Button
                                            kind="dark"
                                            size="sm"
                                            busy={busy === 'try'}
                                            disabled={!view.settings.on || !view.permissions.accessibility || busy !== null}
                                            onClick={() =>
                                                void run('try', async () => {
                                                    await api.touchSetupTry(tryCommand);
                                                    setTried(true);
                                                })
                                            }
                                        >
                                            {t.setupTryGo}
                                        </Button>
                                    )
                                }
                            />
                        </WinSection>
                        {tried && <p class="k-set-voice-note">{t.setupTried}</p>}
                    </>
                );
        }
    })();

    const title = step.id === 'model' ? t.setupModelTitle : step.id === 'screen' ? t.setupScreenTitle : step.id === 'access' ? t.setupAccessTitle : step.id === 'key' ? t.setupKeyTitle : t.setupTryTitle;
    return (
        <Sheet
            title={SCREEN_NAME}
            about={t.setupTitle}
            onClose={onClose}
            footer={
                <>
                    <span class="k-touch-setup-dots" aria-label={t.setupStepOf(at + 1, steps.length)}>
                        {steps.map((one, index) => (
                            <span key={one.id} class={`k-touch-setup-dot${index === at ? ' is-now' : one.done || (one.id === 'try' && tried) ? ' is-done' : ''}`} />
                        ))}
                    </span>
                    <span class="k-win-grow" />
                    {at > 0 ? (
                        <Button onClick={() => setAt(at - 1)}>{t.setupBack}</Button>
                    ) : (
                        <Button onClick={onClose}>{t.setupLater}</Button>
                    )}
                    {last ? (
                        <Button kind="dark" onClick={onClose}>
                            {t.setupDone}
                        </Button>
                    ) : (
                        // The download may go on meanwhile: «Дальше» waits only for a step that is not begun.
                        <Button kind="dark" disabled={!step.done && !(step.id === 'model' && installing)} onClick={() => setAt(at + 1)}>
                            {t.setupNext}
                        </Button>
                    )}
                </>
            }
        >
            <p class="k-touch-setup-step">
                {t.setupStepOf(at + 1, steps.length)} · {title}
            </p>
            {body}
            {problem && <Note tone="danger">{problem}</Note>}
        </Sheet>
    );
}
