// «Мастерская» («Плагины» → «Мастерская»; docs/plans/plugins.md, этап 6): плагин или тема пишется в черновике —
// агентом в чате или руками —, проверяется в песочнице шлюза и ставится новой версией рядом с прежней. «Поставить»
// всегда сначала показывает, что изменится (версия, права, хосты, что даёт), и ставится только по «да» администратора:
// агент и голос этого не могут. Плагин можно попробовать на колонке, не ставя насовсем: проба идёт на шлюзе несколько
// минут, потом прежняя версия возвращается сама. Тему — примерить в пульте. Версии на шлюзе и откат — здесь же.
// «Ход работы» показывает, что агент делает с черновиком сейчас и делал раньше — и по просьбе голосом у колонки.
// Поставленный виджет стола встаёт и на стол.

import type { ComponentChildren } from 'preact';
import { useEffect, useMemo, useRef, useState } from 'preact/hooks';

import {
    AgentJob,
    AgentStep,
    BrainView,
    CheckReport,
    DraftView,
    InstallPlan,
    InstallReport,
    JournalLine,
    PackageView,
    PhraseReport,
    RunReport,
    WorkshopAgentModel,
    WorkshopEvent,
    api,
    can,
    problemOf,
    sessionStore,
    workshopChat,
} from '../api';
import { syncPackages } from '../plugins/loader';
import { forgetStationPackages } from '../sdk';
import { POLL_MS, aboutOf, askToStop, doingWords, elapsed, shortText, toolWords, useSecondTick, useSettledVersion } from '../shell/agent-plaque';
import { useLinkedItem, usePanel } from '../shell/context';
import { mayLeave, useLeaveGuard } from '../shell/leave';
import { PanelPlugin, onRegistryChange, registerPlugin, registeredPlugins, unregisterPlugin } from '../shell/registry';
import { currentTheme, setTheme, useTheme } from '../shell/theme';
// Поставили примеренную тему — выбор переходит на неё (слушает перемены мастерской).
import '../shell/theme-apply';
import '../kit/areas/workshop.css';
import { Theme, normalizeTheme } from '../shell/themes';
import { deskActions } from '../shell/widgets';
import { timeAgo } from '../time';
import { KBackIcon, KPlus } from '../kit/icons';
import {
    Badge,
    Button,
    Chip,
    ChipButton,
    Chips,
    ChoiceCard,
    Choices,
    DangerRow,
    Field,
    Input,
    Note,
    PageHead,
    Row,
    RowGroup,
    Section,
    Select,
    StatusDot,
    TextArea,
} from '../kit/parts';
import { Sheet, SkeletonRows, WinSection } from '../ui/sheet';
import { locale, tr } from '../i18n';
import { modelName } from './model-name';
import { VIA } from '../via';
import { RightsLines } from '../ui/rights-lines';
import { ask as confirmAsk } from '../ui/confirm';
import { pushDraft, stationInstall, stationPlan, stationTrial, stationVersion } from './to-station';
import { DraftWidgetPreview, mayRunDraft } from './widget-agent';
import { DraftCardPreview } from '../cards/draft-card';
import { DraftPicker, DraftRows, draftStage } from './workshop-drafts';
import { HistoryCard, HistoryRoomLine } from './history';
import { CodeEditor } from '../ui/code-editor';
import { byMode, device, examplePhrase } from '../words';
import '../kit/areas/windows.css';

const PREVIEW = 'workshop.preview';
const isAdmin = (): boolean => can('plugins.manage') && sessionStore.get()?.role === 'admin';
const TRIAL_MINUTES = [5, 10, 30];

/** Тема пульта как данные манифеста: всё, что normalizeTheme прочтёт обратно. */
function themeData(id: string, title: string, base: Theme) {
    return {
        id,
        title,
        about: tr.workshop.themeAbout(base.title),
        modes: base.modes,
        modeNotes: base.modeNotes,
        defaultMode: base.defaultMode,
        look: 'minimal',
        // A theme made from «Стекло» stays on glass (docs/plans/glass-theme.md, G4).
        ...(base.material ? { material: base.material } : {}),
        layout: base.layout,
        density: base.density,
        font: base.font,
        radius: base.radius,
        palette: base.palette,
    };
}

/** «Научить» из «Пока не умеем»: задание агенту для черновика, который для этого сделали, — ждёт его чата. */
const teaching = new Map<string, string>();

/** Задание «Научить» для чата черновика: одно и один раз. */
function takeTeaching(draft: string): string {
    const task = teaching.get(draft) ?? '';
    teaching.delete(draft);
    return task;
}

