// The last screen, «Готово. Что подключим?» (docs/plans/onboarding-simple.md): four cards of what can be connected
// (onb/more.tsx), and one line under them that says what is ready: hearing and voice, who thinks, the agent with its
// download, the talk key. «Открыть стол» of the frame ends the steps. The word, the way in from anywhere, the
// computer's sleep, ScreenWave and the whole list of what is set are in «Расширенные настройки».

import type { ComponentChildren } from 'preact';
import { useState } from 'preact/hooks';

import { type MachineView, type PartNow, api, problemOf } from '../../api';
import { tr } from '../../i18n';
import { KAgent, KCall, KCheck, KGlobe, KList, KSparkle, KWarn, KWave } from '../../kit/icons';
import { Button, Chip, Kbd, Note, Row, RowGroup, Tile, Toggle } from '../../kit/parts';
import { ScreenOrb } from '../../kit/screen-orb';
import { usePanel } from '../../shell/context';
import { sizeWhole } from '../../ui/needs';
import { actionable, usePermissions } from '../../ui/permissions';
import { Sheet } from '../../ui/sheet';
import { dictationKeyLabel, useDictation } from '../../voice/dictation';
import { keyLabel, useTalkKeyChoice } from '../../voice/talk-key';
import { SCREEN_NAME, askTouchSetup, touchOffered, touchReady, useTouch } from '../../voice/touch';
import { useOwnAgent } from '../agent-connect';
import { boxName, boxesOf, chosenBox } from '../agent-boxes';
import { OutsideSection } from '../outside-access';
import { ownAgentInFirstSteps, ownAgentPercent } from '../own-agent-model';
import { useKeepAwake } from '../this-computer';
import { useVariants } from '../variants';
import { useParts } from './hi';
import { MoreCards } from './more';
import { useOnboarding, useStepNav } from './nav';
import { PartWindow } from './sign-in-card';
import { type Branch, partShown } from './steps';
import { useWord } from './word';
import '../../ui/onb-steps.css';

/** One thing of the line: its mark (ready, on its way, missing), a name and a state. */
function Ready({ mark, title, sub }: { mark: 'ok' | 'busy' | 'warn' | ComponentChildren; title: ComponentChildren; sub: string }) {
    return (
        <span class="os-ready">
            <i class={typeof mark === 'string' ? `is-${mark}` : undefined} aria-hidden="true">
                {mark === 'ok' ? <KCheck size={14} /> : mark === 'warn' ? <KWarn size={14} /> : mark === 'busy' ? <span class="k-spinner" /> : mark}
            </i>
            <span>
                <b>{title}</b>
                <small>{sub}</small>
            </span>
        </span>
    );
}

/** The agent of this computer in a few words: works, downloads, gets ready; the simple one where there is no other (it answers by the model, so without one it is not named). */
function useAgentWords(): { title: string; sub: string; mark: 'ok' | 'busy'; own: boolean } | null {
    const t = tr.onbSteps.done;
    const { status, known } = useOwnAgent();
    if (!known) return null;
    if (!status?.on) return { title: tr.onbSteps.agent.simple, sub: t.agentReady, mark: 'ok', own: false };
    const box = chosenBox(status);
    const title = box === 'light' ? tr.onbSteps.agent.light : box === 'hermes' ? tr.onbSteps.agent.full : boxName(box);
    if (status.phase === 'running') return { title, sub: t.agentReady, mark: 'ok', own: true };
    const percent = status.phase === 'downloading' ? ownAgentPercent(status) : null;
    return { title, sub: percent !== null ? t.agentGoing(Math.round(percent)) : t.agentSoon, mark: 'busy', own: true };
}

const bad = (part: PartNow) => part.state === 'failed' || part.state === 'missing';

