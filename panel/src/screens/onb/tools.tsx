// One onboarding → «Ещё можно» → «ИИ-инструменты» (docs/plans/simpler-hub.md, decisions 26 and 37; the tools of
// docs/plans/onboarding-computer.md, part H). A window over the onboarding with what DuoWave found on this computer:
// Claude Code, bb, T3 Code. Claude Code shows how many sessions DuoWave sees and installs the plugin by a button:
// DuoWave shows both commands and runs them after the press (decision 12). Without the `claude` program, or when a
// command fails, the commands stay on screen with «Скопировать». A system that starts works gets «Что поручать …?».
// The card shows only when something was found.

import { useEffect, useState } from 'preact/hooks';

import { api, problemOf, type AssignMode, type ClaudePluginView, type WorkSystemView, type WorkSystemsSetup } from '../../api';
import { tr } from '../../i18n';
import { KCode, KMic, KSpeaker } from '../../kit/icons';
import { Button, Note, Row, Section, Segments, SkeletonRows, State, Tile } from '../../kit/parts';
import { BrandMark } from '../../ui/brand';
import { Sheet } from '../../ui/sheet';
import { notePick } from './record';
import '../../ui/onb-more.css';

/** Our own system: it is not a «found tool». */
const OURS = 'duowave';
/** DuoWave's agents (the simple one, «Полный» and «Лёгкий», one linked by its address) come as systems of this plug:
 * they have rows of their own on the step, so they are not found tools either (owner 19.12: «два простых агента»). */
const AGENT_LINK = 'agent-link';

/** A tool found on this computer: not DuoWave and none of its agents, and ready. */
const foundTool = (system: WorkSystemView) => system.id !== OURS && system.plug !== AGENT_LINK && system.ready.ready;
const CLAUDE = 'claude-code';

/** The AI tools found on this computer (Claude Code, Codex…, not DuoWave itself) and how many are connected. */
export interface FoundTools {
    systems: WorkSystemView[];
    setup: WorkSystemsSetup | null;
    /** Given work, or Claude Code's plugin installed here in this window. */
    connected: number;
}

/** The tools found here; null while reading. `reread` after the window changed something. */
export function useFoundTools(): { tools: FoundTools | null; reread: () => void } {
    const [tools, setTools] = useState<FoundTools | null>(null);
    const [round, setRound] = useState(0);
    useEffect(() => {
        const abort = new AbortController();
        Promise.all([api.workSystems(abort.signal), api.workSystemsSetup(abort.signal).catch(() => null)]).then(
            ([list, setup]) => {
                const systems = list.systems.filter(foundTool);
                const connected = systems.filter((system) => modeOf(setup, system.id) !== null || plugged.has(system.id)).length;
                setTools({ systems, setup, connected });
            },
            () => !abort.signal.aborted && setTools({ systems: [], setup: null, connected: 0 }),
        );
        return () => abort.abort();
    }, [round]);
    return { tools, reread: () => setRound((n) => n + 1) };
}

/** Tools whose plugin was installed in this run of the panel: the gateway does not say it. */
const plugged = new Set<string>();

/** A found tool's sign: Claude Code and Codex by their marks (owner, 19.12), the others by their first letters. */
export function ToolMark({ system, size = 20 }: { system: WorkSystemView; size?: number }) {
    if (system.id === CLAUDE) return <BrandMark id="claude" size={size} />;
    if (system.id === 'codex') return <BrandMark id="codex" size={size} />;
    return <>{system.title.slice(0, 2)}</>;
}

/** This tool gets work from DuoWave: given work, or its plugin installed here. */
export function toolConnected(tools: FoundTools | null, id: string): boolean {
    return !!tools && (modeOf(tools.setup, id) !== null || plugged.has(id));
}

function modeOf(setup: WorkSystemsSetup | null, id: string): AssignMode | null {
    if (setup?.default === id) return 'all';
    if (Object.values(setup?.folders ?? {}).includes(id)) return 'places';
    return null;
}

