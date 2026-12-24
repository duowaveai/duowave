// «Технические подробности» of a task's «Подробности» (docs/plans/task-threads.md, section 10): what a person asks for
// only when something is to be looked into. Folded at the page's end: where the run stood (its number, folder, copy,
// session), every call of a model with what it cost, a folder run's journal, and the log's records as they are. Its
// addresses are the old tabs' (`#/tasks/<work>/where`, `/deals`, `/journal`): each opens the part it names.

import type { ComponentChildren } from 'preact';
import { useEffect, useRef, useState } from 'preact/hooks';

import { api, type DraftView, type FolderWorkView, type ModelDeal, type TaskRun, type WorkView } from '../api';
import { tr } from '../i18n';
import { KCheck, KChevron, KCopy } from '../kit/icons';
import { Button, Row, RowGroup, SkeletonRows } from '../kit/parts';
import { usePanel } from '../shell/context';
import { whenOf } from '../shell/spans';
import { dealsMoney, moneyOf, outcomeWord, reasonWord, seatWord } from './spend';
import { StepsWindow } from './work-course';
import { Journal, useFolderRuns } from './work-journal';
import { useWork } from './work-read';
import { AgentLog } from './workshop';
import { placeWord, tokensShort } from './works';

/** So many calls show at once: an agent makes a hundred. */
const CALLS = 8;
/** So many letters of what a tool brought. */
const DATA = 4000;

export type TechPart = 'where' | 'deals' | 'journal';
export const techPart = (item: string | null | undefined): TechPart | null => (item === 'where' || item === 'deals' || item === 'journal' ? item : null);

/** `named`: the run the address names; `deals`: the calls of all the task's runs. */
export function Tech({ named, runs, deals, part }: { named: WorkView; runs: TaskRun[]; deals: ModelDeal[] | null; part: TechPart | null }) {
    const t = tr.run;
    const { skew } = usePanel().feed;
    const [open, setOpen] = useState(part !== null);
    const [picked, setPicked] = useState(named.id);
    const [records, setRecords] = useState(false);
    const other = useWork(picked === named.id ? null : picked);
    const work = picked === named.id ? named : other.work?.id === picked ? other.work : null;
    useEffect(() => {
        if (part) setOpen(true);
    }, [part]);
    return (
        <section class="k-run-tech">
            <button type="button" class="k-run-tech-head" aria-expanded={open} onClick={() => setOpen(!open)}>
                <KChevron size={16} />
                {t.tech}
            </button>
            {open && (
                <div class="k-run-tech-in">
                    {runs.length > 1 && (
                        <div class="k-run-runs" role="group" aria-label={tr.router.runsTitle}>
                            {runs.map((run, at) => (
                                <button key={run.work} type="button" class={`k-tk-chip${run.work === picked ? ' is-on' : ''}`} aria-pressed={run.work === picked} onClick={() => setPicked(run.work)}>
                                    {tr.router.runOf(at + 1, whenOf(run.at, skew))}
                                </button>
                            ))}
                        </div>
                    )}
                    {!work ? <SkeletonRows rows={3} label={tr.router.reading} /> : <RunPart key={work.id} work={work} part={part} />}
                    {deals && deals.length > 0 && (
                        <Part here={part === 'deals'} title={t.calls} aside={t.callsSum(deals.length, tokensShort(tokensOf(deals)), dealsMoney(deals))}>
                            <Calls deals={deals} />
                        </Part>
                    )}
                    <RowGroup>
                        <Row title={t.records} sub={t.recordsSub} onClick={() => setRecords(true)} />
                    </RowGroup>
                </div>
            )}
            {records && <StepsWindow work={picked} onClose={() => setRecords(false)} />}
        </section>
    );
}

/** One run of the task: where it stood, and its journal. */
function RunPart({ work, part }: { work: WorkView; part: TechPart | null }) {
    const { folder } = useFolderRuns(work);
    return (
        <>
            <Part here={part === 'where'}>
                <Where work={work} folder={folder} />
            </Part>
            {work.kind === 'folder' && (
                <Part here={part === 'journal'}>
                    <Journal work={work} />
                </Part>
            )}
            {work.kind === 'app' && work.target && (
                <Part here={part === 'journal'}>
                    <AgentLog id={work.target} title={work.title} />
                </Part>
            )}
            {['tool', 'task'].includes(work.kind) && work.result?.data && (
                <Part here={false} title={tr.router.data}>
                    <pre class="k-face-code">{work.result.data.slice(0, DATA)}</pre>
                </Part>
            )}
        </>
    );
}

/** A part of it. `here`: the address names it, so it comes into view. */
function Part({ here, title, aside, children }: { here: boolean; title?: string; aside?: string; children: ComponentChildren }) {
    const box = useRef<HTMLDivElement>(null);
    useEffect(() => {
        if (here) box.current?.scrollIntoView({ block: 'start' });
    }, [here]);
    return (
        <div ref={box} class="k-run-part">
            {title && (
                <p class="k-run-part-head">
                    <b>{title}</b>
                    {aside && <span>{aside}</span>}
                </p>
            )}
            {children}
        </div>
    );
}

// ─── The model's calls ──────────────────────────────────────────────────────────────────────

const tokensOf = (deals: ModelDeal[]): number => deals.reduce((all, deal) => all + deal.tokens.input + deal.tokens.output, 0);

function Calls({ deals }: { deals: ModelDeal[] }) {
    const t = tr.run;
    const { skew } = usePanel().feed;
    const [all, setAll] = useState(false);
    const rest = deals.length - CALLS;
    return (
        <>
            <RowGroup>
                {(all ? deals : deals.slice(0, CALLS)).map((deal) => (
                    <Call key={deal.id} deal={deal} skew={skew} />
                ))}
            </RowGroup>
            {!all && rest > 0 && (
                <Button size="sm" onClick={() => setAll(true)}>
                    {t.callsMore(rest)}
                </Button>
            )}
        </>
    );
}

