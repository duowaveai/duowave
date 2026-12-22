// Окно установленного пакета (docs/plans/plugins.md, «Экран «Плагины» и три вида пакетов», этап 5): что с ним сейчас
// (работает, ошибка, выключен), его память против бюджета, вызовы и последняя ошибка, права и хосты, что он даёт
// шлюзу, его настройки — и кнопки по виду: системный не выключить и не удалить, встроенный — только выключить или
// сделать свою копию, свой — всё, включая «Открыть в мастерской». Шлюз проверяет каждое действие сам.
// Laid out with the kit (docs/plans/one-interface.md, stage 5; board `PcWindow`): the tabs «Обзор · Доступ ·
// Настройки · Версии» stay. The schedules of apps and the delayed commands are here too: «Список» shows them in a
// window of their own.

import { useEffect, useState } from 'preact/hooks';

import { ClockOffer, ClockSchedule, ClockTimerView, LaterCommandView, PackageOrigin, PackageView, MidiView, PluginFilesView, ScheduleJob, ScheduleSpec, ScheduleView, api, problemOf, sessionStore, can } from '../api';
import { formatNumber, language, locale, tr } from '../i18n';
import { dayTime } from '../kit/day-picture';
import { KClock, KPlay, KTrash } from '../kit/icons';
import { Button, Chip, ChipButton, Chips, DangerRow, IconButton, Note, State, Toggle } from '../kit/parts';
import { usePanel } from '../shell/context';
import { registeredPlugins } from '../shell/registry';
import { STARTING_SHORTCUTS, useDeskLayout } from '../shell/widgets';
import { timeAgo } from '../time';
import { SaveBar, Sheet, SkeletonRows, WinRow, WinSection } from '../ui/sheet';
import { AppIcon } from '../ui/app-icon';
import { SettingsFields } from '../ui/settings-fields';
import { useMicHold } from '../voice/phrases';
import { placeOf } from './catalog';
import { pluginMemoryLine } from './memory';
import { HistoryCard } from './history';
import { saveLabel } from '../via';
import { LinksBlock } from '../bus/links-block';
import { rightTitle } from '../bus/rights';
import { useMcpTitles } from '../bus/mcp-titles';
import { byMode } from '../words';
import '../kit/areas/apps.css';

/** Вид пакета по тому, откуда он, — на метке и в окне. */
export const ORIGIN_TITLES: Record<PackageOrigin, string> = {
    get system() {
        return tr.plugins.originSystem;
    },
    get bundled() {
        return tr.plugins.originBundled;
    },
    get user() {
        return tr.plugins.originUser;
    },
    get catalog() {
        return tr.plugins.originCatalog;
    },
};

const ORIGIN_RULES: Record<PackageOrigin, string> = {
    // Читается при отрисовке: в режиме «Микрофон» колонки нет.
    get system() {
        return byMode(tr.plugins.ruleSystemSpeaker, tr.plugins.ruleSystemOwn);
    },
    get bundled() {
        return tr.plugins.ruleBundled;
    },
    get user() {
        return tr.plugins.ruleUser;
    },
    get catalog() {
        return tr.plugins.ruleCatalog;
    },
};

/** Мегабайты одной цифрой после запятой: «2,1». */
const mb = (bytes: number): string => formatNumber(bytes / (1024 * 1024), { minimumFractionDigits: 1, maximumFractionDigits: 1 });

/** A word of the code (a right, a host, a tool): small and monospace. */
function Code({ children }: { children: string }) {
    return <span class="k-apps-code">{children}</span>;
}

/** Картинки плагина в его окне (этап 10): сколько их и сколько места. На компьютере предел у каждого плагина свой
 *  (budget.storageMb); на колонке предел общий на все плагины — показываем, сколько из него занято всеми вместе. */
function FilesLine({ id }: { id: string }) {
    const panel = usePanel();
    const [view, setView] = useState<PluginFilesView | null>(null);
    const [allBytes, setAllBytes] = useState<number | null>(null);
    useEffect(() => {
        api.packageFiles(id)
            .then((answer) => {
                setView(answer);
                if (answer.onStation)
                    api.pluginFilesSummary()
                        .then((summary) => setAllBytes(summary.bytes))
                        .catch(() => setAllBytes(null));
            })
            .catch(() => setView(null));
    }, [id, panel.version]);
    if (!view || view.files.length === 0) return null;
    return (
        <WinRow
            title={tr.plugins.filesLine(view.files.length, mb(view.bytes), view.onStation ? null : mb(view.limitBytes))}
            sub={view.onStation ? tr.plugins.filesStation(mb(view.limitBytes), allBytes != null ? mb(allBytes) : null) : undefined}
        />
    );
}