function ReadyLine({ here }: { here: boolean }) {
    const t = tr.onbSteps.done;
    const parts = useParts();
    const agent = useAgentWords();
    const talk = useTalkKeyChoice();
    const ears = parts ? [parts.hearing, parts.voice].filter(partShown) : [];
    const thinks = parts?.thinking;
    const thinking = !!thinks && thinks.side !== 'none' && !!thinks.title;
    const heard = ears.some(bad) ? 'warn' : ears.some((part) => part.state === 'preparing') ? 'busy' : 'ok';
    // Nothing is known of it yet, or never will be (a speaker's hub): no empty bar.
    if (!parts && !here && !agent?.own) return null;
    return (
        <div class="os-readies" role="group" aria-label={t.status}>
            {ears.length > 0 && <Ready mark={heard} title={t.ears} sub={heard === 'warn' ? t.earsFailed : heard === 'busy' ? t.earsGoing : t.earsReady} />}
            {parts && <Ready mark={thinking ? 'ok' : 'warn'} title={thinking ? t.thinks(thinks!.title) : t.noModel} sub={thinking ? t.thinksSub : t.noModelSub} />}
            {agent && (thinking || agent.own) && <Ready mark={agent.mark} title={agent.title} sub={agent.sub} />}
            {here && <Ready mark={<KCall size={14} />} title={<Kbd>{keyLabel(talk)}</Kbd>} sub={t.keySub} />}
        </div>
    );
}

export function DoneStep({ branch, machine }: { branch: Branch; machine: MachineView | null }) {
    const t = tr.onbSteps.done;
    const [advanced, setAdvanced] = useState(false);
    // The talk key is the app's: a browser at a server's hub has none (26.12).
    const perms = usePermissions(branch === 'server');
    useStepNav({ advanced: () => setAdvanced(true) }, []);
    return (
        <section class="os-done">
            <header>
                <h1>{t.title}</h1>
                <p class="os-lead">{t.lead}</p>
            </header>
            <MoreCards branch={branch} machine={machine} />
            <ReadyLine here={branch === 'computer' || actionable(perms.view)} />
            {advanced && <AdvancedDone branch={branch} onClose={() => setAdvanced(false)} />}
        </section>
    );
}

/** A hub on a server has no screen of its own for the agent: its machines are chosen here, where it can run one. */
function ServerAgent() {
    const t = tr.onbSteps.agent;
    const own = useOwnAgent();
    const { status } = own;
    const [busy, setBusy] = useState<string | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const boxes = ownAgentInFirstSteps(status) ? boxesOf(status).filter((box) => box.available) : [];
    if (!status || boxes.length === 0) return null;
    const current = status.on ? chosenBox(status) : null;
    const choose = async (id: string) => {
        setBusy(id);
        setProblem(null);
        try {
            if (id !== chosenBox(status)) await api.ownAgentChoose(id);
            own.set(await api.ownAgentOn());
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(null);
        }
    };
    return (
        <>
            <RowGroup>
                {boxes.map((box) => (
                    <Row
                        key={box.id}
                        icon={
                            <Tile>
                                <KAgent size={18} />
                            </Tile>
                        }
                        title={box.id === 'light' ? t.light : t.full}
                        sub={(box.id === 'light' ? t.lightFacts : t.fullFacts)(sizeWhole(box.ramMb), box.downloaded || !box.downloadMb ? t.loaded : t.toLoad(sizeWhole(box.downloadMb)))}
                        end={
                            box.id === current ? (
                                <Chip tone="ok">{t.chosen}</Chip>
                            ) : (
                                <Button size="sm" busy={busy === box.id} disabled={!!busy} onClick={() => void choose(box.id)}>
                                    {t.choose}
                                </Button>
                            )
                        }
                    />
                ))}
            </RowGroup>
            {problem && <Note tone="danger">{problem}</Note>}
        </>
    );
}

