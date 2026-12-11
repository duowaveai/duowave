// «Шаги» (docs/plans/course-and-lessons.md, «The reader and the panel»; docs/plans/landing-chat-tasks.md, «⋯»): the
// story of a work or a request from the phrase to the end, through every system the work went to, read from the event
// log (`/api/v1/courses`). Steps of a run fold into one line with counts («24 шага: чтений 15, правок 6»), opened on a
// press. What a model guessed and what a system said of itself is marked. The chat's «Все шаги» and a work's «Шаги»
// open it as a window (`StepsWindow`), by the answer's request or by the work.
//
// Every line is in people's words (the hand check of 11.12, N40): the gateway sends only the kinds its list marks as
// the story's, each has its name in the locale (the panel check holds that for every one), and an unnamed one from a
// newer gateway reads «Событие», never its id. Who did a step is named as «Кто ведёт» names it (`names`).

import { useState } from 'preact/hooks';

import { CourseEvent, CourseView, api, problemOf } from '../api';
import { formatDate, tr } from '../i18n';
import { Button, Chip, Note, Row, RowGroup, Section, SkeletonRows } from '../kit/parts';
import { usePoll } from '../poll';
import { Sheet } from '../ui/sheet';
import { seatWord } from './spend';

/** One line of the story: an event, or a run of steps folded. */
type Line = { event: CourseEvent } | { steps: CourseEvent[] };

const READS = new Set(['read', 'view', 'grep', 'glob', 'search', 'fetch', 'ls']);
const EDITS = new Set(['edit', 'write', 'multiedit', 'delete', 'move', 'notebookedit']);
/** What a run did, not what it said or met: these fold. What it said («Сказал») stands as a line of its own. */
const FOLDED = new Set(['step.tool', 'step.thinks', 'step.retry', 'step.chore']);

/** Steps one after another fold into one line; any other event stands alone, and so does a lone step. */
export function linesOf(events: CourseEvent[]): Line[] {
    const lines: Line[] = [];
    for (const event of events) {
        const quiet = FOLDED.has(event.kind);
        const last = lines[lines.length - 1];
        if (quiet && last && 'steps' in last && last.steps[0].work === event.work) last.steps.push(event);
        else lines.push(quiet ? { steps: [event] } : { event });
    }
    // «1 шаг» with nothing in it says less than the step itself.
    return lines.map((line) => ('steps' in line && line.steps.length === 1 ? { event: line.steps[0] } : line));
}

/** «чтений 15, правок 6, команд 3» of a run of steps. */
export function stepsSum(steps: CourseEvent[]): string {
    const t = tr.course;
    let reads = 0;
    let edits = 0;
    let commands = 0;
    for (const step of steps) {
        if (step.kind !== 'step.tool') continue;
        const tool = String(step.data?.tool ?? step.data?.kind ?? '').toLowerCase();
        if (step.data?.command) commands += 1;
        else if (EDITS.has(tool)) edits += 1;
        else if (READS.has(tool)) reads += 1;
    }
    return [reads ? t.reads(reads) : '', edits ? t.edits(edits) : '', commands ? t.commands(commands) : ''].filter(Boolean).join(', ');
}

