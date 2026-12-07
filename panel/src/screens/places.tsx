// The settings of the former shell (a Turbo's own panel, a speaker's panel through this computer: answer 2 of
// docs/plans/one-interface.md) and the parts of the settings pages the one interface shares with it
// (docs/plans/one-interface.md, stage 8). The former shell keeps its list of pages and their addresses; its pages are
// the rebuilt ones: «Устройства», «Люди и доступ», «Оформление», «Обновления и копии», «История разговоров», «Для
// разработчиков».

import { useEffect, useState } from 'preact/hooks';

import {
    api,
    can,
    problemOf,
    type CatalogView,
    type DispatchKind,
    type DispatchNumbers,
    type OutboxJudge,
    type SenseStepNumbers,
    type ThinkingSettingsView,
    type ThinkingStats,
    type WorksExport,
    type WorksExportLevel,
} from '../api';
import { formatDate, formatNumber, tr } from '../i18n';
import { Done } from '../kit/areas/set-home';
import { Button, Field, Input, Note, Row, Section, Segments, TextArea, Toggle } from '../kit/parts';
import { usePanel } from '../shell/context';
import { setDevMode, setHiddenDevOptions, useDevMode, useHiddenDevOptions } from '../shell/dev';
import { WatchWidget } from './desk-widgets';
import { Updates } from './house';
import { VIA, VIA_LINK } from '../via';
import { useHomeStationName } from '../station-name';
import { JournalScreen } from './journal';
import { seconds } from './trip';
import { tokensShort } from './works';
import type { SettingsTab } from './mind';
import { AccessSections, LookSections } from './settings';
import { AppVoiceCard, TalkKeyChoice } from './voice-input';
import { useAppVoice } from '../voice/app-voice';


/** The links of the dashboard and the screens «в Мозг», «в Голос», «в Распознавание»: to their new places. */
export const settingsPlace = (place: SettingsTab): [string, string] => {
    switch (place) {
        case 'routes':
            return ['skills', 'routes'];
        case 'recognition':
            return ['settings', 'hearing'];
        case 'character':
            return ['character', 'page'];
        default:
            return ['character', place];
    }
};

/**
 * The computer's own ear where the computer is a Turbo of a speaker hub (27.11, the trial of main): «Микрофон» is the
 * hub-computer's page, so a Turbo had no key to change, no «слышит ли себя» and no switch of the strip. Shown while the
 * app has an ear.
 */
export function ComputerEar() {
    const voice = useAppVoice();
    if (!voice?.port) return null;
    return (
        <>
            <Section title={tr.voiceInput.appCardTitle}>
                <AppVoiceCard />
            </Section>
            <Section title={tr.voiceInput.keyTitle}>
                <TalkKeyChoice />
            </Section>
        </>
    );
}

/** «Люди и доступ» of the former settings: the same parts as the page of the one interface. */
export function AccessPage() {
    return <AccessSections />;
}

/** «Оформление» of the former settings: the language, the theme, the desk and «Пройти первые шаги». */
export function LookPage() {
    return <LookSections />;
}

/**
 * «Обновления и копии». In a Turbo's panel the speaker comes first (owner 17.11): its gateway is updated by this
 * computer, and its new version is here; below — this computer's own version, under its own name, so «Новых версий
 * нет» does not argue with it. In the home's window on a computer (`?via=`) the same: the speaker's gateway on top, the
 * computer below (owner 20.11: it gives the speaker only its own version, and a computer that lags must be seen where
 * the speaker asks for a new one).
 */
export function UpdatesPage() {
    const panel = usePanel();
    const homeName = useHomeStationName();
    // The speaker is updated by this computer; a hub over the link (a computer or a server) updates itself.
    const turbo = panel.role.role === 'helper' && !!panel.role.station && can('station.view');
    const name = panel.role.station?.name ?? homeName;
    return (
        <>
            {turbo && (
                <Section title={name ? tr.core.tabStation(name) : tr.core.tabStationNoName}>
                    <p class="k-sub">{tr.places.stationUpdatesLead}</p>
                    <WatchWidget />
                </Section>
            )}
            <Updates title={turbo ? tr.core.tabThisComputer : VIA && !VIA_LINK && name ? tr.core.tabStation(name) : undefined} />
            {VIA && <Updates own title={tr.core.tabThisComputer} />}
        </>
    );
}

