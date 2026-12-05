// Первые шаги компьютера → «Инструменты» (docs/plans/onboarding-computer.md, часть H): что DuoWave нашёл на этом
// компьютере — Claude Code, bb, T3 Code. Claude Code показывает, сколько сессий DuoWave видит, и ставит плагин по кнопке:
// DuoWave показывает обе команды и выполняет их после нажатия (решение 12); нет программы `claude` или команда не прошла —
// команды остаются на экране с «Скопировать». Системе, что начинает работы, — вопрос «Что поручать …?». Ничего не
// нашлось — шаг пропускается сам, а «Сейчас» подскажет про инструменты.

import { useEffect, useState } from 'preact/hooks';

import { api, problemOf, type AssignMode, type ClaudePluginView, type WorkSystemView, type WorkSystemsSetup } from '../../api';
import { tr } from '../../i18n';
import { useOnboarding, useStepNav } from './nav';
import '../../ui/onboarding-canvas.css';
import '../../ui/onb-computer.css';

/** Наша система: она не «найденный инструмент». */
const OURS = 'duowave';
const CLAUDE = 'claude-code';

function modeOf(setup: WorkSystemsSetup | null, id: string): AssignMode | null {
    if (setup?.default === id) return 'all';
    if (Object.values(setup?.folders ?? {}).includes(id)) return 'places';
    return null;
}

/** Плагин Claude Code: показать команды, выполнить по нажатию, при неудаче оставить их с «Скопировать». */
function ClaudePlugin() {
    const t = tr.onbComputer.tools;
    const [plugin, setPlugin] = useState<ClaudePluginView | null>(null);
    const [stage, setStage] = useState<'idle' | 'shown' | 'running' | 'done' | 'byHand'>('idle');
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
            if (result.done) setStage('done');
            else {
                setProblem(result.output ?? null);
                setStage('byHand');
            }
        } catch (error) {
            setProblem(problemOf(error));
            setStage('byHand');
        }
    };
    const commands = plugin?.install.join('\n') ?? '';
    if (stage === 'done') {
        return (
            <p class="small oc-tool-note" role="status">
                {t.pluginDone}
            </p>
        );
    }
    return (
        <div class="oc-plugin">
            {stage === 'idle' && (
                <button type="button" class="dw-btn dw-btn-sm dw-btn-dark" onClick={() => void show()}>
                    {t.plugin}
                </button>
            )}
            {stage !== 'idle' && plugin && (
                <>
                    {plugin.elsewhere && (
                        <span class="small" role="alert">
                            {t.pluginElsewhere(plugin.elsewhere)}
                        </span>
                    )}
                    <span class="small">{stage === 'byHand' ? t.pluginByHand : t.pluginShow}</span>
                    <pre class="oc-commands">{commands}</pre>
                    <div class="oc-plugin-actions">
                        {stage === 'byHand' ? (
                            <button
                                type="button"
                                class="dw-btn dw-btn-sm dw-btn-light"
                                onClick={() =>
                                    void navigator.clipboard
                                        ?.writeText(commands)
                                        .then(() => setCopied(true))
                                        .catch(() => undefined)
                                }
                            >
                                {copied ? t.copied : t.copy}
                            </button>
                        ) : (
                            <>
                                <button type="button" class="dw-btn dw-btn-sm dw-btn-dark" disabled={stage === 'running'} onClick={() => void run()}>
                                    {stage === 'running' ? t.pluginRunning : t.pluginRun}
                                </button>
                                <button type="button" class="btn-ghost" disabled={stage === 'running'} onClick={() => setStage('idle')}>
                                    {t.pluginCancel}
                                </button>
                            </>
                        )}
                    </div>
                </>
            )}
            {problem && (
                <p class="small onb-problem" role="alert">
                    {problem}
                </p>
            )}
        </div>
    );
}