/** MIDI-клавиатура приложения (docs/plans/midi.md): слушает ли её приложение сейчас и где. Клавиатура открыта, только
 *  пока открыто окно или виджет приложения; вне дома её не слышно. */
function MidiLine({ id }: { id: string }) {
    const panel = usePanel();
    const [view, setView] = useState<MidiView | null>(null);
    useEffect(() => {
        api.midi()
            .then(setView)
            .catch(() => setView(null));
    }, [id, panel.version]);
    if (!view) return null;
    if (!view.available) return <WinRow title="MIDI" sub={tr.plugins.midiUnavailable(view.why ?? tr.plugins.midiNone)} />;
    const listening = view.listeners.filter((listener) => listener.package === id);
    const where = (zone: string): string => (zone === 'local' ? tr.plugins.zoneLocal : zone === 'home' ? tr.plugins.zoneHome : tr.plugins.zoneAway);
    return (
        <WinRow
            title="MIDI"
            sub={listening.length > 0
                ? tr.plugins.midiListening(
                      [...new Set(listening.flatMap((listener) => listener.devices))].join(', '),
                      [...new Set(listening.map((listener) => where(listener.zone)))].join(', '),
                  )
                : view.devices.length > 0
                  ? tr.plugins.midiIdle(view.devices.map((device) => device.name).join(', '))
                  : tr.plugins.midiNotConnected}
        />
    );
}

/** Право словами — одна функция на весь пульт (bus/rights.ts). */
export const permissionTitle = rightTitle;

const isAdmin = (): boolean => can('plugins.manage') && sessionStore.get()?.role === 'admin';

/** What a press said: done (calm) or failed (red). */
export function SaidLine({ said }: { said: { ok: boolean; text: string } | null }) {
    if (!said) return null;
    return (
        <p class={`k-small${said.ok ? '' : ' k-apps-bad'}`} role={said.ok ? 'status' : 'alert'}>
            {said.text}
        </p>
    );
}

/**
 * Настройки приложения из манифеста (строка, выбор, число, да/нет, секрет): поля — во вкладке «Настройки», а
 * «Сохранить» — в нижней полосе окна (SaveBar), только когда что-то изменили.
 */
function useSettingsForm(entry: PackageView, onSaved: (view: PackageView) => void) {
    const fields = entry.settings ?? [];
    const initial = (): Record<string, unknown> => Object.fromEntries(fields.map((field) => [field.key, field.value ?? field.default ?? null]));
    const [values, setValues] = useState<Record<string, unknown>>(initial);
    const [busy, setBusy] = useState(false);
    const [note, setNote] = useState<{ ok: boolean; text: string } | null>(null);
    // Пока открыто поле личного, микрофон пульта выключен: ключ вслух не называют.
    const [privateOpen, setPrivateOpen] = useState(false);
    useMicHold(privateOpen);
    useEffect(() => setValues(initial()), [entry.id, entry.version]);
    const dirty = fields.length > 0 && JSON.stringify(values) !== JSON.stringify(initial());
    const save = async () => {
        setBusy(true);
        setNote(null);
        try {
            onSaved(await api.setPackageSettings(entry.id, values));
            setNote({ ok: true, text: tr.plugins.saved });
        } catch (e) {
            setNote({ ok: false, text: problemOf(e) });
        } finally {
            setBusy(false);
        }
    };
    const form =
        fields.length === 0 ? (
            <p class="k-text">{tr.plugins.noSettings}</p>
        ) : (
            <div class="k-apps-stack">
                <SettingsFields fields={fields} values={values} busy={busy} onChange={(next) => (setNote(null), setValues(next))} onPrivate={setPrivateOpen} />
                <SaidLine said={note} />
            </div>
        );
    return { has: fields.length > 0, form, dirty, busy, save, revert: () => setValues(initial()) };
}

/** Время колонки из её ISO-строки: «13.11 в 07:30». */
function stationTime(iso: string): string {
    return tr.plugins.stationTime(`${iso.slice(8, 10)}.${iso.slice(5, 7)}`, iso.slice(11, 16));
}

/** Срок словами: «по будням в 07:30», «каждые 2 ч с 09:00 до 21:00», «один раз». */
export function scheduleWords(spec: ScheduleSpec): string {
    if (spec.type === 'at') {
        const days =
            spec.days === 'daily'
                ? tr.plugins.daysDaily
                : spec.days === 'weekdays'
                  ? tr.plugins.daysWeekdays
                  : spec.days === 'weekends'
                    ? tr.plugins.daysWeekends
                    : spec.days.on.map((day) => tr.plugins.weekdays[day]).join(', ');
        return tr.plugins.atTime(days, spec.at.startsWith('{') ? tr.plugins.timeFromSettings : spec.at);
    }
    if (spec.type === 'every') {
        const every = spec.minutes % 60 === 0 ? tr.plugins.everyHours(spec.minutes / 60) : tr.plugins.everyMinutes(spec.minutes);
        return tr.plugins.everyRange(every, spec.from, spec.to);
    }
    return tr.plugins.once;
}

