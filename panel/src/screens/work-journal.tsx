// Вкладка «Журнал» работы в рабочей папке (docs/plans/router-and-works.md, решение 20, этап 3): запуски работы и журнал
// выбранного — что агент пишет и думает, каждый вызов с файлом или командой и выводом, правки разницей «было / стало»,
// шаги его помощников вложенно, ошибки и отказы, свои шаги шлюза (копия, подготовка, коммит, ветка в папку, проверки).
// Идущий запуск дописывается вживую (`…/log?after=`); «Только ошибки» и поиск — у шлюза; «Скачать как есть» — сырой
// файл запуска. Журнал местный и только администратору: в нём куски кода.

// In the one interface (docs/plans/one-interface.md, stage 4) the tab is laid out with the kit: the runs as chips, «Только
// ошибки» as a switch, the search as the kit's field, the steps as a list of the work's page.

import type { ComponentChildren } from 'preact';
import { useEffect, useMemo, useRef, useState } from 'preact/hooks';

import { FolderRun, FolderWorkView, RunStep, WorkView, api, fetchRunRaw, problemOf } from '../api';
import { formatDate, formatNumber, tr } from '../i18n';
import { Button, ChipButton, Chips, Note, Row, RowGroup, SearchField, Section, SkeletonRows, Toggle } from '../kit/parts';
import { usePoll } from '../poll';
import { usePanel } from '../shell/context';
import { giveFile } from '../ui/give-file';
import { tokensShort } from './works';
import '../kit/areas/face.css';

/** Пока запуск идёт, журнал дочитывается так часто. */
const LIVE_MS = 1500;

/** Работа в папке у помощника и её запуски; пока идёт — перечитываются. */
export function useFolderRuns(work: WorkView): { folder: FolderWorkView | null; runs: FolderRun[]; problem: string | null } {
    const panel = usePanel();
    const [folder, setFolder] = useState<FolderWorkView | null>(null);
    const [runs, setRuns] = useState<FolderRun[]>([]);
    const [problem, setProblem] = useState<string | null>(null);
    const going = work.state === 'working' || work.state === 'queued';
    usePoll({
        on: work.kind === 'folder',
        every: going ? 3000 : 0,
        version: panel.version,
        settle: 800,
        deps: [work.id, work.state],
        read: (signal) =>
            api
                .workRuns(work.id, signal)
                .then((answer) => {
                    if (signal.aborted) return;
                    setFolder(answer.work);
                    setRuns(answer.runs);
                    setProblem(null);
                })
                .catch((e) => !signal.aborted && setProblem(problemOf(e))),
    });
    return { folder, runs, problem };
}

function runWhat(run: FolderRun): string {
    return run.what === 'note' ? tr.router.runNote : run.what === 'resume' ? tr.router.runResume : tr.router.runWork;
}

export function Journal({ work }: { work: WorkView }) {
    const { runs, problem } = useFolderRuns(work);
    const [picked, setPicked] = useState<number | null>(null);
    const [trouble, setTrouble] = useState(false);
    const [find, setFind] = useState('');
    const [said, setSaid] = useState<string | null>(null);
    const last = runs.length > 0 ? runs[runs.length - 1].n : null;
    const n = picked ?? last;
    const run = runs.find((entry) => entry.n === n);
    const raw = (of: number): void => {
        setSaid(null);
        giveFile(`run/${work.id}/${of}`, () => fetchRunRaw(work.id, of))
            .then(setSaid)
            .catch((error: unknown) => setSaid(problemOf(error)));
    };
    return (
        <Section
            title={tr.router.tabJournal}
            aside={
                run && (
                    <Button size="sm" onClick={() => raw(run.n)}>
                        {tr.router.downloadRaw}
                    </Button>
                )
            }
        >
            <p class="k-sub k-face-under">{tr.router.journalLocal}</p>
            {problem && <Note tone="warn">{problem}</Note>}
            {said && (
                <Note>
                    <span role="status">{said}</span>
                </Note>
            )}
            {runs.length > 1 && (
                <Chips label={tr.router.runsTitle}>
                    {runs.map((entry) => (
                        <ChipButton key={entry.n} filter selected={entry.n === n} onClick={() => setPicked(entry.n)}>
                            {tr.router.runOf(entry.n, runWhat(entry))}
                            {!entry.endedAt && ` · ${tr.router.runGoing}`}
                        </ChipButton>
                    ))}
                </Chips>
            )}
            <RowGroup>
                <Row compact title={tr.router.onlyTrouble} end={<Toggle checked={trouble} label={tr.router.onlyTrouble} onChange={setTrouble} />} />
            </RowGroup>
            <SearchField value={find} onInput={setFind} placeholder={tr.router.journalFind} />
            {!run ? (
                !problem && (runs.length === 0 ? <Note>{tr.router.journalEmpty}</Note> : <SkeletonRows rows={3} label={tr.router.reading} />)
            ) : (
                <RunSteps key={`${work.id}:${run.n}`} work={work.id} run={run} trouble={trouble} find={find.trim()} />
            )}
        </Section>
    );
}

