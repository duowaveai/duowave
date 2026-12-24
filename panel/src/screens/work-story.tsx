// «Шаги» on a task's «Подробности» (docs/plans/task-threads.md, section 10): the story of its runs (chat/story.ts) in
// people's words, from the asking to the end. One line stands for one thing that matters; what was done on the way folds
// into its counts («6 поисков, 9 страниц») and opens in place.

import type { ComponentChildren, JSX } from 'preact';
import { useState } from 'preact/hooks';

import type { ResultVersion, ResultView, TaskState } from '../api';
import type { OpenResult } from '../chat/open';
import { countsOf, usesShown, type Entry, type Question, type Step, type Use, type UseKind } from '../chat/story';
import { tr } from '../i18n';
import { KAgent, KChat, KCheck, KChevronDown, KClock, KCommand, KComputer, KEdit, KFile, KGlobe, KPause, KPlug, KProjects, KRefresh, KSearch, KShield, KSparkle, KUser, KWarn, type KIcon } from '../kit/icons';
import { ResultChip } from '../results/parts';
import { tookFor } from '../shell/spans';
import { dayTitle } from '../time';
import { Ring, timeOf } from './task-row';

/** So many things done show at once; the rest wait for a press. */
const SHOWN = 12;
/** So many letters of a person's words. */
const WORDS = 280;
/** An answer given sooner needs no word of how long it took. */
const SOON_MS = 60_000;

const ICONS: Record<UseKind, KIcon> = { search: KSearch, page: KGlobe, command: KCommand, edit: KEdit, read: KFile, screen: KComputer, other: KPlug };

/** What the lines of a story are drawn with. */
interface Around {
    /** The task's name: a request in the same words is not said twice. */
    title: string;
    /** What the task made: a thing of the story is drawn as its result and opens it. */
    results: ResultView[];
    versions: Record<string, ResultVersion[]>;
    open: OpenResult;
    /** The systems and agents the events name, by id. */
    names: Record<string, string>;
    /** Words added on the way that the doer has not read yet. */
    unread: string[];
}

/**
 * `now`: how the run stands while it goes, and what it is at; `ahead`: the entries of its plan that wait their turn.
 * A plan has an entry under way: what the run is at stands under it. One without a plan has a last line of its own.
 */
export function Story({ entries, now, ahead, ...around }: Around & { entries: Entry[]; now?: { state: TaskState; line: string }; ahead: string[] }) {
    let day = dayTitle(Date.now());
    const under = entries.filter((entry) => entry.is === 'step' && entry.state === 'working').pop();
    return (
        <ol class="k-story">
            {entries.map((entry, at) => {
                const own = dayTitle(entry.at);
                const time = own === day ? timeOf(entry.at) : `${own}, ${timeOf(entry.at)}`;
                day = own;
                return <Told key={`${entry.run}/${entry.is}/${at}`} entry={entry} time={time} doing={entry === under ? now?.line : undefined} {...around} />;
            })}
            {now && !under && <Line mark={<Ring row={{ state: now.state, fresh: false }} size={18} />} title={now.line || tr.tasks.states[now.state]} strong />}
            {ahead.map((text) => (
                <Line key={text} mark={<i class="k-story-ahead" />} title={text} quiet />
            ))}
        </ol>
    );
}

interface LineProps {
    mark: ComponentChildren;
    title?: ComponentChildren;
    sub?: ComponentChildren;
    time?: string;
    /** A line that stands for more than a step: the asking, a question, a thing made, the end. */
    strong?: boolean;
    /** It has not come yet. */
    quiet?: boolean;
    children?: ComponentChildren;
}

function Line({ mark, title, sub, time, strong, quiet, children }: LineProps) {
    return (
        <li class={`k-story-line${strong ? ' is-strong' : quiet ? ' is-quiet' : ''}`}>
            <span class="k-story-mark" aria-hidden="true">
                {mark}
            </span>
            <div class="k-story-body">
                {title && <p class="k-story-t">{title}</p>}
                {sub && <p class="k-story-s">{sub}</p>}
                {children}
            </div>
            {time && <span class="k-story-at">{time}</span>}
        </li>
    );
}

