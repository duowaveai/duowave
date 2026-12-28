// The home's day (owner, 22.12 and 26.12): the picture of it with the quiet hours, two handles that move them, the same
// hours as fields, and «Не беспокоить» stand on «ДиВи», for the day belongs to who speaks. The home's time zone, the
// night's work and what is done by the clock are rows of its fold; the list of the last one is a page inside «ДиВи»,
// `#/settings/persona/schedule`.

import { useEffect, useState } from 'preact/hooks';

import { api, can, problemOf, type HomeZone, type OutboxSettings, type QuietHours, type SleepView } from '../../api';
import { locale, tr } from '../../i18n';
import { DayPicture, type DayMark } from '../../kit/day-picture';
import { KClock, KGlobe } from '../../kit/icons';
import { Note, Row, Section, SkeletonRows, Tile, Toggle } from '../../kit/parts';
import { TimeField } from '../../kit/time-field';
import { usePanel } from '../../shell/context';
import { useWallTime } from '../../stations/clock';
import { useClockSchedule } from '../plugins';
import { KMoon } from '../char-icons';
import { ScheduleList } from '../schedule';
import { ZoneSheet, zoneClock, zoneOf, zoneTitle } from '../zone-sheet';
import { SetPage } from './page';

/** The hours the switch turns on when there were none before (`QuietHours::default` of the gateway). */
const USUAL: QuietHours = { from: 23 * 60, to: 8 * 60 };

const clockOf = (minute: number): string => `${String(Math.floor(minute / 60)).padStart(2, '0')}:${String(minute % 60).padStart(2, '0')}`;

function minuteOf(time: string): number | null {
    const [hours, minutes] = time.split(':').map(Number);
    return Number.isInteger(hours) && Number.isInteger(minutes) ? hours * 60 + minutes : null;
}

/** The day as the gateway keeps it: one state for the picture in sight and the rows in the fold. */
export function useDay() {
    const panel = usePanel();
    const clock = useClockSchedule();
    const [quiet, setQuiet] = useState<QuietHours | null>(null);
    const [last, setLast] = useState<QuietHours>(USUAL);
    /** «Не беспокоить»: until when; null: off; undefined: an older gateway has no switch for it. */
    const [dnd, setDnd] = useState<number | null | undefined>(undefined);
    const [zone, setZone] = useState<HomeZone | null>(null);
    const [sleep, setSleep] = useState<SleepView | null>(null);
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [ready, setReady] = useState(false);

    const take = (settings: Pick<OutboxSettings, 'quiet' | 'zone' | 'dndUntil'>) => {
        setQuiet(settings.quiet);
        setDnd(settings.dndUntil);
        if (settings.quiet.from !== settings.quiet.to) setLast(settings.quiet);
        setZone(settings.zone ?? null);
    };
    useEffect(() => {
        const abort = new AbortController();
        if (can('journal.view')) {
            api.outboxSettings(abort.signal)
                .then(take)
                .catch((e) => !abort.signal.aborted && setError(problemOf(e)))
                .finally(() => !abort.signal.aborted && setReady(true));
        } else setReady(true);
        if (can('memory.view')) {
            api.sleep(abort.signal)
                .then(setSleep)
                .catch(() => undefined);
        }
        return () => abort.abort();
    }, [panel.version]);

    const save = (job: () => Promise<OutboxSettings>, undo?: () => void) => {
        setBusy(true);
        setError(null);
        job()
            .then(take)
            .catch((e) => {
                undo?.();
                setError(problemOf(e));
            })
            .finally(() => setBusy(false));
    };
    const on = !!quiet && quiet.from !== quiet.to;
    const setHours = (next: QuietHours) => {
        const was = on ? last : quiet;
        setQuiet(next);
        if (was && next.from === was.from && next.to === was.to) return;
        save(() => api.setQuietHours(next), () => setQuiet(was));
    };
    return { clock, quiet, setQuiet, last, on, dnd, zone, sleep, busy, error, ready, save, setHours, home: zone?.chosen ?? zone?.own ?? undefined };
}

export type Day = ReturnType<typeof useDay>;