function time(ms: number): string {
    return formatDate(ms, { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' });
}

/** The names of the systems and agents, by id (`CourseView.names`). */
type Names = Record<string, string>;

/** The grey words under a line: who did it, its work, how it is known, a model's tokens, a plan's progress. */
function subOf(event: CourseEvent, many: boolean, names: Names): string {
    const t = tr.course;
    const data = event.data ?? {};
    const parts: string[] = [];
    // A model call's seat as «Расход» names it, never its id (the second re-check of 11.12).
    if (event.kind === 'model' && typeof data.seat === 'string') parts.push(t.seat(seatWord(data.seat)));
    if (event.kind === 'model' && typeof data.tokens_in === 'number' && typeof data.tokens_out === 'number') parts.push(t.tokens(data.tokens_in, data.tokens_out));
    if (event.kind === 'work.end' && typeof data.outcome === 'string' && t.outcomes[data.outcome]) parts.push(t.outcomes[data.outcome]);
    if (event.kind === 'work.plan' && typeof data.done === 'number' && typeof data.total === 'number') parts.push(t.planOf(data.done, data.total));
    if (event.kind === 'handoff' && typeof data.to_system === 'string' && names[data.to_system]) parts.push(`→ ${names[data.to_system]}`);
    // An id the home no longer names stays out: an id is no name.
    if (event.system && names[event.system]) parts.push(names[event.system]);
    if (many && event.work) parts.push(t.inWork(event.work));
    if (event.how === 'guessed') parts.push(t.guessed);
    if (event.how === 'told' && event.kind.startsWith('step.')) parts.push(t.told);
    return parts.join(' · ');
}

/**
 * The line's own words: its kind in people's words, then what was said, the path or the command of a step, a model
 * call's model (its seat goes under it: the event's text is «agent · model», an id), a run's model, a work's state in
 * words.
 */
export function titleOf(event: CourseEvent): string {
    const t = tr.course;
    const data = event.data ?? {};
    const change = typeof data.change === 'string' ? data.change : '';
    // A person's words to a work: an answer to its question, «не сейчас» to it, or words added.
    const kind = (event.kind === 'work.answer' && t.answerChanges[change]) || t.kinds[event.kind] || t.someEvent;
    const reply = typeof data.reply === 'string' ? t.replies[data.reply] : undefined;
    // `work.state`: what changed — by the change where the state does not say it (going on after a pause), else by the
    // state it came to.
    const state = event.kind === 'work.state' ? t.stateChanges[change] || (typeof data.to === 'string' ? t.outcomes[data.to] : undefined) : undefined;
    if (event.kind === 'model') return typeof data.model === 'string' ? `${kind}: ${data.model}` : kind;
    const detail =
        event.text ||
        (typeof data.command === 'string' ? data.command : '') ||
        (typeof data.path === 'string' ? data.path : '') ||
        (typeof data.model === 'string' ? data.model : '') ||
        reply ||
        state;
    return detail ? `${kind}: ${detail}` : kind;
}

function Steps({ steps, many, names }: { steps: CourseEvent[]; many: boolean; names: Names }) {
    const t = tr.course;
    const [open, setOpen] = useState(false);
    return (
        <>
            <Row
                compact
                title={t.stepsFolded(steps.length, stepsSum(steps))}
                sub={subOf(steps[0], many, names)}
                value={time(steps[steps.length - 1].at)}
                onClick={() => setOpen(!open)}
                label={open ? t.hideSteps : t.showSteps}
            />
            {open && steps.map((step) => <Row key={step.id} compact title={titleOf(step)} sub={subOf(step, many, names)} value={time(step.at)} />)}
        </>
    );
}

/**
 * The story of a work (`work`), a request's course (`course`) or the course a request began (`of`, the chat's «Все
 * шаги»). `bare`: no title of its own, a window names it.
 */
export function CourseStory({ work, course, request, of, bare }: { work?: string; course?: string; request?: boolean; of?: string; bare?: boolean }) {
    const t = tr.course;
    const [view, setView] = useState<CourseView | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    usePoll({
        every: 0,
        deps: [work, course, of],
        read: (signal) =>
            (course ? api.course(course, undefined, signal) : of ? api.courseOf({ request: of }, signal) : api.courseOf({ work }, signal))
                .then((fresh) => {
                    if (signal.aborted) return;
                    setView(fresh);
                    setProblem(null);
                })
                .catch((e) => {
                    if (!signal.aborted) setProblem(problemOf(e));
                }),
    });
    const more = async () => {
        if (!view?.next || !view.course) return;
        setBusy(true);
        try {
            const next = await api.course(view.course, view.next);
            setView({ ...next, events: [...view.events, ...next.events], works: [...new Set([...view.works, ...next.works])], names: { ...view.names, ...next.names } });
        } catch (e) {
            setProblem(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    const title = bare ? undefined : request ? t.titleRequest : t.title;
    if (problem) return <Section title={title} label={t.title}><Note tone="warn">{problem}</Note></Section>;
    if (!view) return <Section title={title} label={t.title}><SkeletonRows rows={3} label={t.reading} /></Section>;
    const many = view.works.length > 1;
    const names = view.names ?? {};
    const lines = linesOf(view.events);
    return (
        <Section title={title} label={t.title} aside={view.works.length > 1 ? <Chip>{view.works.length}</Chip> : undefined}>
            {!view.course && work && <Note>{t.old}</Note>}
            {!lines.length ? (
                <Note>{t.empty}</Note>
            ) : (
                <RowGroup>
                    {lines.map((line) =>
                        'steps' in line ? (
                            <Steps key={line.steps[0].id} steps={line.steps} many={many} names={names} />
                        ) : (
                            <Row key={line.event.id} compact title={titleOf(line.event)} sub={subOf(line.event, many, names)} value={time(line.event.at)} />
                        ),
                    )}
                </RowGroup>
            )}
            {view.next && (
                <Button onClick={() => void more()} disabled={busy}>
                    {t.more}
                </Button>
            )}
        </Section>
    );
}

/** «Все шаги» of an answer (by its request) and «Шаги» of a work, as a window over the chat. */
export function StepsWindow({ request, work, onClose }: { request?: string; work?: string; onClose: () => void }) {
    const t = tr.course;
    return (
        <Sheet title={request ? t.titleRequest : t.title} onClose={onClose}>
            <CourseStory of={request} work={request ? undefined : work} bare />
        </Sheet>
    );
}