/** Шаги одного запуска: с начала, потом дочитываются с `next`, пока запуск идёт. */
function RunSteps({ work, run, trouble, find }: { work: string; run: FolderRun; trouble: boolean; find: string }) {
    const panel = usePanel();
    const [steps, setSteps] = useState<RunStep[] | null>(null);
    const [going, setGoing] = useState(!run.endedAt);
    const [problem, setProblem] = useState<string | null>(null);
    const next = useRef(0);
    /** Чем отобраны шаги, что уже прочитаны: другой отбор — читать с начала. */
    const asked = useRef<string | null>(null);
    const [debounced, setDebounced] = useState(find);
    useEffect(() => {
        const timer = window.setTimeout(() => setDebounced(find), 300);
        return () => window.clearTimeout(timer);
    }, [find]);
    usePoll({
        every: going ? LIVE_MS : 0,
        version: panel.version,
        deps: [work, run.n, trouble, debounced],
        read: (signal) => {
            const query = `${trouble}:${debounced}`;
            const fresh = asked.current !== query;
            if (fresh) next.current = 0;
            return api
                .workLog(work, run.n, { after: next.current, trouble, find: debounced || undefined }, signal)
                .then((read) => {
                    if (signal.aborted) return;
                    asked.current = query;
                    next.current = read.next;
                    setSteps((known) => (fresh ? read.steps : [...(known ?? []), ...read.steps]));
                    setGoing(read.going);
                    setProblem(null);
                })
                .catch((e) => !signal.aborted && setProblem(problemOf(e)));
        },
    });
    // Вызов и его продолжение — одна строка: последний шаг с тем же `id` дополняет первый.
    const shown = useMemo(() => merged(steps ?? []), [steps]);
    if (problem) return <Note tone="warn">{problem}</Note>;
    if (!steps) return <SkeletonRows rows={3} label={tr.router.reading} />;
    return (
        <>
            {going && <p class="k-small">{tr.router.journalLive}</p>}
            {run.cut && <Note>{tr.router.journalCut}</Note>}
            {shown.length === 0 ? (
                <Note>{trouble || find ? tr.router.journalNothingFound : tr.router.journalEmpty}</Note>
            ) : (
                <ol class="k-face-steps">
                    {shown.map((step) => (
                        <Step key={step.n} step={step} skew={panel.feed.skew} />
                    ))}
                </ol>
            )}
        </>
    );
}

/** Шаги с вызовами, сложенными по `id`: место — первого, состояние, вывод и разница — последнего. */
function merged(steps: RunStep[]): RunStep[] {
    const out: RunStep[] = [];
    const at = new Map<string, number>();
    for (const step of steps) {
        if (step.type === 'tool' && step.id) {
            const known = at.get(step.id);
            if (known !== undefined) {
                const first = out[known];
                out[known] = { ...first, ...step, n: first.n, at: first.at, diff: step.diff?.length ? step.diff : first.diff, output: step.output ?? first.output };
                continue;
            }
            at.set(step.id, out.length);
        }
        out.push(step);
    }
    return out;
}

function time(ms: number, skew: number): string {
    return formatDate(ms - skew, { hour: '2-digit', minute: '2-digit', second: '2-digit' });
}

function toolVerb(kind: string | undefined): string {
    switch (kind) {
        case 'read':
            return tr.router.toolRead;
        case 'edit':
            return tr.router.toolEdit;
        case 'delete':
            return tr.router.toolDelete;
        case 'move':
            return tr.router.toolMove;
        case 'search':
            return tr.router.toolSearch;
        case 'execute':
            return tr.router.toolExecute;
        case 'think':
            return tr.router.toolThink;
        case 'fetch':
            return tr.router.toolFetch;
        case 'switch_mode':
            return tr.router.toolSwitch;
        default:
            return tr.router.toolOther;
    }
}

function choreWord(chore: RunStep['chore']): string {
    switch (chore) {
        case 'copy':
            return tr.router.choreCopy;
        case 'prepare':
            return tr.router.chorePrepare;
        case 'commit':
            return tr.router.choreCommit;
        case 'fetch':
            return tr.router.choreFetch;
        default:
            return tr.router.choreCheck;
    }
}