/** «Что поручать …?» с тремя ответами. */
function Assign({ system, mode, onSetup }: { system: WorkSystemView; mode: AssignMode | null; onSetup: (setup: WorkSystemsSetup) => void }) {
    const t = tr.onbComputer.tools;
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const choices: AssignMode[] = system.can.places ? ['all', 'places', 'named'] : ['all', 'named'];
    const label = (choice: AssignMode) => (choice === 'all' ? tr.router.assignAll : choice === 'places' ? tr.router.assignPlaces : tr.router.assignNamed);
    const pick = async (choice: AssignMode) => {
        setBusy(true);
        setProblem(null);
        try {
            onSetup(await api.assignWorkSystem(system.id, choice));
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(false);
        }
    };
    return (
        <div class="oc-assign">
            <span class="small">{t.ask(system.title)}</span>
            <div class="oc-assign-choices" role="radiogroup" aria-label={t.ask(system.title)}>
                {choices.map((choice) => (
                    <button
                        key={choice}
                        type="button"
                        role="radio"
                        aria-checked={(mode ?? 'named') === choice ? 'true' : 'false'}
                        class={`vr-chip${(mode ?? 'named') === choice ? ' on' : ''}`}
                        disabled={busy}
                        onClick={() => void pick(choice)}
                    >
                        {label(choice)}
                    </button>
                ))}
            </div>
            {problem && (
                <p class="small onb-problem" role="alert">
                    {problem}
                </p>
            )}
        </div>
    );
}

export function ToolsStep() {
    const t = tr.onbComputer.tools;
    const onboarding = useOnboarding();
    const [systems, setSystems] = useState<WorkSystemView[] | null>(null);
    const [setup, setSetup] = useState<WorkSystemsSetup | null>(null);
    const [sessions, setSessions] = useState(0);
    const [open, setOpen] = useState<string[]>([]);
    useStepNav({ label: t.done, secondary: { label: t.skip, onClick: () => onboarding.next() } }, []);
    useEffect(() => {
        const abort = new AbortController();
        Promise.all([api.workSystems(abort.signal), api.workSystemsSetup(abort.signal).catch(() => null)])
            .then(([list, fresh]) => {
                // Только найденное на этом компьютере: и то, что лишь смотрит (Claude Code в терминале).
                const found = list.systems.filter((system) => system.id !== OURS && system.ready.ready);
                setSystems(found);
                setSetup(fresh);
                // Ничего не нашлось: шаг пропускается сам.
                if (found.length === 0) onboarding.next();
            })
            .catch(() => {
                if (!abort.signal.aborted) onboarding.next();
            });
        // Сессии Claude Code, что DuoWave видит: работы этой системы, начатые не им.
        api.works()
            .then((works) => setSessions(works.filter((work) => work.system === CLAUDE && work.outside).length))
            .catch(() => undefined);
        return () => abort.abort();
    }, []);
    if (!systems) {
        return (
            <p class="small" role="status">
                {t.looking}
            </p>
        );
    }
    return (
        <div class="onb-split">
            <section class="onb-col oc-col oc-tools">
                <h1 class="h2">{t.title}</h1>
                <p class="lead">{t.lead}</p>
                <ul class="oc-tool-list">
                    {systems.map((system) => {
                        const mode = modeOf(setup, system.id);
                        const shown = open.includes(system.id) || mode !== null;
                        return (
                            <li key={system.id} class="card card-tight oc-tool">
                                <span class="oc-tool-mark" aria-hidden="true">
                                    {system.title.slice(0, 2)}
                                </span>
                                <span class="oc-tool-body">
                                    <b>{system.title}</b>
                                    <span class="small">{system.id === CLAUDE ? t.sessions(sessions) : t.found}</span>
                                    {system.id === CLAUDE ? (
                                        <ClaudePlugin />
                                    ) : system.can.start ? (
                                        shown ? (
                                            <Assign system={system} mode={mode} onSetup={setSetup} />
                                        ) : (
                                            <button type="button" class="dw-btn dw-btn-sm dw-btn-dark oc-tool-btn" onClick={() => setOpen((all) => [...all, system.id])}>
                                                {t.connect}
                                            </button>
                                        )
                                    ) : null}
                                </span>
                                {mode !== null && <span class="vr-side vr-side-here">{t.connected}</span>}
                            </li>
                        );
                    })}
                    <li class="card card-tight oc-tool">
                        <span class="oc-tool-mark" aria-hidden="true">
                            +
                        </span>
                        <span class="oc-tool-body">
                            <b>{t.other}</b>
                            <span class="small">{t.otherSub}</span>
                        </span>
                        <button type="button" class="dw-btn dw-btn-sm dw-btn-light" onClick={() => onboarding.leave('magicplace')}>
                            {t.add}
                        </button>
                    </li>
                </ul>
                <div class="oc-hints">
                    <span class="small">{t.hintsLead}</span>
                    {t.hints.map((hint) => (
                        <span key={hint} class="oc-hint">
                            {hint}
                        </span>
                    ))}
                </div>
                <p class="small oc-note">{t.nothing}</p>
            </section>
        </div>
    );
}
