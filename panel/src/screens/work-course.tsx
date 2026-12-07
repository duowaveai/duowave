// «Что было» (docs/plans/course-and-lessons.md, «The reader and the panel»): the story of a work or a request from the
// phrase to the end, through every system the work went to, read from the event log (`/api/v1/courses`). Steps of a
// run fold into one line with counts («24 шага: чтений 15, правок 6»), opened on a press. What a model guessed and
// what a system said of itself is marked.

import { useState } from 'preact/hooks';

import { CourseEvent, CourseView, api, problemOf } from '../api';
import { formatDate, tr } from '../i18n';
import { Button, Chip, Note, Row, RowGroup, Section, SkeletonRows } from '../kit/parts';
import { usePoll } from '../poll';

/** One line of the story: an event, or a run of steps folded. */
type Line = { event: CourseEvent } | { steps: CourseEvent[] };

const READS = new Set(['read', 'view', 'grep', 'glob', 'search', 'fetch', 'ls']);
const EDITS = new Set(['edit', 'write', 'multiedit', 'delete', 'move', 'notebookedit']);

/** Steps one after another fold into one line; any other event stands alone. */
export function linesOf(events: CourseEvent[]): Line[] {
    const lines: Line[] = [];
    for (const event of events) {
        const quiet = event.kind.startsWith('step.') && !['step.denied', 'step.limit', 'step.asks', 'step.begin', 'step.end'].includes(event.kind);
        const last = lines[lines.length - 1];
        if (quiet && last && 'steps' in last && last.steps[0].work === event.work) last.steps.push(event);
        else lines.push(quiet ? { steps: [event] } : { event });
    }
    return lines;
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

/** The grey words under a line: its system, its work, how it is known, a model's tokens. */
function subOf(event: CourseEvent, many: boolean): string {
    const t = tr.course;
    const data = event.data ?? {};
    const parts: string[] = [];
    if (event.kind === 'model' && typeof data.tokens_in === 'number' && typeof data.tokens_out === 'number') parts.push(t.tokens(data.tokens_in, data.tokens_out));
    if (event.kind === 'work.end' && typeof data.outcome === 'string') parts.push(t.outcomes[data.outcome] ?? data.outcome);
    if (event.kind === 'handoff' && typeof data.to_system === 'string') parts.push(`→ ${data.to_system}`);
    if (event.system) parts.push(event.system);
    if (many && event.work) parts.push(t.inWork(event.work));
    if (event.how === 'guessed') parts.push(t.guessed);
    if (event.how === 'told' && event.kind.startsWith('step.')) parts.push(t.told);
    return parts.join(' · ');
}

/** The line's own words: what was said, the model, the path or the command of a step. */
function titleOf(event: CourseEvent): string {
    const t = tr.course;
    const kind = t.kinds[event.kind] ?? event.kind;
    const data = event.data ?? {};
    const detail =
        event.text ??
        (typeof data.command === 'string' ? data.command : undefined) ??
        (typeof data.path === 'string' ? data.path : undefined) ??
        (typeof data.model === 'string' ? data.model : undefined) ??
        (typeof data.executor === 'string' ? data.executor : undefined);
    return detail ? `${kind}: ${detail}` : kind;
}

function Steps({ steps, many }: { steps: CourseEvent[]; many: boolean }) {
    const t = tr.course;
    const [open, setOpen] = useState(false);
    return (
        <>
            <Row
                compact
                title={t.stepsFolded(steps.length, stepsSum(steps))}
                sub={subOf(steps[0], many)}
                value={time(steps[steps.length - 1].at)}
                onClick={() => setOpen(!open)}
                label={open ? t.hideSteps : t.showSteps}
            />
            {open && steps.map((step) => <Row key={step.id} compact title={titleOf(step)} sub={subOf(step, many)} value={time(step.at)} />)}
        </>
    );
}

/** The story of a work (`work`) or a request's course (`course`). */
export function CourseStory({ work, course, request }: { work?: string; course?: string; request?: boolean }) {
    const t = tr.course;
    const [view, setView] = useState<CourseView | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    usePoll({
        every: 0,
        deps: [work, course],
        read: (signal) =>
            (course ? api.course(course, undefined, signal) : api.courseOf({ work }, signal))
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
            setView({ ...next, events: [...view.events, ...next.events], works: [...new Set([...view.works, ...next.works])] });
        } catch (e) {
            setProblem(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    const title = request ? t.titleRequest : t.title;
    if (problem) return <Section title={title}><Note tone="warn">{problem}</Note></Section>;
    if (!view) return <Section title={title}><SkeletonRows rows={3} label={t.reading} /></Section>;
    const many = view.works.length > 1;
    const lines = linesOf(view.events);
    return (
        <Section title={title} aside={view.works.length > 1 ? <Chip>{view.works.length}</Chip> : undefined}>
            {!view.course && work && <Note>{t.old}</Note>}
            {!lines.length ? (
                <Note>{t.empty}</Note>
            ) : (
                <RowGroup>
                    {lines.map((line) =>
                        'steps' in line ? (
                            <Steps key={line.steps[0].id} steps={line.steps} many={many} />
                        ) : (
                            <Row key={line.event.id} compact title={titleOf(line.event)} sub={subOf(line.event, many)} value={time(line.event.at)} />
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
