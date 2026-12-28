// The path of a screen run (docs/plans/screen-path.md): ScreenWave's card where the command was given, in a chat, a
// project or a task's own talk. While the run goes the card is open: what happens now, the plan as a line down with the
// stage that goes unfolded. Ended, it folds to its head and the bar, and «Показать путь» opens the whole way with every
// step. The gateway builds the path (`talk/path.rs`), the phones draw the same one. The look: kit/areas/run-path.css.

import { useEffect, useRef, useState } from 'preact/hooks';

import { api, type PathKind, type PathStage, type PathStep, type RunPath, type TaskRow } from '../api';
import type { OpenResult } from '../chat/open';
import { currentStage, pathOf, piecesOf, shownSteps, stageView, toneOfPath, underWay, workedBy, type StageView } from '../chat/path';
import { tr } from '../i18n';
import { KApps, KChat, KCheck, KChevron, KChevronDown, KClose, KEdit, KInfo, KPause, KPlay, KSearch, KShield, KSparkle, KSpot, type KIcon } from '../kit/icons';
import { IconButton } from '../kit/parts';
import { ScreenOrb } from '../kit/screen-orb';
import { usePoll } from '../poll';
import { ShownThings } from '../results/shown';
import { tookFor } from '../shell/spans';
import { onPathMove } from '../voice/works';
import { GoButton, HaltButtons, haltsOf, useTaskActs } from './task-row';
import '../kit/areas/run-path.css';

/** Two reads of a path are this far apart at least: a run that acts speaks often. */
const SETTLE = 700;
/** While it goes it is read this often besides the live channel's word. */
const GOING_MS = 5000;
/** A time shorter than this is not shown, ms. */
const SHOWN = 100;

const ICONS: Record<PathKind, KIcon> = {
    think: KSparkle,
    look: KSearch,
    act: KSpot,
    type: KEdit,
    open: KApps,
    guard: KShield,
    ask: KInfo,
    said: KChat,
    pause: KPause,
    resume: KPlay,
};
/** A kind a newer gateway tells of is drawn as an act. */
const iconOf = (kind: PathKind): KIcon => ICONS[kind] ?? KSpot;
const wordOf = (kind: PathKind): string => tr.tasks.path.kinds[kind] ?? tr.tasks.path.kinds.act;

/** A clock that ticks every second while `on`. */
function useSecond(on: boolean): number {
    const [now, setNow] = useState(() => Date.now());
    useEffect(() => {
        if (!on) return;
        setNow(Date.now());
        const timer = window.setInterval(() => setNow(Date.now()), 1000);
        return () => window.clearInterval(timer);
    }, [on]);
    return now;
}

/** The path with its steps, read again at each step of the run while `on`. */
function useWhole(line: RunPath, on: boolean): { path: RunPath; failed: boolean; again: () => void } {
    const [whole, setWhole] = useState<RunPath | null>(null);
    const [failed, setFailed] = useState(false);
    const [moves, setMoves] = useState(0);
    const live = underWay(line.state);
    useEffect(() => {
        if (!on || !live) return;
        return onPathMove((work) => {
            if (work === line.work) setMoves((count) => count + 1);
        });
    }, [on, live, line.work]);
    const again = usePoll({
        read: (signal) =>
            api.runPath(line.work, signal).then(
                (path) => {
                    if (signal.aborted) return;
                    setWhole(path);
                    setFailed(false);
                },
                () => {
                    if (!signal.aborted) setFailed(true);
                },
            ),
        on,
        deps: [line.work, line.state],
        every: live ? GOING_MS : 0,
        version: moves,
        settle: SETTLE,
    });
    return { path: pathOf(line, whole), failed: failed && !whole, again };
}

/**
 * The card. `row`: the task as it stands now, on the last run's card only: what can be done with it. `onOpen` leads to
 * the task; none in its own talk. `open`: its last screenshot.
 */