/** Claude Code's plugin: show the commands, run them on a press, leave them with «Скопировать» when that fails. */
/**
 * Claude Code's own card (owner 20.12: «кнопка уехала, карточка не очень по стилю»): its mark on a tile of its colour,
 * the open sessions DuoWave sees as a live mark, «Установить плагин» at the right as the other tools' buttons, and what
 * the plugin gives in two short lines with pictures. The commands open under it after the press.
 */
function ClaudeCard({ system, sessions, onDone }: { system: WorkSystemView; sessions: number; onDone: () => void }) {
    const t = tr.onbComputer.tools;
    const [plugin, setPlugin] = useState<ClaudePluginView | null>(null);
    const [stage, setStage] = useState<'idle' | 'shown' | 'running' | 'done' | 'byHand'>(plugged.has(CLAUDE) ? 'done' : 'idle');
    const [problem, setProblem] = useState<string | null>(null);
    const [copied, setCopied] = useState(false);
    const show = async () => {
        setProblem(null);
        try {
            setPlugin(await api.claudePlugin());
            setStage('shown');
        } catch (error) {
            setProblem(problemOf(error));
        }
    };
    const run = async () => {
        setStage('running');
        setProblem(null);
        try {
            const result = await api.claudePluginRun('install');
            if (result.done) {
                plugged.add(CLAUDE);
                setStage('done');
                notePick({ what: 'tools', picked: 'plugin' });
                onDone();
            } else {
                setProblem(result.output ?? null);
                setStage('byHand');
            }
        } catch (error) {
            setProblem(problemOf(error));
            setStage('byHand');
        }
    };
    const commands = plugin?.install.join('\n') ?? '';
    return (
        <Section group>
            <div class="om-claude">
                <span class="om-claude-mark" aria-hidden="true">
                    <ToolMark system={system} size={22} />
                </span>
                <div class="om-claude-words">
                    <span class="om-claude-title">
                        {system.title}
                        {sessions > 0 && (
                            <span class="om-claude-live">
                                <i aria-hidden="true" />
                                {t.sessionsLive(sessions)}
                            </span>
                        )}
                    </span>
                    <span class="k-sub">{t.found}</span>
                </div>
                <div class="om-claude-end">
                    {stage === 'done' ? (
                        <State tone="ok">{t.connected}</State>
                    ) : (
                        stage === 'idle' && (
                            <Button size="sm" kind="dark" onClick={() => void show()}>
                                {t.plugin}
                            </Button>
                        )
                    )}
                </div>
            </div>
            <div class="om-claude-gives">
                <span>
                    <KMic size={15} />
                    {t.pluginAsks}
                </span>
                <span>
                    <KSpeaker size={15} />
                    {t.pluginTells}
                </span>
            </div>
            {stage === 'done' && <p class="om-claude-note k-sub">{t.pluginDone}</p>}
            {stage !== 'idle' && stage !== 'done' && plugin && (
                <div class="om-tool-more">
                    {plugin.elsewhere && <Note tone="warn">{t.pluginElsewhere(plugin.elsewhere)}</Note>}
                    <span class="k-sub">{stage === 'byHand' ? t.pluginByHand : t.pluginShow}</span>
                    <pre class="om-commands">{commands}</pre>
                    <div class="om-actions">
                        {stage === 'byHand' ? (
                            <Button
                                size="sm"
                                onClick={() =>
                                    void navigator.clipboard
                                        ?.writeText(commands)
                                        .then(() => setCopied(true))
                                        .catch(() => undefined)
                                }
                            >
                                {copied ? t.copied : t.copy}
                            </Button>
                        ) : (
                            <>
                                <Button size="sm" kind="dark" busy={stage === 'running'} onClick={() => void run()}>
                                    {stage === 'running' ? t.pluginRunning : t.pluginRun}
                                </Button>
                                <Button size="sm" kind="ghost" disabled={stage === 'running'} onClick={() => setStage('idle')}>
                                    {t.pluginCancel}
                                </Button>
                            </>
                        )}
                    </div>
                </div>
            )}
            {problem && (
                <div class="om-tool-more">
                    <Note tone="danger">{problem}</Note>
                </div>
            )}
        </Section>
    );
}