/** Черновики и новый черновик. */
function DraftList({ drafts, onOpen, onMade, rows = true }: { drafts: DraftView[]; onOpen: (id: string) => void; onMade: (draft: DraftView) => void; rows?: boolean }) {
    const linked = useLinkedItem('skills', 'workshop');
    const theme = useTheme();
    // «Вид пульта» → «Сделать свою тему»: форма темы сразу, на основе выбранной.
    const base = linked.query.new === 'theme' ? (theme.themes.find((entry) => entry.id === linked.query.base) ?? theme.theme) : null;
    // «Навыки» → «Пока не умеем» → «Научить»: форма навыка сразу, с фразой в имени; задание — агенту.
    const teach = linked.query.new === 'plugin' ? linked.query.teach?.trim() || null : null;
    const [making, setMaking] = useState<'plugin' | 'quiz' | 'theme' | 'openapi' | null>(base ? 'theme' : teach ? 'plugin' : null);
    const [title, setTitle] = useState(base ? tr.workshop.myTheme(base.title) : teach ? tr.workshop.teachTitle(teach) : '');
    const [openapi, setOpenapi] = useState('');
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const make = async () => {
        setBusy(true);
        setError(null);
        try {
            // id выдаёт шлюз — случайный «p-…»: он ничего о черновике не говорит, имя — в названии.
            const body = making === 'openapi' ? { title: title.trim() || undefined, openapi } : { kind: making ?? 'plugin', title: title.trim() };
            let draft = await api.createDraft(body as Parameters<typeof api.createDraft>[0]);
            if (making === 'theme' && base) {
                // Своя тема начинается с выбранной: её палитры обоих режимов, раскладка, плотность и скругления.
                const manifest = JSON.parse((await api.readDraftFile(draft.id, 'manifest.json')).content);
                manifest.contributes = { ...(manifest.contributes ?? {}), themes: [themeData(draft.id, title.trim() || draft.id, base)] };
                draft = await api.writeDraftFile(draft.id, 'manifest.json', `${JSON.stringify(manifest, null, 2)}\n`);
            }
            if (teach && making === 'plugin')
                teaching.set(
                    draft.id,
                    byMode(tr.workshop.teachTaskSpeaker, tr.workshop.teachTaskVoice)(teach),
                );
            onMade(draft);
            setMaking(null);
            setTitle('');
            setOpenapi('');
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    const faceWord = (draft: DraftView): string => {
        if (draft.kind === 'theme' || draft.meta.kind === 'theme') return tr.drafts.faceTheme;
        if (draft.meta.kind === 'game') return tr.drafts.faceGame;
        if (draft.meta.kind === 'skill') return tr.drafts.faceSkill;
        if (draft.meta.kind === 'widget') return tr.drafts.faceWidget;
        return tr.workshop.kindPlugin;
    };
    // The list of drafts with the kit (docs/plans/one-interface.md, stage 9): the page's title and line, framed rows that
    // open a draft, the new draft's buttons under them; the form of a new draft in a frame of its own.
    return (
        <>
            <PageHead title={tr.workshop.title} lead={tr.workshop.draftsAbout} />
            <Section title={rows ? tr.workshop.drafts : tr.workshop.ideNew} aside={rows && drafts.length > 0 ? String(drafts.length) : undefined}>
                {!rows ? null : drafts.length === 0 ? (
                    <p class="k-sub">{tr.workshop.draftsEmpty}</p>
                ) : (
                    <RowGroup>
                        {drafts.map((draft) => {
                            // What was asked and where the draft is now (owner 19.12): the words, not the id.
                            const stage = draftStage(draft);
                            const version = [draft.version && tr.workshop.draftVersion(draft.version), draft.installed ? tr.workshop.installedVersion(draft.installed) : tr.workshop.notInstalledShort]
                                .filter(Boolean)
                                .join(' · ');
                            return (
                                <Row
                                    key={draft.id}
                                    title={
                                        <span class="k-win-x-item-title">
                                            {draft.title ?? draft.id}
                                            <Chip>{faceWord(draft)}</Chip>
                                            {draft.trial && <span class="k-chip k-win-x-chip-agent">{tr.workshop.pillTrial}</span>}
                                            {draft.problems.length > 0 && <span class="k-chip k-win-x-chip-danger">{tr.workshop.manifestBroken}</span>}
                                        </span>
                                    }
                                    sub={draft.meta.asked ? <span class="k-workshop-asked" title={version}>{draft.meta.asked}</span> : version}
                                    value={
                                        <span class={`k-workshop-stage is-${stage.tone}`}>
                                            <i aria-hidden="true" />
                                            {stage.word}
                                        </span>
                                    }
                                    onClick={() => onOpen(draft.id)}
                                />
                            );
                        })}
                    </RowGroup>
                )}
                {making ? (
                    <div class="k-group">
                        <form
                            class="k-win-x-stack"
                            onSubmit={(e) => {
                                e.preventDefault();
                                if (!busy && (making === 'openapi' ? openapi.trim() : title.trim())) void make();
                            }}
                        >
                            <h3 class="k-h3">
                                {making === 'theme'
                                    ? base
                                        ? tr.workshop.newThemeBased(base.title)
                                        : tr.workshop.newTheme
                                    : making === 'openapi'
                                      ? tr.workshop.fromApiTitle
                                      : making === 'quiz'
                                        ? tr.workshop.quizTitle
                                        : tr.workshop.newPlugin}
                            </h3>
                            <Field label={tr.workshop.nameLabel}>
                                {(id) => <Input id={id} value={title} onInput={(e) => setTitle((e.target as HTMLInputElement).value)} />}
                            </Field>
                            {making === 'openapi' && (
                                <Field label={tr.workshop.openapiLabel}>
                                    {(id) => <TextArea id={id} class="k-win-x-mono" rows={8} spellcheck={false} value={openapi} onInput={(e) => setOpenapi((e.target as HTMLTextAreaElement).value)} />}
                                </Field>
                            )}
                            <div class="k-win-x-actions">
                                <Button type="submit" kind="dark" busy={busy} disabled={making === 'openapi' ? !openapi.trim() : !title.trim()}>
                                    {tr.workshop.create}
                                </Button>
                                <Button disabled={busy} onClick={() => (setMaking(null), base && linked.close())}>
                                    {tr.workshop.cancel}
                                </Button>
                            </div>
                        </form>
                    </div>
                ) : (
                    <div class="k-win-x-actions">
                        <Button size="sm" kind="dark" icon={<KPlus size={16} />} onClick={() => setMaking('plugin')}>
                            {tr.workshop.newPlugin}
                        </Button>
                        <Button size="sm" onClick={() => setMaking('quiz')}>{tr.workshop.quizButton}</Button>
                        <Button size="sm" onClick={() => setMaking('theme')}>{tr.workshop.newThemeButton}</Button>
                        <Button size="sm" onClick={() => setMaking('openapi')}>{tr.workshop.fromApiButton}</Button>
                    </div>
                )}
                {error && (
                    <Note tone="danger">
                        <span role="alert">{error}</span>
                    </Note>
                )}
            </Section>
        </>
    );
}

/** Итог проверки словами: строки с точкой, ошибки красным, советы серым. */
function CheckLines({ report }: { report: CheckReport }) {
    return (
        <div class="k-win-x-lines" role="status">
            <p class={`k-win-x-line ${report.ok ? 'is-text' : 'is-error'}`}>
                <StatusDot tone={report.ok ? 'ok' : 'danger'} />
                {report.ok ? tr.workshop.checkOk(report.ms, report.exports.join(', ')) : tr.workshop.checkFailed}
            </p>
            {report.manifest.map((problem) => (
                <p key={problem} class="k-win-x-line is-error">
                    {tr.workshop.manifestProblem(problem)}
                </p>
            ))}
            {report.code && <p class="k-win-x-line is-error">{tr.workshop.codeProblem(report.code)}</p>}
            {report.missing.length > 0 && <p class="k-win-x-line is-error">{tr.workshop.missingFunctions(report.missing.join(', '))}</p>}
            {report.warnings.map((warning) => (
                <p key={warning} class="k-win-x-line is-text">
                    <StatusDot tone="warn" />
                    {warning}
                </p>
            ))}
            {(report.languages ?? []).map((hint) => (
                <p key={hint} class="k-win-x-line">
                    {hint}
                </p>
            ))}
        </div>
    );
}

/** Строки журнала плагина: уровень моноширинным, ошибки красным, предупреждения с янтарной точкой. */
function LogLines({ lines }: { lines: JournalLine[] }) {
    if (lines.length === 0) return null;
    return (
        <ol class="k-group k-win-x-log">
            {lines.map((line, index) => (
                <li key={index}>
                    <span class={`k-win-x-log-t${line.level === 'error' ? ' is-error' : line.level === 'warn' ? ' is-warn' : ''}`}>{line.message}</span>
                    <span class="k-win-x-log-s k-mono">{line.level}</span>
                </li>
            ))}
        </ol>
    );
}

/** Права словами, с пометкой, что новое: новые — янтарём (их одобряют), ушедшие — зачёркнуты. */
/**
 * «Поставить версию X?» / «Проба на колонке»: что изменится — версия, права и хосты (новые выделены), что даёт, бюджет,
 * — и одно «да» администратора. Первая установка и новые права одобряются здесь же.
 */
function InstallSheet({
    plan,
    trial,
    busy,
    onInstall,
    onTrial,
    onClose,
}: {
    plan: InstallPlan;
    /** Открыто кнопкой пробы: главное действие — проба. */
    trial: boolean;
    busy: string | null;
    onInstall: () => void;
    onTrial: (minutes: number) => void;
    onClose: () => void;
}) {
    const [minutes, setMinutes] = useState(10);
    const plugin = plan.kind === 'plugin';
    const asks = plan.first || plan.added.length > 0 || plan.hostsAdded.length > 0;
    const title = trial ? tr.workshop.trialTitle(plan.to) : plan.first ? tr.workshop.installFirstTitle(plan.title, plan.to) : tr.workshop.installTitle(plan.to);
    const about = plan.first ? (plugin ? tr.workshop.aboutFirstPlugin : tr.workshop.aboutFirstTheme) : tr.workshop.aboutFromTo(plan.from ?? '', plan.to);
    // Внизу: «Отмена», второе действие (насовсем или проба) и главное справа, тёмное.
    const buttons = (
        <>
            <span class="k-win-grow" />
            <Button disabled={!!busy} onClick={onClose}>
                {tr.workshop.cancel}
            </Button>
            {trial ? (
                <>
                    <Button disabled={!!busy && busy !== 'install'} busy={busy === 'install'} onClick={onInstall}>
                        {tr.workshop.installForever(plan.to)}
                    </Button>
                    <Button kind="dark" disabled={!!busy && busy !== 'trial'} busy={busy === 'trial'} onClick={() => onTrial(minutes)}>
                        {asks ? tr.workshop.approveTrial(minutes) : tr.workshop.tryMinutes(minutes)}
                    </Button>
                </>
            ) : (
                <>
                    {plugin && (
                        <Button disabled={!!busy && busy !== 'trial'} busy={busy === 'trial'} onClick={() => onTrial(minutes)}>
                            {tr.workshop.trialMinutes(minutes)}
                        </Button>
                    )}
                    <Button kind="dark" disabled={!!busy && busy !== 'install'} busy={busy === 'install'} onClick={onInstall}>
                        {asks ? tr.workshop.approveInstall(plan.to) : tr.workshop.installTo(plan.to)}
                    </Button>
                </>
            )}
        </>
    );
    const phrases = plan.phrases.slice(0, 6);
    return (
        <Sheet title={title} about={about} onClose={onClose} footer={buttons}>
            {trial && (
                <p class="k-lead">
                    {plan.from
                        ? tr.workshop.trialBodyFrom(plan.from, byMode(tr.workshop.speakAsUsualSpeaker, tr.workshop.speakAsUsual))
                        : tr.workshop.trialBodyNew(byMode(tr.workshop.speakAsUsualSpeaker, tr.workshop.speakAsUsual))}
                </p>
            )}
            <RightsLines plan={plan} />
            {(plan.phrases.length > 0 || plan.tools.length > 0) && (
                <WinSection title={tr.workshop.gives} group>
                    {plan.phrases.length > 0 && (
                        <div class="k-win-x-stack">
                            <span class="k-row-t">{tr.plugins.sayTitle}</span>
                            <Chips>
                                {phrases.map((phrase) => (
                                    <Chip key={phrase} tone="outline">
                                        {phrase}
                                    </Chip>
                                ))}
                                {plan.phrases.length > 6 && <Chip>{tr.plugins.phrasesMore(plan.phrases.length - 6)}</Chip>}
                            </Chips>
                        </div>
                    )}
                    {plan.tools.length > 0 && (
                        <div class="k-win-x-stack">
                            <span class="k-row-t">{tr.plugins.toolsTitle}</span>
                            <Chips>
                                {plan.tools.map((tool) => (
                                    <span key={tool} class="k-win-x-code">
                                        {tool}
                                    </span>
                                ))}
                            </Chips>
                        </div>
                    )}
                </WinSection>
            )}
            {plugin && (
                <WinSection title={!trial ? tr.workshop.orTryFirst : undefined}>
                    <Chips label={tr.workshop.trialLengthLabel}>
                        <span class="k-sub">{byMode(tr.workshop.trialColonSpeaker, tr.workshop.trialColonVoice)}</span>
                        {TRIAL_MINUTES.map((value) => (
                            <ChipButton key={value} selected={minutes === value} onClick={() => setMinutes(value)}>
                                {tr.workshop.minShort(value)}
                            </ChipButton>
                        ))}
                    </Chips>
                </WinSection>
            )}
            {!trial && plan.from && (
                <p class="k-sub">
                    {tr.workshop.previousStays(plan.from, plan.keptVersions)}
                    {plugin && !plan.enabled ? tr.workshop.pluginDisabledNote : ''}
                </p>
            )}
            {plugin && <p class="k-sub">{tr.workshop.budget(plan.budget.memoryMb, plan.budget.storageMb)}</p>}
        </Sheet>
    );
}

/** Сколько осталось до `until`, словами. */
function left(until: string, now: number): string {
    const minutes = Math.max(0, Math.ceil((Date.parse(until) - now) / 60000));
    return minutes <= 1 ? tr.workshop.lessThanMinute : tr.workshop.minShort(minutes);
}

/** Плашка пробы: какая версия работает, сколько осталось, «оставить» или «вернуть сейчас». */
function TrialBanner({ draft, busy, onEnd }: { draft: DraftView; busy: string | null; onEnd: (keep: boolean) => void }) {
    const trial = draft.trial!;
    const [now, setNow] = useState(Date.now());
    useEffect(() => {
        const timer = window.setInterval(() => setNow(Date.now()), 15000);
        return () => window.clearInterval(timer);
    }, []);
    // The kit's banner over a place, with the actions in a row that wraps: on a phone two buttons do not fit one line
    // (the kit's `Banner` keeps its actions on one line).
    return (
        <section class="k-banner" role="status">
            <div class="k-row-main">
                <span class="k-row-t">{byMode(tr.workshop.trialBannerSpeaker, tr.workshop.trialBanner)}</span>
                <span class="k-row-s">{tr.workshop.trialRunning(trial.version, trial.previous ?? undefined, left(trial.until, now))}</span>
            </div>
            <div class="k-win-x-actions">
                <Button kind="dark" busy={busy === 'keep'} disabled={!!busy && busy !== 'keep'} onClick={() => onEnd(true)}>
                    {tr.workshop.keepVersion}
                </Button>
                <Button busy={busy === 'end'} disabled={!!busy && busy !== 'end'} onClick={() => onEnd(false)}>
                    {trial.previous ? tr.workshop.returnNow(trial.previous) : tr.workshop.removeNow}
                </Button>
            </div>
        </section>
    );
}

/** Версии на шлюзе: какая работает, какие прежние, откат к прошлой. */
function VersionsCard({ entry, busy, trial, onRollback }: { entry: PackageView; busy: string | null; trial: boolean; onRollback: () => void }) {
    const ready = entry.versions.filter((version) => version.problems.length === 0);
    const canRollback = (entry.removable ?? true) && ready.length > 1 && !trial;
    return (
        <Section title={tr.workshop.versionsTitle} aside={String(entry.versions.length)}>
            <RowGroup>
                {entry.versions.map((version, index) => (
                    <Row
                        key={version.version}
                        compact
                        title={<span class="k-mono">{version.version}</span>}
                        sub={version.problems.length > 0 ? <span class="k-win-x-line is-error">{version.problems.join(', ')}</span> : undefined}
                        end={
                            version.version === entry.version ? (
                                <Chip tone={entry.enabled ? 'ok' : undefined}>{entry.enabled ? tr.workshop.versionWorking : tr.workshop.versionChosenDisabled}</Chip>
                            ) : index === 0 ? (
                                <Chip>{tr.workshop.versionNewest}</Chip>
                            ) : undefined
                        }
                    />
                ))}
            </RowGroup>
            {canRollback && (
                <div>
                    <Button busy={busy === 'rollback'} disabled={!!busy && busy !== 'rollback'} onClick={onRollback}>
                        {tr.workshop.rollbackTo(ready[1].version)}
                    </Button>
                </div>
            )}
            {trial && <p class="k-sub">{tr.workshop.rollbackDuringTrial}</p>}
            {!trial && ready.length <= 1 && <p class="k-sub">{tr.workshop.nothingToRollback}</p>}
        </Section>
    );
}

type ManifestTool = { name: string; handler?: string; description?: string; input?: { properties?: Record<string, { type?: string }> } };

/** Что из манифеста нужно песочнице: шаблоны фраз и инструменты с их входом. */
function readManifest(text: string): { phrases: string[]; tools: ManifestTool[] } {
    try {
        const manifest = JSON.parse(text);
        const intents: Array<{ phrases?: unknown[] }> = Array.isArray(manifest?.contributes?.intents) ? manifest.contributes.intents : [];
        const phrases = intents.flatMap((intent) => (Array.isArray(intent.phrases) ? intent.phrases.filter((phrase): phrase is string => typeof phrase === 'string') : []));
        const tools: ManifestTool[] = Array.isArray(manifest?.contributes?.tools) ? manifest.contributes.tools.filter((tool: ManifestTool) => typeof tool?.name === 'string') : [];
        return { phrases, tools };
    } catch {
        return { phrases: [], tools: [] };
    }
}

/** Фраза для прогона из шаблона: слот — его же именем («скажи привет {name}» → «скажи привет name»). */
const sample = (template: string): string => template.replace(/\{([^}]+)\}/g, '$1');

/** Пример входа по схеме инструмента: строка — "", число — 0, да/нет — false. */
function sampleInput(tool?: ManifestTool): string {
    const properties = tool?.input?.properties ?? {};
    const value = Object.fromEntries(Object.entries(properties).map(([key, spec]) => [key, spec?.type === 'number' || spec?.type === 'integer' ? 0 : spec?.type === 'boolean' ? false : '']));
    return JSON.stringify(value, null, 2);
}

/** Ответ на фразу словами: кто ответит и что колонка скажет или включит. */
function PhraseLines({ report }: { report: PhraseReport }) {
    return (
        <div class="k-win-x-lines" role="status">
            <p class="k-win-x-line is-text">
                <StatusDot tone={report.matched && !report.error ? 'ok' : 'off'} />
                {report.matched ? tr.workshop.matchedLine(report.matched, report.handler ?? '') : tr.workshop.notHeardLine(report.normalized)}
            </p>
            {report.speech && <p class="k-win-x-line">{tr.workshop.deviceSays(device('nom', true), report.speech)}</p>}
            {report.play.map((item) => (
                <p key={item.url} class="k-win-x-line">
                    {tr.workshop.willPlay(item.title, item.url, item.format)}
                </p>
            ))}
            {report.letGo && report.matched && <p class="k-win-x-line">{tr.workshop.letGo}</p>}
            {report.error && <p class="k-win-x-line is-error">{report.error}</p>}
            {report.warnings.map((warning) => (
                <p key={warning} class="k-win-x-line is-text">
                    <StatusDot tone="warn" />
                    {warning}
                </p>
            ))}
            <LogLines lines={report.log} />
        </div>
    );
}

/** Таймер хода из ответа плагина: `continue.timeout` — `{seconds, handler}` или готовое `{seconds, say}`. */
type TurnTimeout = { seconds: number; handler?: string; say?: string };

function timeoutOf(answer: unknown): TurnTimeout | null {
    const next = answer && typeof answer === 'object' ? (answer as { continue?: unknown }).continue : undefined;
    const timeout = next && typeof next === 'object' ? (next as { timeout?: TurnTimeout }).timeout : undefined;
    return timeout && typeof timeout.seconds === 'number' ? timeout : null;
}

function sayOf(answer: unknown): string | null {
    if (typeof answer === 'string') return answer.trim() || null;
    const say = answer && typeof answer === 'object' ? (answer as { say?: unknown }).say : undefined;
    return typeof say === 'string' && say.trim() ? say.trim() : null;
}

/** Ритм из `contributes.schedules` черновика: что песочница показывает и запускает. */
type DraftRhythm = { id: string; title?: string; at?: string; every?: string; days?: unknown; handler?: string; say?: string };

function rhythmsOf(manifest: string): DraftRhythm[] {
    try {
        const schedules = (JSON.parse(manifest) as { contributes?: { schedules?: unknown } }).contributes?.schedules;
        return Array.isArray(schedules) ? schedules.filter((rhythm): rhythm is DraftRhythm => !!rhythm && typeof rhythm === 'object' && typeof (rhythm as DraftRhythm).id === 'string') : [];
    } catch {
        return [];
    }
}

/** «Время вышло» в песочнице: сколько тишин подряд и что сказал плагин; третья кончает разговор, как в шлюзе. */
type Silences = { timeout: TurnTimeout; missed: number; lines: string[]; done: boolean };

/** Песочница: фразы из манифеста кнопками и все разом, своя фраза, функция с входом по схеме инструмента. */
function Sandbox({ id, manifest, exports }: { id: string; manifest: string; exports: string[] }) {
    const { phrases, tools } = useMemo(() => readManifest(manifest), [manifest]);
    const rhythms = useMemo(() => rhythmsOf(manifest), [manifest]);
    const functions = useMemo(() => [...new Set([...exports, ...tools.map((tool) => tool.handler ?? tool.name)])], [exports, tools]);
    const [busy, setBusy] = useState<string | null>(null);
    const [phraseText, setPhraseText] = useState('');
    const [phrase, setPhrase] = useState<PhraseReport | null>(null);
    const [all, setAll] = useState<Array<{ text: string; report?: PhraseReport; error?: string }> | null>(null);
    const [fn, setFn] = useState('');
    const [input, setInput] = useState('{}');
    const [run, setRun] = useState<RunReport | null>(null);
    const [silences, setSilences] = useState<Silences | null>(null);
    const [error, setError] = useState<string | null>(null);
    useEffect(() => {
        setPhrase(null);
        setAll(null);
        setRun(null);
        setSilences(null);
    }, [id]);
    useEffect(() => {
        if (!fn && functions.length) pick(functions[0]);
    }, [functions.join(',')]);
    const pick = (name: string) => {
        setFn(name);
        setInput(sampleInput(tools.find((tool) => (tool.handler ?? tool.name) === name || tool.name === name)));
    };
    const act = async (what: string, action: () => Promise<void>) => {
        setBusy(what);
        setError(null);
        try {
            await action();
        } catch (e) {
            setError(e instanceof SyntaxError ? tr.workshop.notJson : problemOf(e));
        } finally {
            setBusy(null);
        }
    };
    const tryPhrase = (text: string) =>
        act('phrase', async () => {
            setPhraseText(text);
            const report = await api.tryDraftPhrase(id, text);
            setPhrase(report);
            const timeout = timeoutOf(report.answer);
            setSilences(timeout ? { timeout, missed: 0, lines: [], done: false } : null);
        });
    // Человек молчит: как в шлюзе — функция таймера с {timeout: {seconds, missed}}, готовая фраза кончает разговор,
    // третья тишина подряд кончает его без плагина.
    const silence = () =>
        act('silence', async () => {
            if (!silences) return;
            const { timeout, missed, lines } = silences;
            if (missed >= 2) {
                setSilences({ ...silences, lines: [...lines, tr.workshop.thirdSilence], done: true });
                return;
            }
            if (!timeout.handler) {
                setSilences({ ...silences, lines: [...lines, tr.workshop.timeoutEnds(device(), timeout.say ?? '')], done: true });
                return;
            }
            const report = await api.runDraft(id, timeout.handler, {
                timeout: { seconds: timeout.seconds, missed: missed + 1 },
                request: { text: '', device: 'sandbox', timezone: 'Europe/Moscow', capability: 'plugins' },
            });
            const next = report.ok ? timeoutOf(report.result) : null;
            const said = report.ok ? sayOf(report.result) : null;
            const line = report.ok
                ? tr.workshop.silenceOk(missed + 1, timeout.handler, said ? tr.workshop.silenceWords(said) : tr.workshop.silenceNoWords, next ? tr.workshop.silenceNewTimer(next.seconds) : tr.workshop.silenceEnds)
                : tr.workshop.silenceError(missed + 1, timeout.handler, report.error ?? tr.workshop.noAnswer);
            setSilences({ timeout: next ?? timeout, missed: missed + 1, lines: [...lines, line], done: !next });
        });
    const tryAll = () =>
        act('all', async () => {
            const results: Array<{ text: string; report?: PhraseReport; error?: string }> = [];
            for (const template of phrases) {
                const text = sample(template);
                try {
                    results.push({ text, report: await api.tryDraftPhrase(id, text) });
                } catch (e) {
                    results.push({ text, error: problemOf(e) });
                }
                setAll([...results]);
            }
        });
    // The sandbox with the kit (docs/plans/one-interface.md, stage 9): blocks of a section divided by thin lines, phrases as
    // buttons, fields with the dark ring on focus, answers as grey lines with a dot.
    return (
        <Section title={tr.workshop.sandbox} aside={byMode(tr.workshop.sandboxMetaSpeaker, tr.workshop.sandboxMetaVoice)}>
            <div class="k-group">
                <div class="k-win-x-stack">
                    <div class="k-win-x-block">
                        <h3 class="k-h3">{tr.workshop.phraseHeading}</h3>
                        {phrases.length > 0 && (
                            <div class="k-win-x-actions">
                                {phrases.map((template) => (
                                    <Button key={template} size="sm" disabled={!!busy} onClick={() => void tryPhrase(sample(template))}>
                                        {template}
                                    </Button>
                                ))}
                                {phrases.length > 1 && (
                                    <Button size="sm" kind="outline" busy={busy === 'all'} disabled={!!busy && busy !== 'all'} onClick={() => void tryAll()}>
                                        {tr.workshop.runAll}
                                    </Button>
                                )}
                            </div>
                        )}
                        <form
                            class="k-win-x-form"
                            onSubmit={(e) => {
                                e.preventDefault();
                                if (phraseText.trim() && !busy) void tryPhrase(phraseText);
                            }}
                        >
                            <Input
                                class="k-win-x-grow"
                                placeholder={tr.workshop.ownPhrase(examplePhrase())}
                                aria-label={tr.workshop.phraseLabel}
                                value={phraseText}
                                onInput={(e) => setPhraseText((e.target as HTMLInputElement).value)}
                            />
                            <Button type="submit" busy={busy === 'phrase'} disabled={(!!busy && busy !== 'phrase') || !phraseText.trim()}>
                                {tr.workshop.runPhrase}
                            </Button>
                        </form>
                        {phrase && <PhraseLines report={phrase} />}
                        {silences && (
                            <div class="k-win-x-lines">
                                <p class="k-win-x-line is-text">{tr.workshop.timerLine(silences.timeout.seconds, silences.timeout.handler ?? tr.workshop.readyPhrase(silences.timeout.say ?? ''))}</p>
                                {silences.lines.map((line) => (
                                    <p key={line} class="k-win-x-line">
                                        {line}
                                    </p>
                                ))}
                                {!silences.done && (
                                    <div>
                                        <Button busy={busy === 'silence'} disabled={!!busy && busy !== 'silence'} onClick={() => void silence()}>
                                            {tr.workshop.stayQuiet(silences.timeout.seconds)}
                                        </Button>
                                    </div>
                                )}
                            </div>
                        )}
                        {all && (
                            <ol class="k-win-x-results">
                                {all.map((row) => {
                                    const fine = !!row.report?.matched && !row.report.error;
                                    return (
                                        <li key={row.text}>
                                            <StatusDot tone={fine ? 'ok' : 'danger'} />
                                            <span class="k-row-main">
                                                <span class="k-win-x-log-t">«{row.text}»</span>
                                                <span class={`k-win-x-log-s${fine ? '' : ' is-error'}`}>
                                                    {row.error ??
                                                        (row.report?.error
                                                            ? row.report.error
                                                            : row.report?.matched
                                                              ? [row.report.handler && `→ ${row.report.handler}`, row.report.speech && tr.workshop.resultSays(row.report.speech), row.report.play[0] && tr.workshop.resultPlays(row.report.play[0].title)].filter(Boolean).join(' · ') || tr.workshop.resultNoWords
                                                              : tr.workshop.resultNotHeard)}
                                                </span>
                                            </span>
                                        </li>
                                    );
                                })}
                            </ol>
                        )}
                    </div>

                    {rhythms.length > 0 && (
                        <div class="k-win-x-block">
                            <h3 class="k-h3">{tr.workshop.scheduleHeading}</h3>
                            {rhythms.map((rhythm) => (
                                <div key={rhythm.id} class="k-win-x-form">
                                    <p class="k-win-x-line is-text k-win-x-grow">
                                        {rhythm.title ?? rhythm.id} · {rhythm.at ? tr.workshop.atTime(rhythm.at) : tr.workshop.everyInterval(rhythm.every ?? '?')}
                                        {rhythm.say ? tr.workshop.saysReady(rhythm.say) : rhythm.handler ? ` → ${rhythm.handler}` : ''}
                                    </p>
                                    {rhythm.handler && (
                                        <Button
                                            busy={busy === `rhythm:${rhythm.id}`}
                                            disabled={!!busy && busy !== `rhythm:${rhythm.id}`}
                                            onClick={() =>
                                                void act(`rhythm:${rhythm.id}`, async () =>
                                                    setRun(await api.runDraft(id, rhythm.handler!, { schedule: { id: rhythm.id, title: rhythm.title ?? rhythm.id, due: Date.now(), late: 0 }, data: null })),
                                                )
                                            }
                                        >
                                            {tr.workshop.launch}
                                        </Button>
                                    )}
                                </div>
                            ))}
                        </div>
                    )}

                    <div class="k-win-x-block">
                        <h3 class="k-h3">{tr.workshop.functionHeading}</h3>
                        <div class="k-win-x-form">
                            {functions.length > 0 ? (
                                <Select class="k-win-x-grow" aria-label={tr.workshop.functionLabel} value={fn} onChange={(e) => pick((e.target as HTMLSelectElement).value)}>
                                    {functions.map((name) => (
                                        <option key={name} value={name}>
                                            {name}
                                        </option>
                                    ))}
                                </Select>
                            ) : (
                                <Input class="k-win-x-grow" placeholder={tr.workshop.functionPlaceholder} aria-label={tr.workshop.functionLabel} value={fn} onInput={(e) => setFn((e.target as HTMLInputElement).value)} />
                            )}
                            <Button
                                busy={busy === 'run'}
                                disabled={(!!busy && busy !== 'run') || !fn.trim()}
                                onClick={() => void act('run', async () => setRun(await api.runDraft(id, fn.trim(), JSON.parse(input || '{}'))))}
                            >
                                {tr.workshop.launch}
                            </Button>
                        </div>
                        <Field label={tr.workshop.inputJson}>
                            {(field) => (
                                <TextArea
                                    id={field}
                                    class="k-win-x-mono"
                                    rows={Math.min(10, Math.max(3, input.split('\n').length))}
                                    spellcheck={false}
                                    value={input}
                                    onInput={(e) => setInput((e.target as HTMLTextAreaElement).value)}
                                />
                            )}
                        </Field>
                        {run && (
                            <div class="k-win-x-lines" role="status">
                                <p class={`k-win-x-line ${run.ok ? 'is-text' : 'is-error'}`}>
                                    <StatusDot tone={run.ok ? 'ok' : 'danger'} />
                                    {run.ok ? tr.workshop.answeredIn(run.ms) : tr.workshop.errorLine(run.error ?? '')}
                                </p>
                                {run.ok && <pre class="k-win-x-out">{JSON.stringify(run.result, null, 2)}</pre>}
                                {run.said.map((said) => (
                                    <p key={said} class="k-win-x-line">
                                        {tr.workshop.wouldSay(said)}
                                    </p>
                                ))}
                                <LogLines lines={run.log} />
                            </div>
                        )}
                    </div>
                </div>
            </div>
            {error && (
                <Note tone="danger">
                    <span role="alert">{error}</span>
                </Note>
            )}
        </Section>
    );
}

/** Модель агента: «как в «Мозге»» (умный профиль) или своя — провайдер и модель из «Мозга». */
function AgentModelSheet({ current, onSaved, onClose }: { current: WorkshopAgentModel; onSaved: (view: WorkshopAgentModel) => void; onClose: () => void }) {
    const [brain, setBrain] = useState<BrainView | null>(null);
    const [own, setOwn] = useState(!!current.choice);
    const [provider, setProvider] = useState(current.choice?.provider ?? '');
    const [model, setModel] = useState(current.choice?.model ?? '');
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    useEffect(() => {
        api.brain()
            .then((view) => {
                setBrain(view);
                if (!provider && view.providers[0]) {
                    setProvider(view.providers[0].id);
                    setModel(view.providers[0].models[0] ?? '');
                }
            })
            .catch((e) => setError(problemOf(e)));
    }, []);
    const chosen = brain?.providers.find((entry) => entry.id === provider);
    const save = async () => {
        setBusy(true);
        setError(null);
        try {
            onSaved(await api.setWorkshopAgent(own ? { provider, model: model.trim() } : null));
            onClose();
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    const smart = current.smart;
    const buttons = (
        <>
            <span class="k-win-grow" />
            <Button disabled={busy} onClick={onClose}>
                {tr.workshop.cancel}
            </Button>
            <Button kind="dark" disabled={own && (!provider || !model.trim())} busy={busy} onClick={() => void save()}>
                {tr.workshop.save}
            </Button>
        </>
    );
    const ownLocked = !brain?.providers.length;
    return (
        <Sheet title={tr.workshop.modelSheetTitle} about={tr.workshop.modelSheetAbout} onClose={onClose} footer={buttons}>
            <p class="k-lead">{tr.workshop.modelHint}</p>
            <Choices label={tr.workshop.modelGroupLabel}>
                <ChoiceCard selected={!own} onClick={() => setOwn(false)} title={tr.workshop.likeBrain} sub={smart ? tr.workshop.smartProfileWith(modelName(smart.model), smart.title) : tr.workshop.smartProfile} />
                <ChoiceCard
                    selected={own}
                    disabled={ownLocked}
                    onClick={() => setOwn(true)}
                    title={tr.workshop.ownModel}
                    sub={brain && !brain.providers.length ? tr.workshop.addProviderFirst : tr.workshop.providerAndModel}
                />
            </Choices>
            {own && !brain && !error && <SkeletonRows rows={2} />}
            {own && brain && brain.providers.length > 0 && (
                <>
                    <Field label={tr.workshop.provider}>
                        {(id) => (
                            <Select
                                id={id}
                                value={provider}
                                onChange={(e) => {
                                    const next = (e.target as HTMLSelectElement).value;
                                    setProvider(next);
                                    setModel(brain.providers.find((entry) => entry.id === next)?.models[0] ?? '');
                                }}
                            >
                                {brain.providers.map((entry) => (
                                    <option key={entry.id} value={entry.id}>
                                        {entry.title}
                                    </option>
                                ))}
                            </Select>
                        )}
                    </Field>
                    <Field label={tr.workshop.model}>
                        {(id) =>
                            chosen && chosen.models.length > 0 ? (
                                <Select id={id} value={model} onChange={(e) => setModel((e.target as HTMLSelectElement).value)}>
                                    {!chosen.models.includes(model) && model && <option value={model}>{model}</option>}
                                    {chosen.models.map((name) => (
                                        <option key={name} value={name}>
                                            {name}
                                        </option>
                                    ))}
                                </Select>
                            ) : (
                                <Input id={id} placeholder={tr.workshop.modelIdPlaceholder} value={model} onInput={(e) => setModel((e.target as HTMLInputElement).value)} />
                            )
                        }
                    </Field>
                </>
            )}
            {error && (
                <Note tone="danger">
                    <span role="alert">{error}</span>
                </Note>
            )}
        </Sheet>
    );
}

/** Сколько шагов хода работы держит мастерская — как шлюз (activity.rs, KEPT). */
const KEPT_STEPS = 200;

/** Кто попросил агента. */
const ASKED_BY: Record<AgentJob['by'], string> = {
    // Читается при отрисовке: в режиме «Микрофон» колонки нет, а язык пульта может смениться.
    get voice() {
        return byMode(tr.workshop.askedByVoice, tr.workshop.askedByVoiceMic);
    },
    get panel() {
        return tr.workshop.askedByPanel;
    },
};

const clock = (at: number): string => new Date(at).toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit', second: '2-digit' });

interface LogRow {
    key: number;
    at: number;
    kind: 'asked' | 'tool' | 'result' | 'said' | 'end';
    /** Кто: «Голосом у колонки», «В пульте», «Агент». */
    who?: string;
    text: string;
    tool?: string;
    /** У вызова — чем он кончился: «✓» или «не вышло: …». */
    mark?: string;
    /** У вызова — что агент получил в ответ (файл, итог проверки; шлюз отдаёт начало): «что увидел». */
    seen?: string;
    failed?: boolean;
}

/**
 * Шаги агента — строками хода работы: вызов вместе с его ответом, сказанное подряд — одной строкой. Кто попросил,
 * известно у работы, что пульт застал (шлюз говорит это о текущей), у прежних — просто «Попросили».
 *
 * Вызовы одного хода агента идут разом, и ответы приходят не по порядку: ответ находит свой вызов по `call` (seq шага
 * вызова). Шлюз постарше `call` не присылает — тогда ответ достаётся вызову без ответа того же инструмента (openCall).
 * Вызова уже нет в списке (он старше двухсот шагов) — неудача встаёт своей строкой, удачный ответ не показывается.
 */
function logRows(steps: AgentStep[], askedBy: Map<number, AgentJob['by']>): LogRow[] {
    const rows: LogRow[] = [];
    /** Строки вызовов по seq их шага. */
    const calls = new Map<number, LogRow>();
    for (const step of steps) {
        const last = rows[rows.length - 1];
        if (step.kind === 'asked') {
            const by = askedBy.get(step.seq);
            rows.push({ key: step.seq, at: step.at, kind: 'asked', who: by ? ASKED_BY[by] : tr.workshop.askedUnknown, text: `«${shortText(step.text, 400)}»` });
        } else if (step.kind === 'tool') {
            const row: LogRow = { key: step.seq, at: step.at, kind: 'tool', tool: step.tool, text: toolWords(step.tool, step.text) };
            rows.push(row);
            calls.set(step.seq, row);
        } else if (step.kind === 'result') {
            const call = typeof step.call === 'number' ? calls.get(step.call) : openCall(rows, step.tool);
            if (call && call.mark === undefined) {
                call.mark = step.failed ? tr.workshop.markFailed(shortText(step.text, 200)) : '✓';
                call.seen = step.text.trim() || undefined;
                call.failed = step.failed;
            } else if (step.failed) {
                rows.push({ key: step.seq, at: step.at, kind: 'result', text: tr.workshop.toolFailed(toolWords(step.tool), shortText(step.text, 200)), failed: true });
            }
        } else if (step.kind === 'said') {
            if (last?.kind === 'said') last.text = `${last.text} ${step.text}`;
            else rows.push({ key: step.seq, at: step.at, kind: 'said', who: tr.workshop.whoAgent, text: step.text });
        } else {
            const text = step.kind === 'failed' ? tr.workshop.endFailed(step.text || tr.workshop.errorDefault) : step.kind === 'stopped' ? step.text || tr.workshop.stoppedDefault : tr.workshop.doneDefault;
            rows.push({ key: step.seq, at: step.at, kind: 'end', text, failed: step.kind === 'failed' });
        }
    }
    return rows;
}

/**
 * Вызов, которому отвечает ответ без `call`: последний вызов того же инструмента, у которого ещё нет ответа, — назад до
 * просьбы, с которой началась эта работа: ответы прежних работ шлюз не пишет (activity.rs, push).
 */
function openCall(rows: LogRow[], tool: string | undefined): LogRow | undefined {
    for (let index = rows.length - 1; index >= 0; index -= 1) {
        const row = rows[index];
        if (row.kind === 'asked') return undefined;
        if (row.kind === 'tool' && row.tool === tool && row.mark === undefined) return row;
    }
    return undefined;
}

/**
 * «Ход работы»: что агент делает с черновиком — кто и о чём попросил (голосом у колонки или в пульте), каждый вызов и
 * чем он кончился, что агент сказал и как кончилась работа, со временем. Новое — внизу, список идёт за ним, пока его не
 * отмотали вверх. Пока агент работает — чем он занят и «Остановить». Черновик, сделанный голосом, показывает так весь
 * разговор у колонки. Работы не было — ничего.
 */
export function AgentLog({ id, title }: { id: string; title: string }) {
    const panel = usePanel();
    const version = useSettledVersion();
    const [job, setJob] = useState<AgentJob | null>(null);
    const [steps, setSteps] = useState<AgentStep[]>([]);
    const [stopping, setStopping] = useState(false);
    const [error, setError] = useState<string | null>(null);
    /** Последний прочитанный шаг: дальше читаются только новые. */
    const after = useRef(0);
    const askedBy = useRef(new Map<number, AgentJob['by']>());
    const box = useRef<HTMLDivElement>(null);
    /** Список у нижнего края: новое прокручивает его за собой. */
    const follow = useRef(true);
    const reading = useRef(false);
    const again = useRef(false);

    const read = (): void => {
        // По одному чтению; что пришло за это время — следующим сразу за ним.
        if (reading.current) {
            again.current = true;
            return;
        }
        reading.current = true;
        const from = after.current;
        api.draftActivity(id, from)
            .then((answer) => {
                if (answer.job?.last && answer.job.last.seq < from) {
                    // Шлюз перезапускался и считает шаги заново — всё с начала.
                    after.current = 0;
                    askedBy.current.clear();
                    setSteps([]);
                    again.current = true;
                    return;
                }
                setJob(answer.job);
                const fresh = answer.steps.filter((step) => step.seq > from);
                if (fresh.length === 0) return;
                after.current = fresh[fresh.length - 1].seq;
                // Кто попросил — шлюз говорит о текущей работе: её первый шаг — последняя просьба.
                const asked = [...fresh].reverse().find((step) => step.kind === 'asked');
                if (asked && answer.job) askedBy.current.set(asked.seq, answer.job.by);
                setSteps((before) => [...before, ...fresh].slice(-KEPT_STEPS));
            })
            .catch(() => undefined)
            .finally(() => {
                reading.current = false;
                if (again.current) {
                    again.current = false;
                    read();
                }
            });
    };
    useEffect(() => read(), [version]);
    const busy = !!job?.busy;
    useEffect(() => {
        if (!busy) return;
        const timer = window.setInterval(read, POLL_MS);
        return () => window.clearInterval(timer);
    }, [busy]);
    // За новейшим шагом, а не за длиной: список держит двести шагов, и у долгого черновика длина уже не меняется.
    const newest = steps[steps.length - 1]?.seq;
    useEffect(() => {
        const list = box.current;
        if (list && follow.current) list.scrollTop = list.scrollHeight;
    }, [newest]);
    const now = useSecondTick(busy) + panel.feed.skew;

    if (!job && steps.length === 0) return null;
    const rows = logRows(steps, askedBy.current);
    const stop = async () => {
        if (!(await askToStop(title))) return;
        setStopping(true);
        setError(null);
        try {
            await api.stopDraftAgent(id);
            read();
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setStopping(false);
        }
    };
    return (
        <Section title={tr.workshop.logTitle} aside={job?.busy ? tr.workshop.logRunning(elapsed(now - job.since)) : job?.ended ? tr.workshop.logEnded(clock(job.ended)) : undefined}>
            <div
                ref={box}
                class="k-group k-win-x-agentlog"
                role="log"
                aria-label={tr.workshop.logStepsLabel}
                tabIndex={0}
                onScroll={() => {
                    const list = box.current;
                    if (list) follow.current = list.scrollHeight - list.scrollTop - list.clientHeight < 24;
                }}
            >
                {rows.map((row) => (
                    <div key={row.key} class={`k-win-x-step is-${row.kind}${row.failed ? ' is-failed' : ''}`}>
                        <span class="k-win-x-time">{clock(row.at)}</span>
                        <div>
                            {row.who && <span class="k-win-x-step-who">{row.who}: </span>}
                            {row.text}
                            {row.mark && <span class="k-win-x-step-mark">{row.mark}</span>}
                            {row.seen && (
                                <details class="k-win-x-seen">
                                    <summary>{tr.workshop.seenSummary}</summary>
                                    <pre>{row.seen}</pre>
                                </details>
                            )}
                        </div>
                    </div>
                ))}
            </div>
            {job?.busy && (
                <div class="k-win-x-now" role="status">
                    <span class="k-spinner" aria-hidden="true" />
                    <span>{doingWords(job.last, now)}</span>
                    <Button busy={stopping} onClick={() => void stop()}>
                        {tr.workshop.stopAction}
                    </Button>
                </div>
            )}
            {error && (
                <Note tone="danger">
                    <span role="alert">{error}</span>
                </Note>
            )}
        </Section>
    );
}

/**
 * Часть пульта поставленного плагина, когда пульт её подхватит (plugins/loader.ts): новая регистрация на месте
 * `before`. Не дождались — какая есть.
 */
function installedPart(id: string, before: PanelPlugin | undefined, wait = 15_000): Promise<PanelPlugin | undefined> {
    const key = `package.${id}`;
    const find = () => registeredPlugins().find((plugin) => plugin.id === key);
    return new Promise((resolve) => {
        const found = find();
        if (found && found !== before) return resolve(found);
        const done = (plugin: PanelPlugin | undefined) => {
            window.clearTimeout(timer);
            stop();
            resolve(plugin);
        };
        const timer = window.setTimeout(() => done(find()), wait);
        const stop = onRegistryChange(() => {
            const next = find();
            if (next && next !== before) done(next);
        });
    });
}

type ChatEntry = { who: 'me' | 'agent' | 'tool' | 'error'; text: string };

/** Чат с агентом: что сделать — он пишет, проверяет и ставит черновик сам, показывая каждый шаг. */
function AgentChat({ draft, onChanged }: { draft: string; onChanged: () => void }) {
    const [entries, setEntries] = useState<ChatEntry[]>([]);
    // Пришли «Научить»: задание уже в поле — человек читает его и отправляет сам.
    const [text, setText] = useState(() => takeTeaching(draft));
    const [busy, setBusy] = useState(false);
    const [fresh, setFresh] = useState(true);
    const [model, setModel] = useState<WorkshopAgentModel | null>(null);
    const [picking, setPicking] = useState(false);
    const abort = useRef<AbortController | null>(null);
    useEffect(() => {
        setEntries([]);
        setFresh(true);
        return () => abort.current?.abort();
    }, [draft]);
    useEffect(() => {
        api.workshopAgent()
            .then(setModel)
            .catch(() => undefined);
    }, []);
    const add = (entry: ChatEntry) =>
        setEntries((all) => {
            const last = all[all.length - 1];
            if (entry.who === 'agent' && last?.who === 'agent') return [...all.slice(0, -1), { who: 'agent', text: `${last.text} ${entry.text}` }];
            return [...all, entry];
        });
    const send = async () => {
        const message = text.trim();
        if (!message) return;
        setText('');
        add({ who: 'me', text: message });
        setBusy(true);
        abort.current = new AbortController();
        try {
            await workshopChat(
                draft,
                message,
                fresh,
                (event: WorkshopEvent) => {
                    if (event.type === 'text') add({ who: 'agent', text: event.text });
                    if (event.type === 'tool') add({ who: 'tool', text: `→ ${toolWords(event.name, aboutOf(event.input))}` });
                    if (event.type === 'result' && event.isError) add({ who: 'error', text: `${event.name}: ${event.content}` });
                    if (event.type === 'error') add({ who: 'error', text: event.message });
                },
                abort.current.signal,
            );
            setFresh(false);
        } catch (e) {
            if (!(e instanceof DOMException && e.name === 'AbortError')) add({ who: 'error', text: problemOf(e) });
        } finally {
            setBusy(false);
            onChanged();
        }
    };
    // Работа агента идёт и без этого разговора (закрыли окно — продолжается, activity.rs): «Остановить» кончает её на
    // шлюзе, а потом пульт перестаёт слушать.
    const stop = () => {
        add({ who: 'tool', text: tr.workshop.stoppedNote });
        void api
            .stopDraftAgent(draft)
            .catch(() => undefined)
            .finally(() => abort.current?.abort());
    };
    const answers = model?.answers;
    return (
        <>
            <Section
                title={tr.workshop.agentTitle}
                aside={
                    entries.length > 0 &&
                    !busy && (
                        <Button kind="ghost" size="sm" onClick={() => (setEntries([]), setFresh(true))}>
                            {tr.workshop.newConversation}
                        </Button>
                    )
                }
            >
                <p class="k-sub">{tr.workshop.agentIntro}</p>
                {model && (
                    <RowGroup>
                        <Row
                            compact
                            title={answers ? `${modelName(answers.model)} · ${answers.title}` : tr.workshop.modelNotChosen}
                            sub={model.choice ? tr.workshop.modelOwn : tr.workshop.modelLikeBrain}
                            end={
                                <Button size="sm" disabled={busy} onClick={() => setPicking(true)}>
                                    {tr.workshop.change}
                                </Button>
                            }
                        />
                    </RowGroup>
                )}
                <div class="k-win-x-chat" role="log" aria-label={tr.workshop.agentTitle}>
                    {entries.map((entry, index) => (
                        <p key={index} class={`k-win-x-msg is-${entry.who}`}>
                            {entry.text}
                        </p>
                    ))}
                    {busy && (
                        <p class="k-win-x-msg is-tool" role="status">
                            {tr.workshop.working}
                        </p>
                    )}
                </div>
                <div class="k-win-x-form">
                    <TextArea
                        class="k-win-x-grow"
                        rows={2}
                        aria-label={tr.workshop.messageLabel}
                        placeholder={tr.workshop.messagePlaceholder}
                        value={text}
                        disabled={busy}
                        onInput={(e) => setText((e.target as HTMLTextAreaElement).value)}
                        onKeyDown={(e) => {
                            if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) void send();
                        }}
                    />
                    {busy ? (
                        <Button onClick={stop}>{tr.workshop.stopAction}</Button>
                    ) : (
                        <Button kind="dark" disabled={!text.trim()} onClick={() => void send()}>
                            {tr.workshop.send}
                        </Button>
                    )}
                </div>
            </Section>
            {picking && model && <AgentModelSheet current={model} onSaved={setModel} onClose={() => setPicking(false)} />}
        </>
    );
}

/** Черновик открыт: что с ним, файлы, песочница, версии, журнал, агент. */
function Workbench({ id, list, onClose, onListChanged }: { id: string; list: (rest: ComponentChildren) => ComponentChildren; onClose: () => void; onListChanged: () => void }) {
    const panel = usePanel();
    /** The tab at the right: the agent at first; «Проверить» and «Показать виджет» turn to their own. */
    const [side, setSide] = useState<IdeTab>('agent');
    // Перемены шлюза — не чаще раза в 0,4 с: каждый шаг агента — перемена, а перечитывать черновик — четыре запроса.
    const version = useSettledVersion();
    const theme = useTheme();
    const [draft, setDraft] = useState<DraftView | null>(null);
    const [installed, setInstalled] = useState<PackageView | null>(null);
    const [path, setPath] = useState('manifest.json');
    const [content, setContent] = useState('');
    const [saved, setSaved] = useState('');
    const [manifest, setManifest] = useState('');
    const [busy, setBusy] = useState<string | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [note, setNote] = useState<{ ok: boolean; text: string } | null>(null);
    const [check, setCheck] = useState<CheckReport | null>(null);
    const [exports, setExports] = useState<string[]>([]);
    const [plan, setPlan] = useState<{ plan: InstallPlan; trial: boolean; station?: string } | null>(null);
    /** Предпросмотр виджета черновика: 0 — не показан, дальше — номер показа (после правки — заново). */
    const [widgetShown, setWidgetShown] = useState(0);
    /** panel.js, который человек разрешил показать: показ выполнит только его (mayRunDraft). */
    const [approved, setApproved] = useState('');
    // Помощник: плагин пишется здесь, а ставится и пробуется на колонке (docs/plans/desk.md, этап 4).
    const helperStation = panel.role.role === 'helper' ? panel.role.station?.key : undefined;
    const [onStation, setOnStation] = useState<string | null | undefined>(undefined);
    useEffect(() => {
        if (!helperStation) return;
        let alive = true;
        void stationVersion(helperStation, id).then((found) => alive && setOnStation(found));
        return () => {
            alive = false;
        };
    }, [helperStation, id, version]);
    const [journal, setJournal] = useState<JournalLine[]>([]);
    const [previewing, setPreviewing] = useState<string | null>(null);

    const readDraft = async () => {
        try {
            const next = await api.openDraft(id);
            setDraft(next);
            setError(null);
            if (next.installed) {
                api.packages()
                    .then((view) => setInstalled(view.packages.find((entry) => entry.id === id) ?? null))
                    .catch(() => undefined);
            } else {
                setInstalled(null);
            }
            return next;
        } catch (e) {
            setError(problemOf(e));
            return null;
        }
    };
    const readManifestFile = () =>
        api
            .readDraftFile(id, 'manifest.json')
            .then((answer) => setManifest(answer.content))
            .catch(() => undefined);
    const readFile = async (file: string) => {
        try {
            const answer = await api.readDraftFile(id, file);
            setPath(file);
            setContent(answer.content);
            setSaved(answer.content);
            if (file === 'manifest.json') setManifest(answer.content);
        } catch (e) {
            setError(problemOf(e));
        }
    };
    const readJournal = () =>
        api
            .draftJournal(id)
            .then((answer) => setJournal(answer.lines.slice(-60)))
            .catch(() => undefined);
    // Функции для песочницы — из тихой проверки: показывается только та, что по кнопке.
    const readExports = () =>
        api
            .checkDraft(id)
            .then((report) => setExports(report.exports))
            .catch(() => undefined);
    useEffect(() => {
        setCheck(null);
        setNote(null);
        setPlan(null);
        setWidgetShown(0);
        void readDraft().then((next) => {
            void readFile('manifest.json');
            if (next?.kind !== 'theme') void readExports();
        });
    }, [id]);
    useEffect(() => void readJournal(), [id, version]);
    // Агент, голосовой режим или конец пробы поменяли черновик (workshop.changed, packages.changed): список файлов,
    // версии и открытый файл, если в нём нет несохранённого, — заново.
    useEffect(() => {
        if (!draft) return;
        void readDraft();
        void readManifestFile();
        if (content === saved) void readFile(path);
    }, [version]);
    // Проба кончилась по времени: шлюз вернул прежнюю — перечитать, даже если события не было.
    useEffect(() => {
        if (!draft?.trial) return;
        const wait = Date.parse(draft.trial.until) - Date.now() + 3000;
        const timer = window.setTimeout(() => void readDraft(), Math.max(1000, wait));
        return () => window.clearTimeout(timer);
    }, [draft?.trial?.until]);
    // Примерка уходит вместе с мастерской: прежняя тема на место, если на пульте всё ещё примерка. Тему поставили —
    // выбор уже на настоящей (shell/theme-apply.ts), её не трогать.
    useEffect(() => () => {
        if (previewing) {
            if (currentTheme().id.startsWith('preview-')) setTheme(previewing);
            unregisterPlugin(PREVIEW);
        }
    }, [previewing]);
    // Несохранённое в файле: закрыть окно, уйти в другой раздел или к черновикам — сначала вопрос (shell/leave.ts).
    useLeaveGuard(content !== saved, () =>
        confirmAsk({ title: tr.workshop.leaveTitle, text: tr.workshop.leaveText(path), ok: tr.workshop.leaveOk, danger: true }),
    );

    const act = async (what: string, action: () => Promise<void>) => {
        setBusy(what);
        setError(null);
        try {
            await action();
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(null);
        }
    };
    const saveNow = async () => {
        if (content === saved) return;
        setDraft(await api.writeDraftFile(id, path, content));
        setSaved(content);
        if (path === 'manifest.json') setManifest(content);
        onListChanged();
        if (draft?.kind !== 'theme') void readExports();
    };
    const save = () => act('save', saveNow);
    /** «Поставить…» и «Проба…»: сначала сохранить, потом показать, что изменится. */
    const ask = (trial: boolean) =>
        act(trial ? 'ask-trial' : 'ask', async () => {
            await saveNow();
            setPlan({ plan: await api.installPlan(id), trial });
        });
    const finished = async (report: InstallReport, trial = false) => {
        setPlan(null);
        // Проба рассказывает о себе плашкой — строка под кнопками её бы повторила.
        setNote(trial && report.installed ? null : { ok: report.installed, text: report.message });
        await readDraft();
        void readJournal();
        onListChanged();
    };
    /**
     * Виджет стола поставленного черновика — сразу и на стол, когда пульт подхватит часть плагина: так на стол встаёт и
     * виджет, сделанный голосом у колонки.
     */
    const putOnDesk = async (before: PanelPlugin | undefined, said: string) => {
        void syncPackages();
        const role = panel.role.role;
        const part = await installedPart(id, before);
        const widgets = (part?.slots?.['desk.widgets'] ?? []).filter((widget) => !widget.roles || widget.roles.includes(role));
        if (widgets.length === 0) return;
        const desk = deskActions(role);
        for (const widget of widgets) desk.add(`package.${id}.${widget.id}`);
        const names = widgets.map((widget) => `«${widget.title ?? draft?.title ?? id}»`).join(', ');
        setNote({ ok: true, text: widgets.length > 1 ? tr.workshop.onDeskMany(said, names) : tr.workshop.onDeskOne(said, names) });
    };
    const doInstall = () =>
        act('install', async () => {
            if (plan?.station) {
                await finished(await stationInstall(plan.station, id));
                // Виджеты стола помощника зовут плагин колонки, если он там стоит (sdk, useApi): список — заново.
                forgetStationPackages();
                setOnStation(await stationVersion(plan.station, id));
            } else {
                const before = registeredPlugins().find((plugin) => plugin.id === `package.${id}`);
                const report = await api.installDraft(id, true);
                await finished(report);
                // В окне колонки у помощника её стол не здесь — туда не ставим.
                if (report.installed && hasPanel && !VIA) void putOnDesk(before, report.message);
            }
        });
    const doTrial = (minutes: number) =>
        act('trial', async () => {
            if (plan?.station) {
                await finished(await stationTrial(plan.station, id, minutes), false);
                forgetStationPackages();
            } else await finished(await api.startTrial(id, true, minutes), true);
        });
    /** «Поставить на колонку…», «Проба на колонке…»: черновик уходит в мастерскую колонки, там — что изменится. */
    const askStation = (trial: boolean) =>
        helperStation &&
        act(trial ? 'ask-trial' : 'ask', async () => {
            await saveNow();
            await pushDraft(helperStation, id);
            setPlan({ plan: await stationPlan(helperStation, id), trial, station: helperStation });
        });
    const endTrial = (keep: boolean) =>
        act(keep ? 'keep' : 'end', async () => {
            const answer = await api.endTrial(id, keep);
            setNote({ ok: true, text: answer.message });
            await readDraft();
            void readJournal();
            onListChanged();
        });
    const rollback = async () => {
        const ready = installed?.versions.filter((version) => version.problems.length === 0) ?? [];
        if (!installed || ready.length < 2) return;
        const yes = await confirmAsk({
            title: tr.workshop.rollbackTitle(ready[1].version),
            text: tr.workshop.rollbackText(ready[0].version),
            ok: tr.workshop.rollbackOk,
        });
        if (!yes) return;
        void act('rollback', async () => {
            const view = await api.rollbackPackage(id);
            setInstalled(view);
            setNote({ ok: true, text: tr.workshop.nowWorking(view.version ?? '') });
            await readDraft();
            void readJournal();
        });
    };
    const preview = () =>
        act('preview', async () => {
            const found = normalizeTheme(JSON.parse((await api.readDraftFile(id, 'manifest.json')).content)?.contributes?.themes?.[0]);
            if (!found) throw new Error(tr.workshop.noThemeInManifest);
            const previous = previewing ?? theme.theme.id;
            registerPlugin({ id: PREVIEW, themes: [{ ...found, id: `preview-${found.id}`, title: tr.workshop.themeTryTitle(found.title) }] });
            setTheme(`preview-${found.id}`);
            setPreviewing(previous);
        });
    const endPreview = () => {
        if (!previewing) return;
        unregisterPlugin(PREVIEW);
        setTheme(previewing);
        setPreviewing(null);
    };
    const pickFile = async (file: string, create = false) => {
        if (content !== saved && !(await confirmAsk({ title: tr.workshop.leaveTitle, text: tr.workshop.leaveText(path), ok: tr.workshop.leaveOk, danger: true })))
            return;
        if (create) {
            setPath(file);
            setContent('');
            setSaved('');
        } else {
            void readFile(file);
        }
    };

    const files = draft?.files ?? [];
    const plugin = draft?.kind !== 'theme';
    // Виджет стола в черновике (panel.js): показать, как он встанет на стол.
    const hasPanel = files.some((file) => file.path === 'panel.js');
    const dirty = content !== saved;
    // Редактор — по высоте кода (до 70% экрана, дальше прокрутка внутри).
    const rows = Math.min(48, Math.max(12, content.split('\n').length + 1));
    const status = [
        plugin ? tr.workshop.kindPlugin : tr.workshop.kindTheme,
        draft?.version && tr.workshop.draftVersion(draft.version),
        helperStation
            ? onStation === undefined
                ? null
                : onStation
                  ? tr.workshop.statusOnSpeaker(onStation)
                  : tr.workshop.statusNotOnSpeaker
            : draft?.installed
              ? tr.workshop.statusOnGateway(draft.installed)
              : tr.workshop.notInstalledShort,
        helperStation && draft?.installed ? tr.workshop.statusOnComputer(draft.installed) : null,
    ]
        .filter(Boolean)
        .join(' · ');
    const fileItems = [
        ...files.map((file) => file.path),
        // Новый файл, ещё не сохранённый: его вкладка — пока он открыт.
        ...(files.some((file) => file.path === path) ? [] : [path]),
    ].map((name) => ({
        id: name,
        label: name,
        badge: name === path && dirty ? <Badge dot label={tr.workshop.unsavedLabel} /> : undefined,
    }));
    // The draft as in an editor (owner 19.12): at the left the drafts and this one's files, in the middle the toolbar,
    // the file's tab, the code and a status line, at the right the agent, the sandbox, the check, the history and the
    // log as tabs. «Удалить черновик» stays at the bottom of the left column.
    const tabs: Array<{ id: IdeTab; label: string }> = [
        { id: 'agent', label: tr.workshop.ideAgent },
        ...(plugin || widgetShown > 0 ? [{ id: 'sandbox' as IdeTab, label: tr.workshop.sandbox }] : []),
        { id: 'check', label: tr.workshop.ideCheck },
        { id: 'history', label: tr.workshop.ideHistory },
        ...(draft?.installed && plugin ? [{ id: 'journal' as IdeTab, label: tr.workshop.ideJournal }] : []),
    ];
    const shownTab = tabs.some((tab) => tab.id === side) ? side : 'agent';
    const lineCount = content.split('\n').length;
    return (
        <>
            <aside class="k-ide-side">
                {list(
                    <>
                <div class="k-ide-files">
                    <div class="k-ide-cap">{tr.workshop.filesTitle}</div>
                    {fileItems.map((item) => (
                        <button
                            key={item.id}
                            type="button"
                            class={`k-ide-file${item.id === path ? ' is-on' : ''}`}
                            aria-current={item.id === path ? 'true' : undefined}
                            onClick={() => item.id !== path && void pickFile(item.id)}
                        >
                            <i class={`k-ide-ext is-${extOf(item.id)}`} aria-hidden="true" />
                            <span>{item.id}</span>
                            {item.id === path && dirty && <b class="k-ide-dirty" title={tr.workshop.unsavedLabel} />}
                        </button>
                    ))}
                    {plugin &&
                        ['backend.js', 'panel.js']
                            .filter((file) => file !== path && !files.some((entry) => entry.path === file))
                            .map((file) => (
                                <button key={file} type="button" class="k-ide-file is-new" onClick={() => void pickFile(file, true)}>
                                    <KPlus size={14} />
                                    <span>{file}</span>
                                </button>
                            ))}
                </div>
                <button
                    type="button"
                    class="k-ide-delete"
                    disabled={!!busy}
                    onClick={async () =>
                        (await confirmAsk({ title: tr.workshop.deleteTitle, text: tr.workshop.deleteText, ok: tr.workshop.deleteOk, danger: true })) &&
                        void act('delete', async () => {
                            await api.deleteDraft(id);
                            onListChanged();
                            onClose();
                        })
                    }
                >
                    {tr.workshop.deleteDraft}
                </button>
                    </>,
                )}
            </aside>

            <main class="k-ide-main">
                <div class="k-ide-bar">
                    <div class="k-ide-name">
                        <b>{draft?.title ?? id}</b>
                        <span>{status}</span>
                    </div>
                    <div class="k-ide-acts">
                        <Button size="sm" busy={busy === 'check'} disabled={!!busy && busy !== 'check'} onClick={() => void act('check', async () => (await saveNow(), setCheck(await api.checkDraft(id)), setSide('check')))}>
                            {tr.workshop.check}
                        </Button>
                        {!plugin &&
                            (previewing ? (
                                <Button size="sm" onClick={endPreview}>{tr.workshop.untryTheme}</Button>
                            ) : (
                                <Button size="sm" busy={busy === 'preview'} disabled={!!busy && busy !== 'preview'} onClick={() => void preview()}>
                                    {tr.workshop.tryTheme}
                                </Button>
                            ))}
                        {plugin && (
                            <Button
                                size="sm"
                                disabled={!!busy}
                                onClick={() =>
                                    void act('widget', async () => {
                                        await saveNow();
                                        // panel.js работает в своём окошке, без прав пульта; карточку рисует сам пульт.
                                        if (hasPanel) {
                                            const code = await mayRunDraft(id);
                                            if (code === null) return;
                                            setApproved(code);
                                        }
                                        setWidgetShown((n) => n + 1);
                                        setSide('sandbox');
                                    })
                                }
                            >
                                {widgetShown ? tr.workshop.showAgain : tr.workshop.showWidget}
                            </Button>
                        )}
                        {helperStation && plugin ? (
                            <>
                                <Button size="sm" disabled={!!busy} onClick={() => void ask(false)}>
                                    {tr.workshop.installOnComputer}
                                </Button>
                                <Button size="sm" busy={busy === 'ask-trial'} disabled={!!busy && busy !== 'ask-trial'} onClick={() => void askStation(true)}>
                                    {tr.workshop.trialOnSpeaker}
                                </Button>
                                <Button size="sm" kind="dark" busy={busy === 'ask'} disabled={!!busy && busy !== 'ask'} onClick={() => void askStation(false)}>
                                    {tr.workshop.installOnSpeaker}
                                </Button>
                            </>
                        ) : (
                            <>
                                {plugin && !draft?.trial && (
                                    <Button size="sm" busy={busy === 'ask-trial'} disabled={!!busy && busy !== 'ask-trial'} onClick={() => void ask(true)}>
                                        {byMode(tr.workshop.trialEllipsisSpeaker, tr.workshop.trialEllipsisVoice)}
                                    </Button>
                                )}
                                <Button size="sm" kind="dark" busy={busy === 'ask'} disabled={!!busy && busy !== 'ask'} onClick={() => void ask(false)}>
                                    {tr.workshop.installEllipsis}
                                </Button>
                            </>
                        )}
                    </div>
                </div>
                {(helperStation && plugin) || draft?.trial || (draft?.problems.length ?? 0) > 0 || note || error ? (
                    <div class="k-ide-notes">
                        {helperStation && plugin && <p class="k-sub">{tr.workshop.writtenHere}</p>}
                        {draft?.problems.map((problem) => (
                            <p key={problem} class="k-win-x-line is-error">
                                {problem}
                            </p>
                        ))}
                        {draft?.trial && <TrialBanner draft={draft} busy={busy} onEnd={(keep) => void endTrial(keep)} />}
                        {note && (
                            <p class={`k-win-x-line ${note.ok ? 'is-text' : 'is-error'}`} role="status">
                                {note.ok && <StatusDot tone="ok" />}
                                {note.text}
                            </p>
                        )}
                        {error && (
                            <Note tone="danger">
                                <span role="alert">{error}</span>
                            </Note>
                        )}
                    </div>
                ) : null}
                <div class="k-ide-tabs" role="tablist" aria-label={tr.workshop.filesLabel}>
                    <span class="k-ide-tab is-on" role="tab" aria-selected="true">
                        <i class={`k-ide-ext is-${extOf(path)}`} aria-hidden="true" />
                        {path}
                        {dirty && <b class="k-ide-dirty" title={tr.workshop.unsavedLabel} />}
                    </span>
                </div>
                <div class="k-ide-code">
                    <CodeEditor
                        numbers
                        value={content}
                        path={path}
                        rows={rows}
                        onInput={setContent}
                        onKeyDown={(e) => {
                            if (e.key === 's' && (e.metaKey || e.ctrlKey)) {
                                e.preventDefault();
                                if (!busy && dirty) void save();
                            }
                        }}
                    />
                </div>
                <div class="k-ide-status">
                    <span class={dirty ? 'is-dirty' : undefined}>{dirty ? tr.workshop.unsaved : tr.workshop.savedState}</span>
                    <span>{tr.workshop.ideLines(lineCount)}</span>
                    <span class="k-ide-key">{tr.workshop.ideSaveKey}</span>
                    <span class="k-ide-grow" />
                    {dirty && (
                        <Button size="sm" kind="ghost" disabled={!!busy} onClick={() => setContent(saved)}>
                            {tr.workshop.revert}
                        </Button>
                    )}
                    <Button size="sm" kind="dark" busy={busy === 'save'} disabled={(!!busy && busy !== 'save') || !dirty} onClick={() => void save()}>
                        {tr.workshop.save}
                    </Button>
                </div>
            </main>

            <aside class="k-ide-panel">
                <div class="k-ide-ptabs" role="tablist">
                    {tabs.map((tab) => (
                        <button key={tab.id} type="button" role="tab" aria-selected={tab.id === shownTab} class={`k-ide-ptab${tab.id === shownTab ? ' is-on' : ''}`} onClick={() => setSide(tab.id)}>
                            {tab.label}
                        </button>
                    ))}
                </div>
                <div class="k-ide-pbody">
                    {shownTab === 'agent' && (
                        <>
                            <AgentLog key={id} id={id} title={draft?.title ?? id} />
                            <AgentChat draft={id} onChanged={() => void readDraft().then(() => (content === saved ? readFile(path) : readManifestFile()))} />
                        </>
                    )}
                    {shownTab === 'sandbox' && (
                        <>
                            {widgetShown > 0 &&
                                (hasPanel ? (
                                    <DraftWidgetPreview id={id} nonce={widgetShown} code={approved} />
                                ) : (
                                    <DraftCardPreview id={id} nonce={widgetShown} trying={{ example: false }} fallback={<p class="k-sub">{tr.workshop.noCardNoWindow}</p>} />
                                ))}
                            {plugin && <Sandbox id={id} manifest={manifest} exports={exports} />}
                        </>
                    )}
                    {shownTab === 'check' && (check ? <CheckLines report={check} /> : <p class="k-sub">{tr.workshop.ideCheckEmpty}</p>)}
                    {shownTab === 'history' && (
                        <>
                            {installed && draft?.trial && <VersionsCard entry={installed} busy={busy} trial onRollback={rollback} />}
                            <HistoryCard
                                id={id}
                                mode="draft"
                                onChanged={() => {
                                    void readDraft();
                                    void readJournal();
                                    onListChanged();
                                }}
                            />
                        </>
                    )}
                    {shownTab === 'journal' && (
                        <>
                            <div class="k-ide-prow">
                                <span class="k-small">{journal.length > 0 ? tr.workshop.journalLast(timeAgo(journal[journal.length - 1].at)) : tr.workshop.journalQuiet}</span>
                                <Button kind="ghost" size="sm" onClick={() => void readJournal()}>
                                    {tr.workshop.refresh}
                                </Button>
                            </div>
                            {journal.length > 0 && <LogLines lines={journal} />}
                        </>
                    )}
                </div>
            </aside>

            {plan && <InstallSheet plan={plan.plan} trial={plan.trial} busy={busy} onInstall={() => void doInstall()} onTrial={(minutes) => void doTrial(minutes)} onClose={() => setPlan(null)} />}
        </>
    );
}

type IdeTab = 'agent' | 'sandbox' | 'check' | 'history' | 'journal';

/** The kind of a file by its name, for its small colour mark in the tree. */
function extOf(path: string): string {
    if (path.endsWith('.json')) return 'json';
    if (path.endsWith('.js') || path.endsWith('.ts')) return 'js';
    if (path.endsWith('.md')) return 'md';
    if (path.endsWith('.css')) return 'css';
    if (path.endsWith('.html')) return 'html';
    return 'other';
}

/** «Мастерская»: an editor's window (owner 19.12). The drafts at the left; an open draft fills the rest, without one the
 * middle tells how to start a new one and where the apps' history is. */
export function WorkshopScreen() {
    const version = useSettledVersion();
    const linked = useLinkedItem('skills', 'workshop');
    const [drafts, setDrafts] = useState<DraftView[] | null>(null);
    const [error, setError] = useState<string | null>(null);
    const read = () =>
        api
            .workshop()
            .then((view) => {
                setDrafts(view.drafts);
                setError(null);
            })
            .catch((e) => setError(problemOf(e)));
    useEffect(() => {
        if (isAdmin()) void read();
    }, [version]);
    if (!isAdmin()) return <Note>{tr.workshop.adminOnly}</Note>;
    const pick = (id: string) => id !== linked.item && void mayLeave().then((ok) => ok && linked.open(id));
    const fresh = () => void mayLeave().then((ok) => ok && linked.close());
    // Variant Б of 19.12: with a draft open, the draft on top and the list behind it; without one, the list itself.
    const list = (rest: ComponentChildren) => (
        <DraftPicker drafts={drafts ?? []} open={linked.item ?? ''} onOpen={pick} onNew={fresh}>
            {rest}
        </DraftPicker>
    );
    return (
        <div class={`k-ide${linked.item ? '' : ' is-empty'}`}>
            {linked.item ? (
                <Workbench key={linked.item} id={linked.item} list={list} onClose={linked.close} onListChanged={() => void read()} />
            ) : (
                <>
                    <aside class="k-ide-side">
                        <DraftRows drafts={drafts ?? []} open={null} onOpen={pick} onNew={fresh} />
                    </aside>
                    <main class="k-ide-main k-ide-welcome">
                        {error && (
                            <Note tone="danger">
                                <span role="alert">{error}</span>
                            </Note>
                        )}
                        <DraftList rows={false} drafts={drafts ?? []} onOpen={(id) => linked.open(id)} onMade={(draft) => (void read(), linked.open(draft.id))} />
                        {(drafts?.length ?? 0) > 0 && <p class="k-sub k-ide-pick">{tr.workshop.idePick}</p>}
                        <Section title={tr.workshop.historyTitle}>
                            <p class="k-sub">{tr.workshop.historyAbout}</p>
                            <HistoryRoomLine titled />
                        </Section>
                    </main>
                </>
            )}
        </div>
    );
}
