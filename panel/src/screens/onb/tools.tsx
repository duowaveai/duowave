// The first steps → «Агент» → «Программы с ИИ» (docs/plans/onboarding-simple.md): the programs found on this computer
// (Claude Code, Codex, OpenCode…), each with a switch. On: a task said with its name goes to it («Пусть Claude Code
// поправит вход»), as out of the box. Off: DuoWave gives it nothing (`WorkSystemsSetup.off`, router/who.rs). What goes to
// one by itself, all works or its projects, is set in the settings. Claude Code has DuoWave's plugin under its row:
// both commands are shown first and run after the press (decision 12); without the `claude` program, or when a command
// fails, they stay on screen with «Скопировать».

import { useEffect, useState } from 'preact/hooks';

import { api, problemOf, type HarnessView, type SessionPluginView, type WorkSystemView, type WorkSystemsSetup } from '../../api';
import { BRANDS, type BrandId } from '../../brand-icons';
import { tr } from '../../i18n';
import { KCheck, KPlug } from '../../kit/icons';
import { Button, Note, Row, RowGroup, SkeletonRows, Tile, Toggle } from '../../kit/parts';
import { BrandMark } from '../../ui/brand';
import { Sheet } from '../../ui/sheet';
import { brandOf } from '../connectors';
import { notePick } from './record';
import '../../ui/onb-steps.css';

/** Our own system: it is not a «found tool». */
const OURS = 'duowave';
/** DuoWave's agents (the simple one, «Полный» and «Лёгкий», one linked by its address) come as systems of this plug:
 * they have rows of their own on the step, so they are not found tools either (owner 19.12: «два простых агента»). */
const AGENT_LINK = 'agent-link';

/** A tool found on this computer: not DuoWave and none of its agents, and ready. */
const foundTool = (system: WorkSystemView) => system.id !== OURS && system.plug !== AGENT_LINK && system.ready.ready;
const CLAUDE = 'claude-code';

/** A found program: a system of works, or an agent of a card (Codex, OpenCode) that our own runner starts. */
export type FoundProgram = Pick<WorkSystemView, 'id' | 'title'>;

const markOf = (id: string): string => brandOf(id) ?? id;

/** The programs people know best stand first. */
const FIRST = ['claude', 'codex', 'opencode', 'junie'];
const place = ({ id }: FoundProgram) => (FIRST.includes(markOf(id)) ? FIRST.indexOf(markOf(id)) : FIRST.length);

/** The systems found, and the ready agents that are none of them. */
const programsOf = (systems: WorkSystemView[], harnesses: HarnessView[]): FoundProgram[] => {
    const found: FoundProgram[] = systems.filter(foundTool);
    const agents = harnesses.filter((harness) => !harness.ready.not && !systems.some((system) => system.id === harness.id));
    return [...found, ...agents].sort((a, b) => place(a) - place(b));
};

/** The programs with AI found on this computer (Claude Code, Codex…, not DuoWave itself) and who gets the works. */
export interface FoundTools {
    systems: FoundProgram[];
    setup: WorkSystemsSetup | null;
}

/** The programs found here; null while reading. `reread` after the window changed something. */
export function useFoundTools(): { tools: FoundTools | null; reread: () => void } {
    const [tools, setTools] = useState<FoundTools | null>(null);
    const [round, setRound] = useState(0);
    useEffect(() => {
        const abort = new AbortController();
        const agents = api.harnesses(abort.signal).then((list) => list.harnesses, () => []);
        Promise.all([api.workSystems(abort.signal), api.workSystemsSetup(abort.signal).catch(() => null), agents]).then(
            ([list, setup, harnesses]) => setTools({ systems: programsOf(list.systems, harnesses), setup }),
            () => !abort.signal.aborted && setTools({ systems: [], setup: null }),
        );
        return () => abort.abort();
    }, [round]);
    return { tools, reread: () => setRound((n) => n + 1) };
}

/** Tools whose plugin was installed in this run of the panel: the gateway does not say it. */
const plugged = new Set<string>();

/** A found program's sign: its mark when the panel knows it, else its first letters. */
export function ToolMark({ id, title, size = 20 }: { id: string; title: string; size?: number }) {
    const brand = markOf(id);
    if (brand in BRANDS) return <BrandMark id={brand as BrandId} size={size} />;
    return <span class="os-letters">{title.slice(0, 2)}</span>;
}