export function HistoryPage() {
    const panel = usePanel();
    return <JournalScreen debug={panel.debug} catalog={panel.catalog} live={panel.feed.requests} stations={panel.stations} />;
}

/**
 * «Для разработчиков»: the switch of the third layer. It adds no dock cells and no list of shortcuts: the technical rows
 * appear in their own places (docs/plans/menu-scheme.md). Eight taps on «Для разработчиков» open the hidden options.
 */
export function DevPage() {
    const dev = useDevMode();
    const hidden = useHiddenDevOptions();
    return (
        <>
            <Section group>
                <Row title={tr.places.showDev} sub={tr.places.showDevAbout} end={<Toggle checked={dev} label={tr.places.devLayer} onChange={setDevMode} />} />
            </Section>
            {hidden && <HiddenDevOptions />}
            {hidden && <ThinkingOptions />}
            {hidden && <DispatchOptions />}
            {hidden && <ExportOptions />}
        </>
    );
}

/**
 * The export of the event log among the hidden options (docs/plans/course-and-lessons.md, section 6): on or off, the
 * collector's address, the level. Only on a computer, only for whoever may change the gateway's settings. The warning
 * about texts shows above the choice before it is saved.
 */
function ExportOptions() {
    const t = tr.places;
    const editable = can('settings.edit');
    const [view, setView] = useState<WorksExport | null>(null);
    const [on, setOn] = useState(false);
    const [url, setUrl] = useState('');
    const [level, setLevel] = useState<WorksExportLevel>('course');
    const [busy, setBusy] = useState(false);
    const [saved, setSaved] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const take = (next: WorksExport) => {
        setView(next);
        setOn(next.on);
        setUrl(next.url);
        setLevel(next.level);
    };
    useEffect(() => {
        if (!editable) return;
        let alive = true;
        // A station has no works: it answers 503, and the section stays hidden.
        api.worksExport()
            .then((next) => alive && take(next))
            .catch(() => undefined);
        return () => {
            alive = false;
        };
    }, []);
    if (!editable || !view) return null;
    const changed = on !== view.on || url.trim() !== view.url || level !== view.level;
    const save = async () => {
        setBusy(true);
        setProblem(null);
        setSaved(false);
        try {
            take(await api.setWorksExport({ on, url: url.trim(), level }));
            setSaved(true);
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(false);
        }
    };
    const levels = [
        { id: 'course' as const, label: t.exportCourse },
        { id: 'texts' as const, label: t.exportTexts },
    ];
    const sentAt = view.sentAt ? formatDate(view.sentAt, { timeStyle: 'short' }) : null;
    const status = !view.on ? undefined : view.error ? t.exportFailed(view.error) : sentAt ? t.exportSent(sentAt) : undefined;
    return (
        <Section title={t.exportTitle}>
            <p class="k-sub">{t.exportAbout}</p>
            {problem && <Note tone="danger">{problem}</Note>}
            <div class="k-group">
                <Row title={t.exportOn} sub={status} end={<Toggle checked={on} label={t.exportOn} disabled={busy} onChange={(next) => (setOn(next), setSaved(false))} />} />
            </div>
            <Field label={t.exportUrl} note={t.exportUrlNote}>
                {(id) => (
                    <Input
                        id={id}
                        type="url"
                        mono
                        value={url}
                        placeholder={t.exportUrlPlaceholder}
                        disabled={busy}
                        onInput={(event) => (setUrl((event.currentTarget as HTMLInputElement).value), setSaved(false))}
                    />
                )}
            </Field>
            {level === 'texts' ? <Note tone="warn">{t.exportTextsWarn}</Note> : <p class="k-sub">{t.exportCourseAbout}</p>}
            <Segments<WorksExportLevel> role="group" label={t.exportLevel} value={level} items={levels} onChange={(next) => (setLevel(next), setSaved(false))} />
            <div class="k-set-home-actions">
                <Button kind="dark" busy={busy} disabled={!changed || busy || (on && !url.trim())} onClick={() => void save()}>
                    {t.exportSave}
                </Button>
            </div>
            {saved && !changed && <Done>{t.exportSaved}</Done>}
        </Section>
    );
}