export function RunPathCard({ line, row, current = false, onOpen, open }: { line: RunPath; row?: TaskRow; current?: boolean; onOpen?: () => void; open: OpenResult }) {
    const t = tr.tasks.path;
    // What the person pressed; none: open while the run goes. It is asked anew when the run ends.
    const [asked, setAsked] = useState<{ open: boolean; live: boolean } | null>(null);
    const lineLive = underWay(line.state);
    const wants = asked && asked.live === lineLive ? asked.open : lineLive;
    const { path, failed, again } = useWhole(line, wants || lineLive);
    const live = underWay(path.state);
    const heard = useRef({ asOf: path.asOf, at: Date.now() });
    if (heard.current.asOf !== path.asOf) heard.current = { asOf: path.asOf, at: Date.now() };
    const now = useSecond(path.state === 'going');
    const took = workedBy(path, heard.current.at, now);
    const tone = toneOfPath(path.state);
    const facts = [took >= SHOWN && tookFor(took), path.acts > 0 && t.acts(path.acts)].filter(Boolean).join(' · ');
    const flip = () => setAsked({ open: !wants, live: lineLive });
    return (
        <section class={`k-path is-${tone}${live ? ' is-live' : ''}${current ? ' is-current' : ''}`} aria-label={t.label(path.name, path.title)} data-path={path.work}>
            <header class="k-path-head">
                <ScreenOrb size={34} class={path.state === 'going' ? 'is-going' : 'is-still'} />
                <div class="k-path-name">
                    <p class="k-path-over">
                        <span>{path.name}</span>
                        <b key={path.state} role="status">
                            {tr.tasks.states[path.state] ?? path.state}
                        </b>
                    </p>
                    <h4>{path.title}</h4>
                </div>
                {row && <Acts row={row} />}
                {onOpen && <IconButton label={t.openTask} icon={KChevron} kind="plain" size={15} onClick={onOpen} />}
            </header>
            <Bar path={path} />
            {path.now && live && <Now path={path} />}
            <div class={`k-path-fold${wants ? ' is-open' : ''}`} inert={!wants}>
                <div>{wants || live || asked ? <Way path={path} failed={failed} again={again} /> : null}</div>
            </div>
            {path.frame && !live && <ShownThings results={[path.frame]} open={open} />}
            <footer class="k-path-foot">
                <span>{facts}</span>
                {(path.stages.length > 0 || path.end) && (
                    <button type="button" class={`k-path-flip${wants ? ' is-open' : ''}`} aria-expanded={wants} onClick={flip}>
                        {wants ? t.hide : t.show}
                        <KChevronDown size={14} />
                    </button>
                )}
            </footer>
        </section>
    );
}

/** Pause, stop, «Продолжить», «Ещё раз»: the task's own. */
function Acts({ row }: { row: TaskRow }) {
    const acts = useTaskActs(row);
    return (
        <span class="k-path-acts">
            {acts.problem && (
                <b class="k-path-problem" role="alert">
                    {acts.problem}
                </b>
            )}
            {haltsOf(row) && <HaltButtons row={row} acts={acts} size={15} />}
            <GoButton row={row} acts={acts} seen />
        </span>
    );
}

/** A piece per entry of the plan; without a plan one that runs while the work does. */
function Bar({ path }: { path: RunPath }) {
    const pieces = piecesOf(path);
    if (pieces.length === 0) return path.state === 'going' ? <div class="k-path-bar is-free" aria-hidden="true" /> : null;
    const done = path.plan?.done ?? pieces.filter((state) => state === 'done').length;
    const total = path.plan?.total ?? pieces.length;
    return (
        <div class="k-path-bar" role="progressbar" aria-valuemin={0} aria-valuemax={total} aria-valuenow={done}>
            {pieces.map((state, at) => (
                <i key={at} class={`is-${state}`} />
            ))}
        </div>
    );
}

/** What happens at this moment. */
function Now({ path }: { path: RunPath }) {
    const { kind, text } = path.now!;
    const Icon = iconOf(kind);
    return (
        <p class={`k-path-now is-${kind}`}>
            <Icon size={15} />
            <span key={text ?? kind}>{text ?? wordOf(kind)}</span>
        </p>
    );
}