/** Claude Code's plugin, under its row: what it gives, the commands before they run, and what to do by hand when they fail. */
function ClaudePlugin() {
    const t = tr.onbComputer.tools;
    const p = tr.onbSteps.programs;
    const [plugin, setPlugin] = useState<SessionPluginView | null>(null);
    const [stage, setStage] = useState<'idle' | 'shown' | 'running' | 'done' | 'byHand'>(plugged.has(CLAUDE) ? 'done' : 'idle');
    const [problem, setProblem] = useState<string | null>(null);
    const [copied, setCopied] = useState(false);
    const show = async () => {
        setProblem(null);
        try {
            setPlugin(await api.sessionPlugin(CLAUDE));
            setStage('shown');
        } catch (error) {
            setProblem(problemOf(error));
        }
    };
    const run = async () => {
        setStage('running');
        setProblem(null);
        try {
            const result = await api.sessionPluginRun(CLAUDE, plugin?.elsewhere ? 'move' : 'install');
            if (result.done) {
                plugged.add(CLAUDE);
                setStage('done');
                notePick({ what: 'tools', picked: 'plugin' });
            } else {
                setProblem(result.output ?? null);
                setStage('byHand');
            }
        } catch (error) {
            setProblem(problemOf(error));
            setStage('byHand');
        }
    };
    // Another DuoWave's plugin goes first: the program knows one at a time.
    const commands = plugin ? [...(plugin.elsewhere ? plugin.remove : []), ...plugin.install].join('\n') : '';
    const copy = (
        <Button
            size="sm"
            kind={stage === 'byHand' ? 'dark' : 'ghost'}
            onClick={() =>
                void navigator.clipboard
                    ?.writeText(commands)
                    .then(() => setCopied(true))
                    .catch(() => undefined)
            }
        >
            {copied ? t.copied : t.copy}
        </Button>
    );
    return (
        <div class="os-plugin">
            {stage === 'done' ? (
                <span class="os-plugin-line">
                    <KCheck size={16} />
                    <span>{p.pluginDone}</span>
                </span>
            ) : stage === 'idle' ? (
                <span class="os-plugin-line">
                    <KPlug size={16} />
                    <span>{p.pluginGives}</span>
                    <Button size="sm" onClick={() => void show()}>
                        {p.pluginAdd}
                    </Button>
                </span>
            ) : (
                <>
                    {plugin?.elsewhere && <Note tone="warn">{t.pluginMoves}</Note>}
                    <span>{stage === 'byHand' ? t.pluginByHand : p.pluginShow}</span>
                    <pre class="os-commands">{commands}</pre>
                    <span class="os-plugin-act">
                        {stage !== 'byHand' && (
                            <>
                                <Button size="sm" kind="dark" busy={stage === 'running'} onClick={() => void run()}>
                                    {stage === 'running' ? t.pluginRunning : t.pluginRun}
                                </Button>
                                <Button size="sm" kind="ghost" disabled={stage === 'running'} onClick={() => setStage('idle')}>
                                    {t.pluginCancel}
                                </Button>
                            </>
                        )}
                        {copy}
                    </span>
                </>
            )}
            {problem && <Note tone="danger">{problem}</Note>}
        </div>
    );
}

export function ToolsWindow({ found, onChanged, onClose }: { found: FoundTools | null; onChanged: () => void; onClose: () => void }) {
    const t = tr.onbSteps.programs;
    const systems = found?.systems ?? null;
    const [setup, setSetup] = useState<WorkSystemsSetup | null>(found?.setup ?? null);
    const [sessions, setSessions] = useState(0);
    const [busy, setBusy] = useState<string | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    useEffect(() => setSetup(found?.setup ?? null), [found]);
    useEffect(() => {
        // Claude Code's sessions DuoWave sees: works of this system it did not start.
        api.works()
            .then((works) => setSessions(works.filter((work) => work.system === CLAUDE && work.outside).length))
            .catch(() => undefined);
    }, []);
    const off = setup?.off ?? [];
    const turn = async (ids: string[], on: boolean) => {
        setBusy(ids.length === 1 ? ids[0] : 'all');
        setProblem(null);
        try {
            for (const id of ids) {
                setSetup(await api.assignWorkSystem(id, on ? 'named' : 'off'));
                notePick({ what: 'tools', picked: `${id}:${on ? 'on' : 'off'}` });
            }
            onChanged();
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(null);
        }
    };
    return (
        <Sheet
            title={t.title}
            about={t.about}
            onClose={onClose}
            footer={
                <Button kind="dark" onClick={onClose}>
                    {tr.onbSteps.ready}
                </Button>
            }
        >
            {!systems ? (
                <SkeletonRows rows={2} icon label={tr.onbComputer.tools.looking} />
            ) : systems.length === 0 ? (
                <p class="k-sub">{t.none}</p>
            ) : (
                <>
                    <div class="os-count">
                        <span>{t.count(systems.length)}</span>
                        {off.some((id) => systems.some((system) => system.id === id)) && (
                            <Button size="sm" kind="ghost" busy={busy === 'all'} onClick={() => void turn(systems.map((system) => system.id).filter((id) => off.includes(id)), true)}>
                                {t.all}
                            </Button>
                        )}
                    </div>
                    <RowGroup>
                        {systems.map((system) => {
                            const on = !off.includes(system.id);
                            return (
                                <div key={system.id}>
                                    <Row
                                        icon={
                                            <Tile>
                                                <ToolMark id={system.id} title={system.title} size={18} />
                                            </Tile>
                                        }
                                        title={system.title}
                                        sub={system.id === CLAUDE && sessions > 0 ? t.sessions(sessions) : t.code}
                                        end={<Toggle checked={on} label={system.title} busy={busy === system.id} onChange={(next) => void turn([system.id], next)} />}
                                    />
                                    {system.id === CLAUDE && on && <ClaudePlugin />}
                                </div>
                            );
                        })}
                    </RowGroup>
                    {problem && <Note tone="danger">{problem}</Note>}
                    <p class="k-sub">{t.foot}</p>
                </>
            )}
        </Sheet>
    );
}