/**
 * The developer's hidden options (eight taps on «Для разработчиков»). «Показывать скрытые пакеты» is the gateway's
 * setting packages.show_hidden: packages the feeds keep hidden (`unlisted`) show in the catalog, among the characters
 * and by voice, from the main catalog, the stores and own sources. The admin changes it.
 */
function HiddenDevOptions() {
    const t = tr.places;
    const [view, setView] = useState<CatalogView | null>(null);
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    useEffect(() => {
        let alive = true;
        api.packagesCatalog()
            .then((next) => alive && setView(next))
            .catch((error) => alive && setProblem(problemOf(error)));
        return () => {
            alive = false;
        };
    }, []);
    const toggle = async (on: boolean) => {
        setBusy(true);
        setProblem(null);
        try {
            setView(await api.setShowHiddenPackages(on));
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(false);
        }
    };
    const shown = view?.packages.filter((entry) => entry.unlisted) ?? [];
    return (
        <Section title={t.hiddenTitle}>
            <div class="k-group">
                <Row
                    title={t.showHiddenPackages}
                    sub={t.showHiddenPackagesAbout}
                    end={<Toggle checked={!!view?.showHidden} label={t.showHiddenPackages} disabled={!view || busy || !can('settings.edit')} onChange={(on) => void toggle(on)} />}
                />
            </div>
            {view?.showHidden && <p class="k-sub">{shown.length ? t.hiddenPackagesNow(shown.map((entry) => entry.title).join(', ')) : t.hiddenPackagesNone}</p>}
            {problem && <Note tone="danger">{problem}</Note>}
            <div>
                <Button onClick={() => setHiddenDevOptions(false)}>{t.hiddenClose}</Button>
            </div>
        </Section>
    );
}

/** A share as words: «62 %»; none — a dash. */
const percent = (share: number | undefined): string => (share === undefined ? '—' : formatNumber(share, { style: 'percent', maximumFractionDigits: 0 }));

/**
 * «Мышление» among the hidden options (docs/plans/thinking.md, D5 and «Everything is a setting»): its setting `thinking`
 * as JSON and the numbers of the turns next to it. The setting is seen and changed by whoever may change the gateway's
 * settings, the numbers by whoever has the right to the journal. What is saved works from the next phrase; «Как было
 * по умолчанию» takes the setting away.
 */