/** Can the app keep a schedule: the right of the bus or the former one. */
export const keepsSchedule = (entry: Pick<PackageView, 'permissions'>): boolean =>
    entry.permissions.includes('call:system/schedule') || entry.permissions.includes('schedule');

/** Расписание плагина (docs/plans/plugin-schedules.md, этап 3): ритмы манифеста и задачи из кода — когда, следующий
 *  срок, чем кончился прошлый раз; администратор запускает сейчас, ставит на паузу и снимает задачи из кода. */
export function ScheduleBlock({ id, admin, title }: { id: string; admin: boolean; title?: string }) {
    const panel = usePanel();
    // undefined — читается (место держит скелет), null — не прочиталось или задач нет.
    const [view, setView] = useState<ScheduleView | null | undefined>(undefined);
    const [busy, setBusy] = useState<string | null>(null);
    const [note, setNote] = useState<{ ok: boolean; text: string } | null>(null);
    useEffect(() => {
        let alive = true;
        api.packageSchedule(id)
            .then((answer) => alive && setView(answer))
            .catch(() => alive && setView((was) => (was === undefined ? null : was)));
        return () => {
            alive = false;
        };
    }, [id, panel.version]);
    const heading = title ?? tr.plugins.schedule;
    if (view === undefined)
        return (
            <WinSection title={heading}>
                <SkeletonRows rows={1} />
            </WinSection>
        );
    if (!view || view.jobs.length === 0) return null;
    const act = async (what: string, action: () => Promise<ScheduleView | { outcome: string }>) => {
        setBusy(what);
        setNote(null);
        try {
            const answer = await action();
            if ('jobs' in answer) setView(answer);
            else {
                setNote({ ok: true, text: answer.outcome || tr.plugins.done });
                setView(await api.packageSchedule(id));
            }
        } catch (e) {
            setNote({ ok: false, text: problemOf(e) });
        } finally {
            setBusy(null);
        }
    };
    return (
        <WinSection title={heading} aside={!view.on ? tr.plugins.schedulesOff : undefined}>
            <div class="k-group">
                {view.jobs.map((job) => (
                    <TimedRow
                        key={job.id}
                        title={job.title}
                        next={job.paused ? null : job.next}
                        rhythm={[scheduleWords(job.spec), job.say ? tr.plugins.willSay(job.say) : null].filter(Boolean).join(' · ')}
                        about={[job.source === 'code' ? tr.plugins.fromCode : null, job.last ? tr.plugins.lastTime(job.last.outcome) : null].filter(Boolean).join(' · ')}
                        problem={job.problem}
                        on={!job.paused}
                        busy={busy}
                        id={job.id}
                        onSwitch={admin ? () => act(`switch:${job.id}`, () => api.pauseScheduleJob(id, job.id, !job.paused)) : undefined}
                        onRun={admin ? () => act(`run:${job.id}`, () => api.runScheduleJob(id, job.id)) : undefined}
                        onRemove={admin && job.source === 'code' ? () => act(`remove:${job.id}`, () => api.removeScheduleJob(id, job.id)) : undefined}
                    />
                ))}
            </div>
            <SaidLine said={note} />
        </WinSection>
    );
}

/** Выключатель «Расписания приложений» (этап 3): все ритмы и задачи разом; сами задачи остаются. Видит тот, кто видит
 *  подключения, меняет администратор. */
