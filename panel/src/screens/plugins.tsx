// The timed things of apps (docs/plans/plugin-schedules.md, docs/plans/always-on.md): the rhythms of an app's manifest
// and the tasks its code set, the switch of all of them, the delayed commands («через 10 минут выключи свет») and the
// clock's own lines. They stand on the page of an app (apppage/folds.tsx) and in «Расписание» (schedule.tsx).

import { useEffect, useState } from 'preact/hooks';

import { ClockOffer, ClockSchedule, ClockTimerView, LaterCommandView, PackageView, ScheduleSpec, ScheduleView, api, problemOf, sessionStore, can } from '../api';
import { locale, tr } from '../i18n';
import { dayTime } from '../kit/day-picture';
import { KClock, KPlay, KTrash } from '../kit/icons';
import { Button, IconButton, Note, State, Toggle } from '../kit/parts';
import { usePanel } from '../shell/context';
import { runWords } from '../shell/spans';
import { SkeletonRows, WinRow, WinSection } from '../ui/sheet';
import '../kit/areas/apps.css';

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

/** «прошлый раз: …»: what its last run came to. */
function lastOf(timer: ClockTimerView): string | null {
    const words = timer.ran && runWords(timer.ran);
    return words ? tr.plugins.lastTime(words) : null;
}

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
                                about={[setBy(timer.by), timer.kind === 'watch' ? tr.plugins.watch : null, lastOf(timer)].filter(Boolean).join(' · ')}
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