function ThinkingOptions() {
    const t = tr.places;
    const editable = can('settings.edit');
    const numbers = can('journal.view');
    const [text, setText] = useState<string | null>(null);
    const [mark, setMark] = useState<string | undefined>(undefined);
    const [busy, setBusy] = useState(false);
    const [note, setNote] = useState<{ ok: boolean; text: string } | null>(null);
    const [stats, setStats] = useState<ThinkingStats | null>(null);
    const [statsProblem, setStatsProblem] = useState<string | null>(null);
    const show = (view: ThinkingSettingsView) => {
        setText(JSON.stringify(view.settings, null, 2));
        setMark(view.mark);
    };
    useEffect(() => {
        let alive = true;
        if (editable) {
            api.thinkingSettings()
                .then((view) => alive && show(view))
                .catch((error) => alive && setNote({ ok: false, text: problemOf(error) }));
        }
        if (numbers) {
            api.thinkingStats()
                .then((next) => alive && setStats(next))
                .catch((error) => alive && setStatsProblem(problemOf(error)));
        }
        return () => {
            alive = false;
        };
    }, []);
    // The gateway's answer is the setting as it works now: the field shows it whole, with the defaults.
    const apply = async (settings: Record<string, unknown>, done: string) => {
        setBusy(true);
        setNote(null);
        try {
            show(await api.setThinkingSettings(settings));
            setNote({ ok: true, text: done });
        } catch (error) {
            setNote({ ok: false, text: problemOf(error) });
        } finally {
            setBusy(false);
        }
    };
    const save = () => {
        let parsed: unknown;
        try {
            parsed = JSON.parse(text ?? '');
        } catch (error) {
            setNote({ ok: false, text: t.thinkingNotJson(error instanceof Error ? error.message : String(error)) });
            return;
        }
        // The setting is an object: `null` the gateway would take as «default», a list as a setting of defaults only.
        if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
            setNote({ ok: false, text: t.thinkingNotObject });
            return;
        }
        void apply(parsed as Record<string, unknown>, t.thinkingSaved);
    };
    if (!editable && !numbers) return null;
    const rows: Array<[string, string]> = stats
        ? [
              [t.thinkingTurns, formatNumber(stats.turns)],
              [t.thinkingFirstWord, stats.firstWordMs === undefined ? '—' : seconds(stats.firstWordMs)],
              [t.thinkingRounds, stats.rounds === undefined ? '—' : formatNumber(stats.rounds)],
              [t.thinkingCardTokens, stats.cardTokens === undefined ? '—' : tokensShort(stats.cardTokens)],
              [t.thinkingCache, percent(stats.cacheShare)],
              [t.thinkingShadowHit, percent(stats.hitRate)],
              [t.thinkingCut, percent(stats.cutShare)],
              [t.thinkingRepeated, percent(stats.repeatedShare)],
          ]
        : [];
    return (
        <>
            {editable && (
                <Section title={t.thinkingTitle} aside={mark}>
                    <p class="k-sub">{t.thinkingAbout}</p>
                    {text !== null ? (
                        <TextArea
                            class="k-set-home-code-field"
                            rows={Math.min(18, Math.max(6, text.split('\n').length))}
                            spellcheck={false}
                            autocapitalize="off"
                            autocomplete="off"
                            aria-label={t.thinkingField}
                            value={text}
                            onInput={(event) => setText((event.currentTarget as HTMLTextAreaElement).value)}
                        />
                    ) : (
                        !note && <p class="k-sub">{tr.common.loading}</p>
                    )}
                    <div class="k-set-home-actions">
                        <Button kind="dark" busy={busy} disabled={busy || text === null} onClick={save}>
                            {t.thinkingSave}
                        </Button>
                        <Button disabled={busy || text === null} onClick={() => void apply({}, t.thinkingReset)}>
                            {t.thinkingDefaults}
                        </Button>
                    </div>
                    {note && (note.ok ? <Done>{note.text}</Done> : <Note tone="danger">{note.text}</Note>)}
                </Section>
            )}
            {numbers && (
                <Section title={t.thinkingNumbers}>
                    {statsProblem ? (
                        <Note tone="danger">{statsProblem}</Note>
                    ) : !stats ? (
                        <p class="k-sub">{tr.common.loading}</p>
                    ) : (
                        <div class="k-group">
                            {rows.map(([label, value]) => (
                                <Row key={label} title={label} value={<span class="k-set-home-num">{value}</span>} />
                            ))}
                        </div>
                    )}
                </Section>
            )}
        </>
    );
}

/** A kind of pick by its name. */
function kindName(kind: DispatchKind): string {
    const t = tr.places;
    switch (kind) {
        case 'hands':
            return t.kindHands;
        case 'thinking':
            return t.kindThinking;
        case 'agent':
            return t.kindAgent;
        case 'system':
            return t.kindSystem;
        case 'app':
            return t.kindApp;
        case 'shape.desk':
            return t.kindShapeDesk;
        case 'shape.app':
            return t.kindShapeApp;
        case 'shape.service':
            return t.kindShapeService;
        default:
            return t.kindWorkshop;
    }
}

/** A value of «Чутьё»'s `shape` by its name; one this panel does not know, as the gateway wrote it. */
function shapeName(value: string): string {
    const t = tr.places;
    switch (value) {
        case 'words':
            return t.shapeWords;
        case 'card':
            return t.shapeCard;
        case 'widget':
            return t.shapeWidget;
        case 'desk':
            return t.kindShapeDesk;
        case 'app':
            return t.kindShapeApp;
        case 'service':
            return t.kindShapeService;
        case 'agent':
            return t.kindAgent;
        default:
            return value;
    }
}

/** A `shape.<value>` key of the full mode: its value. */
const shapeOfKind = (kind: DispatchKind): string | null => (kind.startsWith('shape.') ? kind.slice('shape.'.length) : null);

/** A model step of «Чутьё» by its question. */
function stepName(question: SenseStepNumbers['question']): string {
    const t = tr.places;
    switch (question) {
        case 'route':
            return t.stepRoute;
        case 'shape':
            return t.stepShape;
        case 'command':
            return t.stepCommand;
        default:
            return t.stepSpeak;
    }
}