/** In sight on «ДиВи»: the day's picture with the quiet hours, the hours as fields and «Не беспокоить», a row each. */
export function DayPart({ day }: { day: Day }) {
    const t = tr.time;
    const { quiet, on, dnd, sleep, busy, home, save, setHours } = day;
    const mayEdit = can('settings.edit');
    const wall = useWallTime(home);
    const now = wall.hours * 60 + wall.minutes;
    const marks: DayMark[] = [
        ...day.clock.lines
            .filter((line) => line.enabled && line.next)
            .map((line) => ({ minute: minuteOf(line.next!.slice(-5)), title: line.title || line.task }))
            .filter((mark): mark is DayMark => mark.minute !== null),
        ...(sleep ? [{ minute: minuteOf(sleep.time) ?? 0, title: t.nightWork }] : []),
    ];
    if (!day.ready) return <SkeletonRows label={t.quiet} />;
    if (!quiet) return day.error ? <Note tone="danger">{day.error}</Note> : null;
    return (
        <>
            <DayPicture
                quiet={on ? quiet : null}
                now={now}
                marks={marks}
                disabled={!mayEdit}
                words={{ picture: t.picture, night: t.night, day: on ? t.day : t.dayAll, from: t.fromChip, to: t.toChip, fromLabel: t.fromLabel, toLabel: t.toLabel, now: t.now }}
                onMove={day.setQuiet}
                onDone={setHours}
            />
            <Section group label={t.quiet}>
                <Row
                    title={t.quiet}
                    sub={on ? undefined : t.quietOff}
                    end={
                        <>
                            {on && (
                                <span class="k-time-span">
                                    <TimeField label={t.fromLabel} value={clockOf(quiet.from)} disabled={busy || !mayEdit} onChange={(time) => setHours({ ...quiet, from: minuteOf(time) ?? quiet.from })} />
                                    {t.until}
                                    <TimeField label={t.toLabel} value={clockOf(quiet.to)} disabled={busy || !mayEdit} onChange={(time) => setHours({ ...quiet, to: minuteOf(time) ?? quiet.to })} />
                                </span>
                            )}
                            <Toggle checked={on} label={t.quiet} disabled={busy || !mayEdit} onChange={(next) => save(() => api.setQuietHours(next ? day.last : { from: 0, to: 0 }))} />
                        </>
                    }
                />
                {dnd !== undefined && (
                    <Row
                        title={t.dnd}
                        sub={dnd ? t.dndOn(new Date(dnd).toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit', timeZone: home })) : t.dndOff}
                        end={<Toggle checked={!!dnd} label={t.dnd} disabled={busy || !mayEdit} onChange={(next) => save(() => api.setDoNotDisturb(next))} />}
                    />
                )}
            </Section>
            {day.error && <Note tone="danger">{day.error}</Note>}
        </>
    );
}

/** In the fold: the time zone, the night's work, what is done by the clock. */
export function DayRows({ day }: { day: Day }) {
    const t = tr.time;
    const panel = usePanel();
    const { zone, sleep, home } = day;
    const mayEdit = can('settings.edit');
    const [picking, setPicking] = useState(false);
    const ownTitle = panel.health?.placement?.role === 'station' ? t.zoneOwnStation : t.zoneOwn;
    const shown = home ? zoneOf(home) : null;
    const timed = day.clock.lines.length;
    return (
        <Section title={tr.setPages.divi.day} group>
            {zone && (
                <Row
                    icon={<Tile><KGlobe size={16} /></Tile>}
                    title={t.zone}
                    sub={!shown ? t.zoneNoneAbout : [zone.chosen ? null : ownTitle, zoneTitle(shown), shown.offset].filter(Boolean).join(' · ')}
                    value={home ? zoneClock(home) : t.zoneNone}
                    onClick={mayEdit ? () => setPicking(true) : undefined}
                    label={mayEdit ? t.zonePick : undefined}
                />
            )}
            {sleep && (
                <Row icon={<Tile><KMoon size={16} /></Tile>} title={t.nightWork} sub={t.nightAbout} value={sleep.time} onClick={() => panel.openItem('settings', 'memory', 'settings')} />
            )}
            <Row
                icon={<Tile><KClock size={16} /></Tile>}
                title={tr.setPages.divi.byClock}
                sub={tr.setPages.divi.byClockSub}
                value={timed > 0 ? String(timed) : undefined}
                onClick={() => panel.openItem('settings', 'persona', 'schedule')}
            />
            {picking && zone && (
                <ZoneSheet
                    chosen={zone.chosen}
                    own={zone.own}
                    ownTitle={ownTitle}
                    onClose={() => setPicking(false)}
                    onPick={(id) => {
                        setPicking(false);
                        if (id !== (zone.chosen ?? '')) day.save(() => api.setHomeZone(id));
                    }}
                />
            )}
        </Section>
    );
}

/** «Дела по времени»: the agents' watches, the reminders, the apps' schedules, the delayed commands. */
export function SchedulePage() {
    const clock = useClockSchedule();
    return (
        <SetPage id="persona" title={tr.setPages.divi.byClock} lead={tr.setPages.divi.byClockLead}>
            <ScheduleList clock={clock} />
        </SetPage>
    );
}