function AdvancedDone({ branch, onClose }: { branch: Branch; onClose: () => void }) {
    const t = tr.onbSteps.advDone;
    const here = branch === 'computer';
    const onboarding = useOnboarding();
    const panel = usePanel();
    const word = useWord();
    const awake = useKeepAwake();
    const [open, setOpen] = useState<'anywhere' | 'set' | null>(null);
    useTouch();
    const screen = here && touchOffered() && !touchReady();
    const tile = (icon: ComponentChildren) => <Tile>{icon}</Tile>;
    const problem = word?.problem ?? awake.problem;
    const name = word?.name ?? tr.onbTry.wake.computer;
    return (
        <Sheet
            title={tr.onbSteps.advanced}
            about={t.about}
            onClose={onClose}
            footer={
                <Button kind="dark" onClick={onClose}>
                    {tr.onbSteps.ready}
                </Button>
            }
        >
            <RowGroup>
                {here && word && (
                    <Row
                        icon={tile(<KWave size={18} />)}
                        title={
                            <span class="os-title-chip">
                                {t.word(name)}
                                <Chip>{t.experiment}</Chip>
                            </span>
                        }
                        sub={word.downloads ? `${t.wordSub} ${word.downloads}.` : t.wordSub}
                        end={<Toggle checked={word.on} busy={word.busy} label={t.word(name)} onChange={word.set} />}
                    />
                )}
                {/* A hub on a speaker has no relay: nothing calls it from outside. */}
                {branch !== 'speaker' && (
                    <Row
                        icon={tile(<KGlobe size={18} />)}
                        title={t.anywhere}
                        sub={t.anywhereSub}
                        end={
                            <Button size="sm" onClick={() => setOpen('anywhere')}>
                                {t.anywhereOpen}
                            </Button>
                        }
                    />
                )}
                {here && awake.shown && (
                    <Row
                        icon={tile(<KSparkle size={18} />)}
                        title={t.awake}
                        sub={t.awakeSub}
                        end={<Toggle checked={!!awake.on} busy={!!awake.busy} label={t.awake} onChange={awake.set} />}
                    />
                )}
                {screen && (
                    <Row
                        icon={<ScreenOrb size={28} />}
                        title={SCREEN_NAME}
                        sub={tr.touch.cardOffSub}
                        end={
                            <Button
                                size="sm"
                                onClick={() => {
                                    askTouchSetup();
                                    onboarding.leave();
                                    panel.go('settings', 'touch');
                                }}
                            >
                                {t.anywhereOpen}
                            </Button>
                        }
                    />
                )}
                <Row
                    icon={tile(<KList size={18} />)}
                    title={t.set}
                    sub={t.setSub}
                    end={
                        <Button size="sm" onClick={() => setOpen('set')}>
                            {t.setOpen}
                        </Button>
                    }
                />
            </RowGroup>
            {problem && <Note tone="danger">{problem}</Note>}
            {branch === 'server' && <ServerAgent />}
            {open === 'anywhere' && (
                <Sheet title={t.anywhere} about={t.anywhereSub} icon={<KGlobe size={20} />} onClose={() => setOpen(null)}>
                    <OutsideSection />
                </Sheet>
            )}
            {open === 'set' && <SetWindow here={branch !== 'speaker'} onClose={() => setOpen(null)} />}
        </Sheet>
    );
}

/** «Что настроено»: the whole list; a row goes back to the screen where it is changed. */
function SetWindow({ here, onClose }: { here: boolean; onClose: () => void }) {
    const t = tr.onbSteps;
    const { goTo } = useOnboarding();
    const variants = useVariants();
    const talk = useTalkKeyChoice();
    const dictation = useDictation();
    const agent = useAgentWords();
    const [part, setPart] = useState<'hearing' | 'voice' | null>(null);
    const view = variants.view;
    const to = (step: string) => goTo && (() => goTo(step));
    return (
        <Sheet title={t.advDone.set} icon={<KList size={20} />} onClose={onClose}>
            <RowGroup>
                {here && <Row title={t.phrase.talkKey} value={<Kbd>{keyLabel(talk)}</Kbd>} onClick={to('first')} chevron />}
                {here && dictation?.app && (
                    <Row
                        title={t.phrase.dictation}
                        value={dictation.settings.on ? <Kbd>{dictationKeyLabel(dictation.settings.key, dictation.os)}</Kbd> : tr.onbHub.done.dictationOff}
                        onClick={to('first')}
                        chevron
                    />
                )}
                {view && (
                    <>
                        <Row title={t.advHi.who} value={view.thinking.title || tr.onbHub.done.notChosen} onClick={to('hi')} chevron />
                        <Row title={t.advHi.hearing} value={view.hearing.title || tr.onbHub.done.notChosen} onClick={() => setPart('hearing')} chevron />
                        <Row title={t.advHi.voice} value={view.voice.title || tr.onbHub.done.notChosen} onClick={() => setPart('voice')} chevron />
                    </>
                )}
                {agent && <Row icon={<KAgent size={18} />} title={agent.title} value={agent.sub} onClick={to('agent')} chevron />}
            </RowGroup>
            {part && <PartWindow part={part} variants={variants} onClose={() => setPart(null)} />}
        </Sheet>
    );
}