/** A call: the model, its seat, why it and where it thinks; the tokens under them, the money at the right. */
function Call({ deal, skew }: { deal: ModelDeal; skew: number }) {
    const cache = deal.tokens.cacheRead + deal.tokens.cacheWrite;
    // At home the money says it («дома, бесплатно»): the place is not repeated.
    const notes = [seatWord(deal.seat), reasonWord(deal.reason), deal.billing === 'local' ? null : placeWord(deal.place), outcomeWord(deal.outcome, deal.ms)].filter(Boolean);
    const money = moneyOf(deal.usdMicro, deal.billing);
    return (
        <Row
            compact
            title={deal.model}
            sub={
                <>
                    {notes.join(' · ')}
                    <br />
                    {`${whenOf(deal.at, skew)} · ${tr.router.dealTokens(tokensShort(deal.tokens.input), tokensShort(deal.tokens.output), cache ? tokensShort(cache) : '')}`}
                </>
            }
            value={
                <span class="k-face-money">
                    <span class="k-num">{money.main}</span>
                    {money.sub && <span class="k-small">{money.sub}</span>}
                </span>
            }
        />
    );
}

// ─── Where it stood ─────────────────────────────────────────────────────────────────────────

/** A copy button beside a path or a command: a tick for a moment once copied. */
function CopyIcon({ text, name }: { text: string; name: string }) {
    const [done, setDone] = useState(false);
    const copy = () =>
        void navigator.clipboard
            ?.writeText(text)
            .then(() => {
                setDone(true);
                window.setTimeout(() => setDone(false), 1500);
            })
            .catch(() => undefined);
    return (
        <button type="button" class="k-work-copy" aria-label={tr.hub.workCopy(name)} title={done ? tr.router.copied : tr.router.copy} onClick={copy}>
            {done ? <KCheck size={14} /> : <KCopy size={14} />}
        </button>
    );
}

/** A fact: its name, its value, and whether that is a path or a command to copy. */
type Fact = [name: string, value: string, code?: boolean];

function folderFacts(folder: FolderWorkView): Fact[] {
    const t = tr.router;
    const facts: Fact[] = [[t.whereBranch, folder.fetched ? folder.branch : `${folder.branch} · ${t.whereBranchNotYet}`, true]];
    if (folder.base) facts.push([t.whereBase, folder.baseCommit ? `${folder.base} · ${folder.baseCommit.slice(0, 8)}` : folder.base]);
    facts.push(folder.copy ? [t.whereCopy, folder.copy, true] : [t.whereCopy, t.whereCopyGone]);
    if (folder.billing) facts.push([t.wherePays, folder.billing === 'plan' ? t.paysPlan : folder.billing === 'key' ? t.paysKey : folder.billing]);
    if (folder.session) facts.push([t.whereSession, folder.session, true]);
    if (folder.resumeCommand) facts.push([t.whereResume, folder.resumeCommand, true]);
    return facts;
}

function Where({ work, folder }: { work: WorkView; folder: FolderWorkView | null }) {
    const t = tr.router;
    const panel = usePanel();
    const target = work.kind === 'app' ? work.target : undefined;
    const draft = useDraft(target);
    const facts: Fact[] = [
        [t.whereNumber, t.whereNumberValue(work.id)],
        [t.whereGateway, panel.health?.placement?.role === 'station' ? t.whereGatewayStation : t.whereGatewayPc],
    ];
    if (target) {
        facts.push([t.whereDraft, target, true]);
        if (draft.dir) facts.push([t.whereDraftDir, `${draft.dir.replace(/\/$/, '')}/${target}`, true]);
        if (draft.view) facts.push([t.whereOnDesk, draft.view.installed ? t.whereOnDeskYes(draft.view.installed) : t.whereOnDeskNo]);
    }
    if (folder) facts.push(...folderFacts(folder));
    if (work.kind === 'tool') facts.push([t.whereService, work.brief]);
    if (work.kind === 'task') {
        facts.push([t.whereApp, work.brief, true]);
        if (work.target) facts.push([t.whereTask, work.target, true]);
    }
    facts.push([t.whereModel, work.model ? `${work.model.model} · ${work.model.provider}` : t.whereModelNone]);
    const place = placeWord(work.model?.place);
    if (place) facts.push([t.wherePlace, place]);
    return (
        <>
            <dl class="k-work-facts">
                {facts.map(([name, value, code]) => (
                    <div key={name} class={`k-work-fact${code ? ' is-code' : ''}`}>
                        <dt>{name}</dt>
                        <dd>
                            {code ? <code class="k-mono">{value}</code> : value}
                            {code && <CopyIcon text={value} name={name} />}
                        </dd>
                    </div>
                ))}
            </dl>
            {folder?.resumeCommand && <p class="k-small k-work-about">{t.whereResumeHint}</p>}
        </>
    );
}

/** The Workshop's draft of a build and the folder the drafts lie in. */
function useDraft(target: string | undefined): { view: DraftView | null; dir: string | null } {
    const [view, setView] = useState<DraftView | null>(null);
    const [dir, setDir] = useState<string | null>(null);
    useEffect(() => {
        if (!target) return;
        let alive = true;
        api.workshopDraft(target)
            .then((draft) => alive && setView(draft))
            .catch(() => undefined);
        api.workshop()
            .then((workshop) => alive && setDir(workshop.dir))
            .catch(() => undefined);
        return () => {
            alive = false;
        };
    }, [target]);
    return { view, dir };
}