/** The counts that are not zero, in words: «сам 4, спросил 5». */
const counted = (pairs: Array<[string, number]>): string =>
    pairs
        .filter(([, count]) => count > 0)
        .map(([label, count]) => `${label} ${formatNumber(count)}`)
        .join(', ');

const countCell = (count: number) => <span class="k-set-home-num">{formatNumber(count)}</span>;

/**
 * «Распределитель» and the judge among the hidden options (docs/plans/always-on.md, stage 10): the numbers of «Чутьё»'s
 * journal for the last 30 days, per language, and the switches to the full mode. «Распределитель»'s full mode is per
 * kind of pick: a noticeable pick sure enough is given away without the question «Агент может заняться этим в фоне и написать, когда закончит. Поручить?». The
 * judge's full mode drops what it keeps quiet, and «Журнал» still shows it. The numbers are for whoever has the right
 * to the journal, the switches for whoever may change the gateway's settings.
 */
function DispatchOptions() {
    const t = tr.places;
    const numbersSeen = can('journal.view');
    const editable = can('settings.edit');
    const [numbers, setNumbers] = useState<DispatchNumbers | null>(null);
    const [judge, setJudge] = useState<OutboxJudge | null>(null);
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    useEffect(() => {
        if (!numbersSeen) return;
        let alive = true;
        api.dispatchNumbers()
            .then((next) => alive && setNumbers(next))
            .catch((error) => alive && setProblem(problemOf(error)));
        api.outboxSettings()
            .then((next) => alive && setJudge(next.judge))
            .catch((error) => alive && setProblem(problemOf(error)));
        return () => {
            alive = false;
        };
    }, []);
    const change = async (work: () => Promise<void>) => {
        setBusy(true);
        setProblem(null);
        try {
            await work();
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(false);
        }
    };
    const setMode = (kind: DispatchKind, full: boolean) =>
        change(async () => {
            const changed = await api.setDispatchMode(kind, full ? 'full' : 'careful');
            setNumbers((now) => (now ? { ...now, kinds: now.kinds.map((entry) => (entry.kind === changed.kind ? changed : entry)) } : now));
        });
    const setJudgeFull = (full: boolean) => change(async () => setJudge((await api.setOutboxJudge(full ? 'full' : 'careful')).judge));
    if (!numbersSeen) return null;
    // The language goes into a row's title only when the journal has more than one.
    const languages = new Set([...(numbers?.route ?? []), ...(numbers?.speak ?? []), ...(numbers?.steps ?? [])].map((row) => row.lang));
    const titled = (title: string, lang: string) => (languages.size > 1 ? `${title} (${lang})` : title);
    const answered = (kind: DispatchKind) => {
        const shape = shapeOfKind(kind);
        let yes = 0;
        let no = 0;
        if (shape) {
            // The careful mode's question about a desk, an app or a service: its answers are counted per value.
            const row = numbers?.shape?.[shape];
            yes = row?.yes ?? 0;
            no = row?.no ?? 0;
        } else {
            const rows = numbers?.route.filter((row) => row.kind === kind) ?? [];
            yes = rows.reduce((sum, row) => sum + row.yes + row.always, 0);
            no = rows.reduce((sum, row) => sum + row.no, 0);
        }
        const of = yes + no;
        return of ? t.dispatchYes(yes, of, percent(yes / of)) : t.dispatchNoAnswers;
    };
    const shapes = Object.entries(numbers?.shape ?? {});
    const judgeNow = judge === 'off' ? t.judgeOff : judge === 'shadow' ? t.judgeShadow : judge === 'full' ? t.judgeFullNow : t.judgeCareful;
    const loading = !numbers && !problem && <p class="k-sub">{tr.common.loading}</p>;
    return (
        <>
            <Section title={t.dispatchTitle}>
                <p class="k-sub">{t.dispatchAbout}</p>
                {problem && <Note tone="danger">{problem}</Note>}
                {loading}
                {numbers && (
                    <div class="k-group">
                        {numbers.kinds.map(({ kind, mode }) => (
                            <Row
                                key={kind}
                                title={kindName(kind)}
                                sub={answered(kind)}
                                end={<Toggle checked={mode === 'full'} label={t.dispatchFull(kindName(kind))} disabled={!editable || busy} onChange={(on) => void setMode(kind, on)} />}
                            />
                        ))}
                    </div>
                )}
                {numbers && numbers.route.length > 0 && (
                    <div class="k-group">
                        {numbers.route.map((row) => (
                            <Row
                                key={`${row.lang}-${row.kind}`}
                                title={titled(kindName(row.kind), row.lang)}
                                value={countCell(row.picked)}
                                sub={counted([
                                    [t.pickActed, row.acted],
                                    [t.pickAsked, row.asked],
                                    [t.pickHint, row.hint],
                                    [t.pickDefault, row.default],
                                    [t.pickByWords, row.byWords],
                                    [t.pickByModel, row.byModel],
                                    [t.pickYes, row.yes],
                                    [t.pickAlways, row.always],
                                    [t.pickNo, row.no],
                                    [t.pickUnanswered, row.unanswered],
                                    [t.pickStopped, row.stopped],
                                ])}
                            />
                        ))}
                    </div>
                )}
                {shapes.length > 0 && (
                    <>
                        <p class="k-sub">{t.shapeAbout}</p>
                        <div class="k-group">
                            {shapes.map(([value, row]) => (
                                <Row
                                    key={value}
                                    title={shapeName(value)}
                                    value={countCell((row.atOnce ?? 0) + (row.asked ?? 0))}
                                    sub={counted([
                                        [t.pickActed, row.atOnce ?? 0],
                                        [t.pickAsked, row.asked ?? 0],
                                        [t.pickYes, row.yes ?? 0],
                                        [t.pickNo, row.no ?? 0],
                                    ])}
                                />
                            ))}
                        </div>
                    </>
                )}
            </Section>
            <Section title={t.judgeTitle}>
                <p class="k-sub">{t.judgeAbout}</p>
                <div class="k-group">
                    <Row
                        title={t.judgeFull}
                        sub={judge ? judgeNow : undefined}
                        end={<Toggle checked={judge === 'full'} label={t.judgeFull} disabled={!editable || busy || !judge} onChange={(on) => void setJudgeFull(on)} />}
                    />
                </div>
                {numbers?.speak.map((row) => (
                    <div class="k-group" key={row.lang}>
                        <Row
                            title={titled(t.judgeJudged, row.lang)}
                            value={countCell(row.judged)}
                            sub={counted([
                                [t.verdictSay, row.say],
                                [t.verdictLater, row.later],
                                [t.verdictMerge, row.merge],
                                [t.verdictQuiet, row.quiet],
                                [t.verdictNone, row.none],
                            ])}
                        />
                        <Row title={t.judgeQuiet} value={countCell(row.keptQuiet + row.dropped)} sub={t.judgeQuietSub(row.keptQuiet, row.dropped)} />
                        <Row title={t.judgePulledBack} value={countCell(row.pulledBack)} sub={row.pulledBackShare === null ? undefined : percent(row.pulledBackShare)} />
                        <Row title={t.judgeLater} value={countCell(row.held + row.merged)} />
                    </div>
                ))}
            </Section>
            {numbers && (
                <Section title={t.stepsTitle}>
                    <p class="k-sub">{t.stepsAbout}</p>
                    {numbers.steps.length ? (
                        <div class="k-group">
                            {numbers.steps.map((step) => {
                                const name = [stepName(step.question), step.by === 'small' ? t.stepSmall : t.stepModel];
                                if (step.shadow) name.push(t.stepShadow);
                                const time = (ms: number | null) => (ms === null ? '—' : ms < 1000 ? t.msShort(formatNumber(ms)) : seconds(ms));
                                const sub = [t.stepTimes(time(step.medianMs), time(step.p95Ms), step.answers)];
                                if (step.shadow) {
                                    if (step.compared) sub.push(t.stepCompared(step.agreed, step.compared));
                                    const missed = counted([
                                        [t.stepLate, step.late],
                                        [t.stepUnsure, step.unsure],
                                        [t.stepPassed, step.passed],
                                    ]);
                                    if (missed) sub.push(missed);
                                }
                                return <Row key={`${step.question}-${step.lang}-${step.by}-${step.shadow}`} title={titled(name.join(', '), step.lang)} sub={sub.join(', ')} />;
                            })}
                        </div>
                    ) : (
                        <p class="k-sub">{t.stepsNone}</p>
                    )}
                </Section>
            )}
        </>
    );
}