/** Что сказать о шаге одной строкой — и что показать под ней. */
function Step({ step, skew }: { step: RunStep; skew: number }) {
    const nested = !!step.parent;
    const failed = (step.type === 'tool' && step.state === 'failed') || (step.type === 'chore' && step.ok === false) || step.type === 'denied' || (step.type === 'asks' && step.allowed === false) || (step.type === 'end' && step.outcome !== 'ok');
    const mono = step.type === 'tool' || step.type === 'chore';
    const cls = `k-face-step${nested ? ' is-nested' : ''}${failed ? ' is-trouble' : ''}`;
    let line: string;
    let body: ComponentChildren = null;
    switch (step.type) {
        case 'begin':
            line = tr.router.stepBegin(step.model ?? '—');
            if (step.prompt)
                body = (
                    <details class="k-face-more-text">
                        <summary>{tr.router.stepPrompt}</summary>
                        <pre class="k-face-code">{step.prompt}</pre>
                    </details>
                );
            break;
        case 'says':
            line = tr.router.stepSays;
            body = <p class="k-text k-face-pre">{step.text}</p>;
            break;
        case 'thinks':
            line = tr.router.stepThinks;
            body = <p class="k-sub k-face-pre k-face-thought">{step.text}</p>;
            break;
        case 'tool': {
            const what = step.command ?? step.path ?? step.title ?? '';
            line = `${toolVerb(step.kind)} ${what}${step.state === 'failed' ? ` · ${tr.router.toolFailed}` : step.state === 'in_progress' || step.state === 'pending' ? ' …' : ''}`;
            const diff = step.diff ?? [];
            if (step.output || diff.length > 0)
                body = (
                    <details class="k-face-more-text" open={step.state === 'failed'}>
                        <summary>{diff.length > 0 ? `${tr.router.diffWas} / ${tr.router.diffNow}` : tr.router.toolOutput}</summary>
                        {diff.map((change, index) => (
                            <div key={index} class="k-face-diff">
                                <code class="k-mono">{change.path}</code>
                                {change.old !== undefined && <pre class="k-face-code is-was">{change.old}</pre>}
                                <pre class="k-face-code is-now">{change.new}</pre>
                            </div>
                        ))}
                        {step.output && <pre class="k-face-code">{step.output}</pre>}
                    </details>
                );
            break;
        }
        case 'plan':
            line = tr.router.stepPlan;
            body = (
                <ul class="k-face-plan">
                    {(step.entries ?? []).map((entry, index) => (
                        <li key={index} class={`is-${entry.state}`}>
                            {entry.text}
                        </li>
                    ))}
                </ul>
            );
            break;
        case 'usage': {
            const tokens = step.tokens ? step.tokens.input + step.tokens.output + step.tokens.cacheRead + step.tokens.cacheWrite : 0;
            const parts = [tokens ? tr.router.stepUsage(tr.router.tokens(tokensShort(tokens))) : null, step.used && step.size ? tr.router.stepContext(tokensShort(step.used), tokensShort(step.size)) : null];
            line = parts.filter(Boolean).join(' · ') || tr.router.stepUsage('—');
            break;
        }
        case 'retry':
            line = step.waitMs ? tr.router.stepRetryIn(step.reason ?? '', formatNumber(Math.round(step.waitMs / 1000))) : tr.router.stepRetry(step.reason ?? '');
            break;
        case 'limit':
            line = step.until ? tr.router.stepLimit(formatDate(step.until - skew, { hour: '2-digit', minute: '2-digit' })) : tr.router.stepLimitUnknown;
            break;
        case 'denied':
            line = tr.router.stepDenied(step.what || step.tool || '');
            break;
        case 'asks':
            line = tr.router.stepAsked(step.what || step.tool || '', !!step.allowed);
            break;
        case 'chore':
            line = step.chore === 'check' && !step.command ? tr.router.choreChecksSkipped : `${choreWord(step.chore)}${step.command ? `: ${step.command}` : ''}${step.ok === false ? ` · ${tr.router.toolFailed}` : ''}`;
            if (step.output && step.chore !== 'copy' && step.output !== 'skipped')
                body = (
                    <details class="k-face-more-text" open={step.ok === false}>
                        <summary>{tr.router.toolOutput}</summary>
                        <pre class="k-face-code">{step.output}</pre>
                    </details>
                );
            break;
        case 'cut':
            line = tr.router.stepCut;
            break;
        default:
            line = tr.router.stepEnd;
            body = (
                <>
                    {step.text && <p class="k-text k-face-pre">{step.text}</p>}
                    {step.error && <p class="k-text k-face-pre k-face-trouble">{step.error}</p>}
                </>
            );
    }
    return (
        <li class={cls}>
            <span class="k-small k-num k-face-step-time">{time(step.at, skew)}</span>
            <div class="k-face-step-main">
                <span class={`k-face-step-line${mono ? ' k-mono' : ''}`}>
                    {nested && <span class="k-sub">{tr.router.subagent} · </span>}
                    {line}
                </span>
                {body}
            </div>
        </li>
    );
}