const icon = (Icon: KIcon): JSX.Element => <Icon size={14} />;

/** `doing`: what the run is at now, on the entry it is at. */
function Told({ entry, time, doing, title, results, versions, open, names, unread }: { entry: Entry; time: string; doing?: string } & Around) {
    const t = tr.run;
    switch (entry.is) {
        case 'asked':
            return (
                <Line mark={icon(KUser)} title={t.asked} time={time} strong>
                    {entry.words.trim() !== title && <Said words={entry.words} />}
                </Line>
            );
        case 'added':
            return (
                <Line mark={icon(KUser)} title={t.added} sub={unread.includes(entry.words) ? tr.router.noteUnread : undefined} time={time}>
                    <Said words={entry.words} />
                </Line>
            );
        case 'step':
            return <StepLine step={entry} time={time} doing={doing} />;
        case 'deeds': {
            const [first] = countsOf(entry.uses);
            return (
                <Line mark={icon(first ? ICONS[first.kind] : KAgent)} time={time}>
                    <Uses uses={entry.uses} />
                </Line>
            );
        }
        case 'question':
            return <QuestionLine question={entry} time={time} />;
        case 'made': {
            const kept = results.find((result) => result.draft === entry.id || result.file?.address === entry.id || (result.kind === 'branch' && result.title === entry.title));
            if (!kept) return <Line mark={icon(KSparkle)} title={entry.title} time={time} strong />;
            // As this run left it: a later one may have changed it since.
            const left = versions[kept.id]?.find((version) => version.work === entry.run)?.version;
            return (
                <Line mark={icon(KSparkle)} time={time}>
                    <ResultChip result={left ? { ...kept, version: left } : kept} open={open} />
                </Line>
            );
        }
        case 'paused': {
            // How long the hub was off is not known: only that the task went on after.
            const stood = entry.for === undefined ? t.pausedStill : entry.restart && !entry.last ? t.wentOn : tookFor(entry.for);
            return <Line mark={icon(entry.restart ? KRefresh : KPause)} title={entry.restart ? t.restarted : t.paused} sub={stood} time={time} />;
        }
        case 'moved':
            return <Line mark={icon(KProjects)} title={entry.title ? t.moved(entry.title) : t.movedSomewhere} time={time} />;
        case 'handed':
            return <Line mark={icon(KAgent)} title={t.handed(names[entry.to] ?? entry.to)} time={time} />;
        case 'limit':
            return <Line mark={icon(KClock)} title={t.limit} sub={entry.text} time={time} />;
        case 'checked':
            return (
                <Line mark={icon(entry.failed.length > 0 ? KWarn : KCheck)} title={entry.failed.length > 0 ? t.failed : t.passed} time={time}>
                    {entry.failed.map((command) => (
                        <code key={command} class="k-story-code">
                            {command}
                        </code>
                    ))}
                </Line>
            );
        case 'end': {
            const bad = entry.state !== 'done' && entry.state !== 'asking';
            return <Line mark={<Ring row={{ state: entry.state, fresh: true }} />} title={tr.tasks.states[entry.state]} sub={bad ? entry.why : undefined} time={time} strong />;
        }
    }
}

/** A person's words, as they were said; many of them open on a press. */
function Said({ words }: { words: string }) {
    const [open, setOpen] = useState(false);
    const long = words.length > WORDS;
    return (
        <>
            <p class="k-story-words">{long && !open ? `${words.slice(0, WORDS).trimEnd()}…` : words}</p>
            {long && (
                <button type="button" class="k-story-fold is-quiet" aria-expanded={open} onClick={() => setOpen(!open)}>
                    {open ? tr.run.fold : tr.run.whole}
                </button>
            )}
        </>
    );
}