/** «Что поручать …?» with three answers. */
function Assign({ system, mode, onSetup }: { system: WorkSystemView; mode: AssignMode | null; onSetup: (setup: WorkSystemsSetup) => void }) {
    const t = tr.onbComputer.tools;
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const choices: AssignMode[] = system.can.places ? ['all', 'places', 'named'] : ['all', 'named'];
    const label = (choice: AssignMode) => (choice === 'all' ? tr.router.assignAll : choice === 'places' ? tr.router.assignPlaces : tr.router.assignNamed);
    const pick = async (choice: AssignMode) => {
        if (busy) return;
        setBusy(true);
        setProblem(null);
        try {
            onSetup(await api.assignWorkSystem(system.id, choice));
            notePick({ what: 'tools', picked: `${system.id}:${choice}` });
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(false);
        }
    };
    return (
        <div class="om-tool-more">
            <span class="k-sub">{t.ask(system.title)}</span>
            <Segments<AssignMode> label={t.ask(system.title)} value={mode ?? 'named'} onChange={(choice) => void pick(choice)} items={choices.map((choice) => ({ id: choice, label: label(choice) }))} />
            {problem && <Note tone="danger">{problem}</Note>}
        </div>
    );
}

export function ToolsWindow({ onChanged, onClose }: { onChanged: () => void; onClose: () => void }) {
    const t = tr.onbComputer.tools;
    const [systems, setSystems] = useState<WorkSystemView[] | null>(null);
    const [setup, setSetup] = useState<WorkSystemsSetup | null>(null);
    const [sessions, setSessions] = useState(0);
    const [open, setOpen] = useState<string[]>([]);
    useEffect(() => {
        const abort = new AbortController();
        Promise.all([api.workSystems(abort.signal), api.workSystemsSetup(abort.signal).catch(() => null)]).then(
            ([list, fresh]) => {
                // Only what was found on this computer, with what only watches (Claude Code in a terminal).
                setSystems(list.systems.filter(foundTool));
                setSetup(fresh);
            },
            () => !abort.signal.aborted && setSystems([]),
        );
        // Claude Code's sessions DuoWave sees: works of this system it did not start.
        api.works()
            .then((works) => setSessions(works.filter((work) => work.system === CLAUDE && work.outside).length))
            .catch(() => undefined);
        return () => abort.abort();
    }, []);
    return (
        <Sheet
            title={tr.onbHub.more.toolsTitle}
            about={t.lead}
            icon={<KCode size={20} />}
            onClose={onClose}
            footer={
                <Button kind="dark" onClick={onClose}>
                    {t.done}
                </Button>
            }
        >
            {!systems ? (
                <SkeletonRows rows={2} icon label={t.looking} />
            ) : (
                systems.map((system) => {
                    const mode = modeOf(setup, system.id);
                    const shown = open.includes(system.id) || mode !== null;
                    if (system.id === CLAUDE) return <ClaudeCard key={system.id} system={system} sessions={sessions} onDone={onChanged} />;
                    return (
                        <Section key={system.id} group>
                            <Row
                                icon={
                                    <Tile>
                                        <ToolMark system={system} size={16} />
                                    </Tile>
                                }
                                title={system.title}
                                sub={t.found}
                                end={
                                    mode !== null ? (
                                        <State tone="ok">{t.connected}</State>
                                    ) : system.can.start && !shown ? (
                                        <Button size="sm" kind="dark" onClick={() => setOpen((all) => [...all, system.id])}>
                                            {t.connect}
                                        </Button>
                                    ) : undefined
                                }
                            />
                            {system.can.start && shown && (
                                <Assign
                                    system={system}
                                    mode={mode}
                                    onSetup={(next) => {
                                        setSetup(next);
                                        onChanged();
                                    }}
                                />
                            )}
                        </Section>
                    );
                })
            )}
            <div class="om-hints">
                <span class="k-sub">{t.hintsLead}</span>
                {t.hints.map((hint) => (
                    <span key={hint} class="om-hint">
                        {hint}
                    </span>
                ))}
            </div>
        </Sheet>
    );
}