export function SchedulesSwitchLine() {
    const panel = usePanel();
    const [state, setState] = useState<{ on: boolean; allowed: boolean } | null>(null);
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    useEffect(() => {
        api.schedulesSwitch()
            .then(setState)
            .catch(() => setState(null));
    }, [panel.version]);
    if (!state) return null;
    if (!state.allowed) return <Note>{tr.plugins.schedulesEnvOff}</Note>;
    const flip = async (on: boolean) => {
        setBusy(true);
        setError(null);
        try {
            setState(await api.setSchedulesSwitch(on));
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    return (
        <WinSection group>
            <WinRow title={tr.plugins.schedulesTitle} sub={error ?? (state.on ? tr.plugins.schedulesOn : tr.plugins.schedulesOffShort)}>
                <Toggle checked={state.on} label={tr.plugins.schedulesTitle} disabled={!isAdmin()} busy={busy} onChange={(on) => void flip(on)} />
            </WinRow>
        </WinSection>
    );
}

/** The delayed commands («через 10 минут выключи свет», этап 9) the home keeps now; none, nothing. */
export function useLaterCommands(): { commands: LaterCommandView[]; reload: () => Promise<void> } {
    const panel = usePanel();
    const [commands, setCommands] = useState<LaterCommandView[]>([]);
    const reload = () =>
        api.laterCommands()
            .then(setCommands)
            .catch(() => setCommands([]));
    useEffect(() => {
        void reload();
    }, [panel.version]);
    return { commands, reload };
}

/** When a delayed command runs: «30.11, 14:32». */
export const laterWhen = (at: number): string => new Date(at).toLocaleString(locale(), { day: '2-digit', month: '2-digit', hour: '2-digit', minute: '2-digit' });

/** Отложенные команды: что и когда, «Снять». Нет ни одной — ничего. */
export function LaterLine({ later }: { later: { commands: LaterCommandView[]; reload: () => Promise<void> } }) {
    const [busy, setBusy] = useState<string | null>(null);
    const [error, setError] = useState<string | null>(null);
    if (later.commands.length === 0) return null;
    const cancel = async (id: string) => {
        setBusy(id);
        setError(null);
        try {
            await api.cancelLaterCommand(id);
            await later.reload();
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(null);
        }
    };
    return (
        <WinSection title={tr.plugins.laterTitle}>
            <div class="k-group">
                {later.commands.map((command) => (
                    <WinRow key={command.id} title={`«${command.command}»`} sub={laterWhen(command.at)}>
                        <Button size="sm" busy={busy === command.id} disabled={!!busy} onClick={() => void cancel(command.id)}>
                            {tr.plugins.removeJob}
                        </Button>
                    </WinRow>
                ))}
            </div>
            {error && <SaidLine said={{ ok: false, text: error }} />}
        </WinSection>
    );
}

/** «Расписание» as one list (docs/plans/always-on.md, section 13): the clock's lines the caller sees and the tasks
 *  offered to them. The apps' rhythms and the delayed commands keep their own blocks, with their own buttons. */
export function useClockSchedule(): { lines: ClockTimerView[]; offers: ClockOffer[]; reload: () => Promise<void> } {
    const panel = usePanel();
    const [schedule, setSchedule] = useState<ClockSchedule>({ timers: [], offers: [] });
    const reload = () =>
        api.clockSchedule()
            .then(setSchedule)
            .catch(() => setSchedule({ timers: [], offers: [] }));
    useEffect(() => {
        void reload();
    }, [panel.version]);
    const lines = schedule.timers.filter((timer) => timer.by !== 'app' && timer.by !== 'device');
    return { lines, offers: schedule.offers, reload };
}

/** Who set a line, in words. */
const setBy = (by: string): string =>
    by === 'agent' ? tr.plugins.byAgent : by === 'thinking' ? tr.plugins.byThinking : by === 'person' ? tr.plugins.byPerson : tr.plugins.bySystem;

/** A line «Запустить сейчас» runs from here: a watch, a regular task, a once; an app's rhythm runs by its app, a
 *  delayed command by its device. */
const runsHere = (timer: ClockTimerView): boolean => timer.by !== 'app' && timer.by !== 'device';

/** What is done by the clock, one row (owner, 22.12: «все красиво сверстать»): when it comes next as a small calendar
 *  leaf, its name and rhythm, who set it and how it went, and at the end «Запустить сейчас», «Удалить» and its switch. */
function TimedRow({
    id,
    title,
    next,
    rhythm,
    about,
    problem,
    on,
    busy,
    onSwitch,
    onRun,
    onRemove,
}: {
    id: string;
    title: string;
    /** `2026-12-04 07:30` or an ISO time on the home's clock; none: it is off or waits for nothing. */
    next?: string | null;
    rhythm: string;
    about: string;
    problem?: string | null;
    on: boolean;
    /** What the list does now, `<action>:<id>`. */
    busy: string | null;
    onSwitch?: () => Promise<void>;
    onRun?: () => Promise<void>;
    onRemove?: () => Promise<void>;
}) {
    const at = /^(\d{4}-\d{2}-\d{2})[T ](\d{2}):(\d{2})/.exec(next ?? '');
    return (
        <div class={`k-row k-timed${on ? '' : ' is-off'}`}>
            <span class="k-timed-leaf" aria-label={at ? tr.plugins.nextAt(stationTime(next!)) : undefined} role={at ? 'img' : undefined}>
                {at ? (
                    <>
                        <b>{dayTime(Number(at[2]) * 60 + Number(at[3]))}</b>
                        <span>{new Date(`${at[1]}T00:00:00Z`).toLocaleDateString(locale(), { day: 'numeric', month: 'short', timeZone: 'UTC' })}</span>
                    </>
                ) : (
                    <KClock size={18} />
                )}
            </span>
            <span class="k-row-main">
                <span class="k-row-t">{title}</span>
                <span class="k-row-s">{rhythm}</span>
                {about && <span class="k-row-note">{about}</span>}
                {problem && (
                    <span class="k-row-s k-apps-bad" role="alert">
                        {problem}
                    </span>
                )}
            </span>
            <span class="k-row-end">
                {onRun && <IconButton kind="plain" icon={KPlay} label={`${tr.plugins.runNow}: ${title}`} title={tr.plugins.runNow} disabled={!!busy} aria-busy={busy === `run:${id}`} onClick={() => void onRun()} />}
                {onRemove && <IconButton kind="plain" icon={KTrash} label={`${tr.plugins.remove}: ${title}`} title={tr.plugins.remove} disabled={!!busy} aria-busy={busy === `remove:${id}`} onClick={() => void onRemove()} />}
                {onSwitch ? <Toggle checked={on} label={title} disabled={!!busy} busy={busy === `switch:${id}`} onChange={() => void onSwitch()} /> : !on && <State tone="off">{tr.plugins.off}</State>}
            </span>
        </div>
    );
}

/** The clock's own lines, and the offered tasks below them, with «Включить». */
export function ClockLines({ clock }: { clock: { lines: ClockTimerView[]; offers: ClockOffer[]; reload: () => Promise<void> } }) {
    const [busy, setBusy] = useState<string | null>(null);
    const [error, setError] = useState<string | null>(null);
    if (clock.lines.length === 0 && clock.offers.length === 0) return null;
    const act = async (what: string, action: () => Promise<unknown>) => {
        setBusy(what);
        setError(null);
        try {
            await action();
            await clock.reload();
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(null);
        }
    };
    return (
        <>
            {clock.lines.length > 0 && (
                <WinSection title={tr.plugins.clockTitle}>
                    <div class="k-group">
                        {clock.lines.map((timer) => (
                            <TimedRow
                                key={timer.id}
                                id={timer.id}
                                title={timer.title || timer.task}
                                next={timer.enabled ? timer.next : null}
                                rhythm={timer.rhythm}
                                about={[setBy(timer.by), timer.kind === 'watch' ? tr.plugins.watch : null, timer.last ? tr.plugins.lastTime(timer.last) : null].filter(Boolean).join(' · ')}
                                on={timer.enabled}
                                busy={busy}
                                onSwitch={() => act(`switch:${timer.id}`, () => api.switchClockTimer(timer.id, !timer.enabled))}
                                onRun={timer.enabled && runsHere(timer) ? () => act(`run:${timer.id}`, () => api.runClockTimer(timer.id)) : undefined}
                                onRemove={() => act(`remove:${timer.id}`, () => api.removeClockTimer(timer.id))}
                            />
                        ))}
                    </div>
                </WinSection>
            )}
            {clock.offers.length > 0 && (
                <WinSection title={tr.plugins.offersTitle}>
                    <div class="k-group">
                        {clock.offers.map((offer) => (
                            <WinRow key={offer.id} title={offer.title} sub={`${offer.rhythm}. ${offer.task}`}>
                                <Button size="sm" disabled={!!busy} busy={busy === `take:${offer.id}`} onClick={() => void act(`take:${offer.id}`, () => api.takeClockOffer(offer.id))}>
                                    {tr.plugins.turnOn}
                                </Button>
                            </WinRow>
                        ))}
                    </div>
                </WinSection>
            )}
            {error && <SaidLine said={{ ok: false, text: error }} />}
        </>
    );
}

/** Раздел (окно) приложения в пульте — его открывают со страницы приложения и ярлыком; нет окна — null. */
export function appSectionOf(id: string): string | null {
    const plugin = registeredPlugins().find((entry) => entry.id === id || entry.id === `package.${id}`);
    return (plugin?.sections?.find((section) => section.nav !== 'link') ?? plugin?.sections?.[0])?.id ?? null;
}

/** Вкладки окна приложения. */
type AppTab = 'overview' | 'access' | 'settings' | 'versions';

/** Пояснение словами без ведущих « — », «: » и скобок: строки сделаны для продолжения фразы. */
const bare = (text: string): string => text.replace(/^[\s—:(]+/, '').replace(/\)$/, '');

/**
 * Окно установленного пакета (холст «Окна DuoWave», владелец 17.11): шапка — значок, имя и метки (состояние, откуда,
 * где, версия), редкое — за «⋯». Вкладки: «Обзор» — что это, что сказать, что даёт, состояние, «Опасное»; «Доступ» —
 * права, адреса, ОЗУ, картинки и связи; «Настройки» — поля, «Сохранить» снизу; «Версии» — история. Главная кнопка одна,
 * внизу справа, тёмная: «Включить», «Обновить» или «Открыть».
 */
export function InstalledPackageSheet({
    entry,
    onClose,
    onChanged,
    onRemove,
    update,
}: {
    entry: PackageView;
    onClose: () => void;
    /** После действия: экран перечитывает список. */
    onChanged: () => void;
    /** Удаление — общим путём экрана пакетов (спрашивает подтверждение). */
    onRemove: (entry: PackageView) => void;
    /** В каталоге есть новая версия: «Обновить» — общим путём экрана пакетов. */
    update?: { busy: boolean; run: () => void };
}) {
    const panel = usePanel();
    const [view, setView] = useState<PackageView>(entry);
    const [busy, setBusy] = useState<string | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [tab, setTab] = useState<AppTab>('overview');
    const [allPhrases, setAllPhrases] = useState(false);
    useEffect(() => setView(entry), [entry]);
    const kind = view.kind ?? 'plugin';
    // Приложение (своя программа рядом со шлюзом) ведёт себя как плагин: включается, работает, пишет журнал.
    const runs = kind === 'plugin' || kind === 'app';
    const origin: PackageOrigin = view.origin ?? (view.source === 'catalog' ? 'catalog' : 'user');
    const admin = isAdmin();
    const run = async (what: string, action: () => Promise<PackageView | void>) => {
        setBusy(what);
        setError(null);
        try {
            const next = await action();
            if (next) setView(next);
            onChanged();
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(null);
        }
    };
    const settings = useSettingsForm(view, (next) => {
        setView(next);
        onChanged();
    });
    const memory = pluginMemoryLine(view);
    const contributes = view.contributes;
    const section = appSectionOf(view.id);
    // «Ярлык на столе» (docs/plans/menu-scheme.md): ярлыки — в раскладке стола, она на шлюзе. Переключатель — только
    // когда лента ярлыков включена в настройках.
    const [desk, deskDo] = useDeskLayout(panel.role.role);
    const shortcuts = desk.shortcuts ?? STARTING_SHORTCUTS;
    const pinned = shortcuts.includes(view.id);
    const hosts = view.permissions.filter((permission) => permission.startsWith('net:')).map((host) => host.slice(4));
    const rights = view.permissions.filter((permission) => !permission.startsWith('net:'));
    useMcpTitles(rights);
    const forkable = admin && (origin === 'bundled' || origin === 'catalog') && (kind === 'plugin' || kind === 'theme');
    const editable = admin && (view.editable ?? origin === 'user') && (kind === 'plugin' || kind === 'theme');
    const canDisable = admin && runs && view.enabled && (view.canDisable ?? true);
    const removable = admin && (view.removable ?? origin !== 'bundled') && origin !== 'system';
    const open = section && view.enabled ? () => (onClose(), panel.go(section)) : null;

    const tabs: Array<{ id: AppTab; label: string }> = [
        { id: 'overview', label: tr.plugins.tabOverview },
        ...(runs || view.permissions.length > 0 ? [{ id: 'access' as const, label: tr.plugins.tabAccess }] : []),
        ...(admin && runs && settings.has ? [{ id: 'settings' as const, label: tr.plugins.tabSettings }] : []),
        ...(admin && origin !== 'system' ? [{ id: 'versions' as const, label: tr.plugins.tabVersions }] : []),
    ];
    const shown = tabs.some((entry) => entry.id === tab) ? tab : 'overview';

    const menu = [
        ...(runs && view.enabled && admin ? [{ label: tr.plugins.reload, disabled: !!busy, act: () => void run('reload', () => api.reloadPackage(view.id)) }] : []),
        ...(editable ? [{ label: tr.plugins.openWorkshop, act: () => (onClose(), panel.go('skills', 'workshop', view.id)) }] : []),
        ...(forkable
            ? [
                  {
                      label: tr.plugins.fork,
                      disabled: !!busy,
                      act: () =>
                          void run('fork', async () => {
                              const copy = await api.forkPackage(view.id);
                              onClose();
                              panel.go('skills', 'workshop', copy.id);
                          }),
                  },
              ]
            : []),
    ];

    const state = !runs ? null : view.problem ? (
        <State tone="danger">{tr.plugins.stateProblem}</State>
    ) : view.enabled ? (
        <State tone="ok">{tr.plugins.stateOn}</State>
    ) : (
        <State tone="off">{tr.plugins.stateOff}</State>
    );
    const meta = (
        <>
            {state}
            <Chip>{ORIGIN_TITLES[origin]}</Chip>
            <Chip>{placeOf(kind, view.runtime, view.runs, view.place)}</Chip>
            {view.version && <Chip>{view.version}</Chip>}
        </>
    );

    // Нижняя полоса: на «Настройках» — «Сохранить», когда изменили; иначе — одно главное действие.
    const footer =
        shown === 'settings' ? (
            settings.dirty || settings.busy ? (
                <SaveBar dirty={settings.dirty} busy={settings.busy} saveLabel={saveLabel()} onRevert={settings.revert} onSave={() => void settings.save()} />
            ) : undefined
        ) : admin && runs && !view.enabled && (view.canDisable ?? true) ? (
            <>
                <span class="k-win-grow" />
                <Button kind="dark" busy={busy === 'toggle'} disabled={!!busy} onClick={() => void run('toggle', () => api.enablePackage(view.id))}>
                    {tr.plugins.turnOn}
                </Button>
            </>
        ) : update ? (
            <>
                <span class="k-win-grow" />
                {open && <Button onClick={open}>{tr.magicplace.open}</Button>}
                <Button kind="accent" busy={update.busy} onClick={update.run}>
                    {tr.magicplace.update}
                </Button>
            </>
        ) : open ? (
            <>
                <span class="k-win-grow" />
                <Button kind="dark" onClick={open}>
                    {tr.magicplace.open}
                </Button>
            </>
        ) : undefined;

    // Фразы как их говорят: «какая погода {when}» → «какая погода …»; одинаковые после этого — одной меткой.
    const phrases = [...new Set((contributes?.phrases ?? []).map((phrase) => phrase.replace(/\{[^}]+\}/g, '…')))];
    // «N more» opens the rest in place: it was a plain chip that did nothing (owner's hand check 01.12).
    const shownPhrases = allPhrases ? phrases : phrases.slice(0, 8);
    const gives = contributes && runs && (contributes.tools.length > 0 || contributes.media.length > 0 || contributes.events.length > 0 || contributes.panel);
    const panelWords = !contributes?.panel
        ? ''
        : view.panelModule
          ? origin === 'system' || origin === 'bundled'
              ? ''
              : bare(tr.plugins.panelOwnWindow)
          : view.enabled
            ? bare(tr.plugins.panelCards)
            : bare(tr.plugins.panelWhenOn);
    const status = runs && (view.lastCallAt || view.problem || view.lastError || view.offFor);
    const where = view.runs.length > 0 ? view.runs.map((place) => ({ pc: tr.plugins.runsPc, station: tr.plugins.runsStation, stationServer: tr.plugins.runsStationServer })[place] ?? place).join(', ') : null;

    return (
        <Sheet
            title={view.title}
            icon={<AppIcon id={view.id} title={view.title} size={44} />}
            meta={meta}
            menu={menu}
            tabs={tabs}
            tab={shown}
            onTab={setTab}
            onClose={onClose}
            footer={footer}
        >
            {error && <Note tone="danger">{error}</Note>}
            {shown === 'overview' && (
                <>
                    {view.description && <p class="k-text">{view.description}</p>}
                    {admin && runs && !view.enabled && (view.canDisable ?? true) && <Note>{tr.plugins.offNote}</Note>}
                    {runs && phrases.length > 0 && (
                        // An app's phrases are heard in its own language: Russian ones under an English interface say so
                        // (owner's hand check 01.12). An app brings phrases of another language with its own package.
                        <WinSection title={language() !== 'ru' && phrases.some((phrase) => /[а-яё]/i.test(phrase)) ? tr.plugins.sayTitleRussian : tr.plugins.sayTitle}>
                            <Chips>
                                {shownPhrases.map((phrase) => (
                                    <Chip key={phrase} tone="outline">
                                        {phrase}
                                    </Chip>
                                ))}
                                {phrases.length > 8 && !allPhrases && <ChipButton onClick={() => setAllPhrases(true)}>{tr.plugins.phrasesMore(phrases.length - 8)}</ChipButton>}
                            </Chips>
                        </WinSection>
                    )}
                    {(gives || (runs && view.enabled && desk.shortcutsBar)) && (
                        <WinSection title={tr.plugins.contributes} group>
                            {contributes && runs && contributes.tools.length > 0 && (
                                <div class="k-row is-top">
                                    <span class="k-row-main">
                                        <span class="k-row-t">{tr.plugins.toolsTitle}</span>
                                        <span class="k-row-s">{tr.plugins.toolsAbout}</span>
                                        <span class="k-apps-codes">
                                            {contributes.tools.map((tool) => (
                                                <Code key={tool}>{tool}</Code>
                                            ))}
                                        </span>
                                    </span>
                                </div>
                            )}
                            {contributes && runs && contributes.media.length > 0 && <WinRow title={tr.plugins.sourcesTitle} sub={contributes.media.join(', ')} />}
                            {contributes && runs && contributes.events.length > 0 && (
                                <div class="k-row is-top">
                                    <span class="k-row-main">
                                        <span class="k-row-t">{tr.plugins.eventsTitle}</span>
                                        <span class="k-apps-codes">
                                            {contributes.events.map((event) => (
                                                <Code key={event}>{event}</Code>
                                            ))}
                                        </span>
                                    </span>
                                </div>
                            )}
                            {contributes?.panel && runs && <WinRow title={tr.plugins.panelPart} sub={panelWords || undefined} />}
                            {runs && view.enabled && desk.shortcutsBar && (
                                <WinRow title={tr.desk.shortcutOnDesk} sub={tr.desk.shortcutOnDeskAbout}>
                                    <Toggle
                                        checked={pinned}
                                        label={tr.desk.shortcutOnDesk}
                                        onChange={(on) => deskDo.shortcuts(on ? [...shortcuts.filter((id) => id !== view.id), view.id] : shortcuts.filter((id) => id !== view.id))}
                                    />
                                </WinRow>
                            )}
                        </WinSection>
                    )}
                    {runs && keepsSchedule(view) && <ScheduleBlock id={view.id} admin={admin} />}
                    {status && (
                        <WinSection title={tr.plugins.statusTitle} group>
                            {view.offFor && !view.enabled && (
                                <div class="k-row">
                                    <span class="k-row-s">{tr.plugins.offFor(view.offFor)}</span>
                                </div>
                            )}
                            {view.problem && (
                                <div class="k-row">
                                    <span class="k-row-s k-apps-bad" role="alert">
                                        {view.problem}
                                    </span>
                                </div>
                            )}
                            {view.lastError && (
                                <div class="k-row">
                                    <span class="k-row-s k-apps-bad">{tr.plugins.lastError(timeAgo(view.lastError.at), view.lastError.message)}</span>
                                </div>
                            )}
                            {view.lastCallAt && (
                                <div class="k-row">
                                    <span class="k-row-s">{tr.plugins.lastCall(timeAgo(view.lastCallAt))}</span>
                                </div>
                            )}
                        </WinSection>
                    )}
                    {(where || view.runsAt) && (
                        <WinSection title={tr.plugins.whereTitle} group>
                            <WinRow
                                title={where ?? ''}
                                sub={view.runsAt === 'home' ? tr.plugins.runsAtHome : view.runsAt === 'here' ? tr.plugins.runsAtHere : undefined}
                            />
                            {/* Турбо не поставил код этой версии (20.11): виден сразу, не только когда вызов не прошёл. */}
                            {view.turbo && (
                                <div class="k-row">
                                    <span class="k-row-s k-apps-bad" role="alert">
                                        {tr.plugins.turboRefused(view.turbo)}
                                    </span>
                                </div>
                            )}
                        </WinSection>
                    )}
                    {(canDisable || removable) && (
                        <WinSection title={tr.ui.danger} group>
                            {canDisable && (
                                <DangerRow disabled={!!busy} onClick={() => void run('toggle', () => api.disablePackage(view.id))}>
                                    {tr.apps.turnOffRow(view.title)}
                                </DangerRow>
                            )}
                            {removable && (
                                <DangerRow disabled={!!busy} onClick={() => onRemove(view)}>
                                    {tr.apps.removeRow(view.title)}
                                </DangerRow>
                            )}
                        </WinSection>
                    )}
                    <p class="k-small">{ORIGIN_RULES[origin]}</p>
                    {!admin && runs && <p class="k-small">{tr.plugins.adminOnly}</p>}
                </>
            )}
            {shown === 'access' && (
                <>
                    <WinSection title={tr.plugins.takesTitle} group>
                        {rights.map((right) => (
                            <WinRow key={right} title={permissionTitle(right)}>
                                <Code>{right}</Code>
                            </WinRow>
                        ))}
                        {hosts.length > 0 && (
                            <div class="k-row is-top">
                                <span class="k-row-main">
                                    <span class="k-row-t">{tr.plugins.internetTitle}</span>
                                    <span class="k-row-s">{tr.plugins.internetAbout}</span>
                                    <span class="k-apps-codes">
                                        {hosts.map((host) => (
                                            <Code key={host}>{host}</Code>
                                        ))}
                                    </span>
                                </span>
                            </div>
                        )}
                        {memory && runs && <WinRow title={memory} />}
                        {runs && <FilesLine id={view.id} />}
                        {runs && view.permissions.includes('listen:device/midi') && <MidiLine id={view.id} />}
                        {view.permissions.length === 0 && !memory && <WinRow title={tr.ui.rightsNoneHome} />}
                    </WinSection>
                    {admin && runs && view.enabled && <LinksBlock id={view.id} />}
                </>
            )}
            {shown === 'settings' && settings.form}
            {shown === 'versions' && admin && (
                <HistoryCard
                    id={view.id}
                    mode="installed"
                    onChanged={() =>
                        void api.packages().then((all) => {
                            const next = all.packages.find((found) => found.id === view.id);
                            if (next) setView(next);
                            onChanged();
                        })
                    }
                />
            )}
        </Sheet>
    );
}