/** An entry of the plan: how it stands, how long it took, and what was done in it. */
function StepLine({ step, time, doing }: { step: Step; time: string; doing?: string }) {
    const t = tr.run;
    const took = step.took >= 1000 ? tookFor(step.took) : null;
    const now = doing && doing !== step.text ? doing : null;
    const said = step.state === 'open' ? t.open : step.state === 'skipped' ? t.skipped : step.state === 'working' ? now : took;
    const lead = [step.yours ? tr.projects.entryYours : null, said].filter(Boolean).join(' · ');
    return (
        <Line mark={step.state === 'done' ? <KCheck size={16} class="is-ok" /> : <Ring row={{ state: step.state === 'working' ? 'going' : 'stopped', fresh: false }} size={18} />} title={step.text} time={time}>
            <Uses uses={step.uses} lead={lead} quiet />
        </Line>
    );
}

/** What was asked, and what came of it: one line of the story, not three. */
function QuestionLine({ question, time }: { question: Question; time: string }) {
    const t = tr.run;
    const { reply, words, wants, code, waited } = question;
    const answer = {
        waits: t.waits,
        yes: wants ? t.allowed : t.yes,
        no: wants ? t.declined : t.no,
        words: words ? t.said(words) : t.answered,
        given: t.answered,
        none: t.silent,
    }[reply];
    const late = reply !== 'waits' && reply !== 'none' && waited >= SOON_MS ? t.after(tookFor(waited)) : null;
    return (
        <Line mark={reply === 'waits' ? <Ring row={{ state: 'asking', fresh: false }} size={18} /> : icon(wants ? KShield : KChat)} title={!wants ? question.text : code ? t.wantsCommand : t.wants(wants)} time={time} strong>
            {code && <code class="k-story-code">{code}</code>}
            <p class={`k-story-s${reply === 'waits' ? ' is-warn' : ''}`}>{[answer, late].filter(Boolean).join(', ')}</p>
        </Line>
    );
}

// ─── What was done on the way ───────────────────────────────────────────────────────────────

/**
 * Things done, folded into their counts; one alone is said as it is. `quiet`: they stand under a step of the plan, after
 * how it went (`lead`).
 */
function Uses({ uses, lead, quiet }: { uses: Use[]; lead?: string; quiet?: boolean }) {
    const t = tr.run;
    const [open, setOpen] = useState(false);
    const [all, setAll] = useState(false);
    const shown = usesShown(uses);
    const first = lead && <span class="k-story-s">{lead}</span>;
    if (shown.length === 0) return first || null;
    const list = (some: Use[]) => (
        <ul class="k-story-uses">
            {some.map((use, at) => (
                <UseLine key={at} use={use} />
            ))}
        </ul>
    );
    if (shown.length === 1)
        return (
            <>
                {first}
                {list(shown)}
            </>
        );
    const counts = countsOf(uses).map(({ kind, count }) => t.counts[kind](count));
    const rest = shown.length - SHOWN;
    return (
        <>
            <p class="k-story-row">
                {first}
                <button type="button" class={`k-story-fold${quiet ? ' is-quiet' : ''}`} aria-expanded={open} onClick={() => setOpen(!open)}>
                    <span>{counts.join(', ') || t.onTheWay}</span>
                    <KChevronDown size={14} />
                </button>
            </p>
            {open && list(all ? shown : shown.slice(0, SHOWN))}
            {open && !all && rest > 0 && (
                <button type="button" class="k-story-fold is-quiet" onClick={() => setAll(true)}>
                    {t.moreUses(rest)}
                </button>
            )}
        </>
    );
}

function UseLine({ use }: { use: Use }) {
    if (use.kind === 'said') return <li class="is-said">{use.what}</li>;
    const Icon = ICONS[use.kind];
    return (
        <li>
            <Icon size={14} />
            <UseWhat use={use} />
            {use.refused && <em>{tr.run.refused}</em>}
        </li>
    );
}

/** The page as a link, the file by its name, the command as it is typed. */
function UseWhat({ use }: { use: Use }) {
    if (use.kind === 'page')
        return (
            <a href={use.what} target="_blank" rel="noreferrer" title={use.what}>
                {use.what.replace(/^https?:\/\/(www\.)?/i, '').replace(/\/$/, '')}
            </a>
        );
    if (use.kind === 'command') return <code title={use.what}>{use.what}</code>;
    if (use.kind === 'read' || use.kind === 'edit') return <span title={use.what}>{use.what.split('/').filter(Boolean).pop() ?? use.what}</span>;
    return <span>{use.what}</span>;
}