/** The way: a line down, a node per stage, its steps under it, its last words at the end. */
function Way({ path, failed, again }: { path: RunPath; failed: boolean; again: () => void }) {
    const t = tr.tasks.path;
    const [pressed, setPressed] = useState<Record<string, boolean>>({});
    const keyOf = (stage: PathStage, at: number) => stage.text ?? `#${at}`;
    const at = currentStage(path);
    if (failed)
        return (
            <p class="k-path-note" role="alert">
                {t.unread}{' '}
                <button type="button" class="k-path-flip" onClick={again}>
                    {t.retry}
                </button>
            </p>
        );
    return (
        <ol class="k-path-way">
            {path.stages.map((stage, nth) => {
                const key = keyOf(stage, nth);
                const view = stageView(path, nth, pressed[key]);
                const press = () => setPressed((known) => ({ ...known, [key]: view !== 'open' }));
                return <Stage key={key} stage={stage} view={view} now={nth === at && underWay(path.state)} alone={path.stages.length === 1} waits={path.state === 'asking'} onPress={press} />;
            })}
            {!!path.cut && <li class="k-path-note">{t.cut(path.cut)}</li>}
            {path.end && (
                <li class={`k-path-stage is-end is-${toneOfPath(path.state)}`}>
                    <span class="k-path-node" aria-hidden="true">
                        {path.state === 'done' ? <KCheck size={12} /> : <KClose size={11} />}
                    </span>
                    <p class="k-path-end">{path.end}</p>
                </li>
            )}
        </ol>
    );
}

function Stage({ stage, view, now, alone, waits, onPress }: { stage: PathStage; view: StageView; now: boolean; alone: boolean; waits: boolean; onPress: () => void }) {
    const t = tr.tasks.path;
    const { steps, earlier } = shownSteps(stage, view);
    const title = stage.text ?? (alone ? t.noPlan : t.start);
    const side = stage.took && stage.took >= SHOWN ? tookFor(stage.took) : '';
    const inner = (
        <>
            <span class="k-path-title">
                {title}
                {stage.yours && <span class="k-plan-yours">{t.yours}</span>}
                <span class="k-hide">{`, ${t.stage[stage.state] ?? ''}`}</span>
            </span>
            {side && <span class="k-path-side">{side}</span>}
            {stage.count > 0 && <KChevronDown size={14} />}
        </>
    );
    return (
        <li class={`k-path-stage is-${stage.state}${stage.count > 0 ? ' is-tried' : ''}${now ? ' is-now' : ''}${now && waits ? ' is-waits' : ''}`} aria-current={now ? 'step' : undefined}>
            <span class="k-path-node" aria-hidden="true">
                {stage.state === 'done' && <KCheck size={12} />}
            </span>
            {stage.count > 0 ? (
                <button type="button" class={`k-path-line${view !== 'closed' ? ' is-open' : ''}`} aria-expanded={view !== 'closed'} onClick={onPress}>
                    {inner}
                </button>
            ) : (
                <p class="k-path-line">{inner}</p>
            )}
            {view !== 'closed' && (
                <ul class="k-path-steps">
                    {earlier > 0 && (
                        <li>
                            <button type="button" class="k-path-flip" onClick={onPress}>
                                {t.earlier(earlier)}
                            </button>
                        </li>
                    )}
                    {steps.map((step, nth) => (
                        <Step key={step.id} step={step} app={step.app === steps[nth - 1]?.app ? undefined : step.app} />
                    ))}
                </ul>
            )}
        </li>
    );
}

/** `app`: the app in front, where it is another than at the step before. */
function Step({ step, app }: { step: PathStep; app?: string }) {
    const t = tr.tasks.path;
    const Icon = iconOf(step.kind);
    const words = step.kind === 'guard' && step.text ? t.guarded(step.text) : step.kind === 'pause' && step.by === 'mouse' ? t.mouse : (step.text ?? wordOf(step.kind));
    const reply = step.kind !== 'ask' || step.state === 'waits' ? null : (step.answer ?? (step.reply === 'yes' || step.reply === 'no' ? t.replies[step.reply] : step.reply ? null : t.noReply));
    const more = [step.state === 'failed' && step.kind !== 'ask' && t.failed, app, step.took && step.took >= SHOWN && tookFor(step.took)].filter(Boolean).join(' · ');
    return (
        <li class={`k-path-step is-${step.kind} is-${step.state}${step.effect ? ' is-effect' : ''}`}>
            <Icon size={14} />
            <span class="k-path-words">
                {words}
                {reply && <b class={`k-path-reply${step.reply === 'no' || !step.reply ? ' is-no' : ''}`}>{reply}</b>}
            </span>
            {more && <span class="k-path-side">{more}</span>}
        </li>
    );
}
