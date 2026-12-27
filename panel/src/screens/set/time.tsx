// «Время и расписание» (owner, 22.12, after Claude Duet's «Notifications»): the home's clock in one place. The day's
// picture with the quiet hours on it (two handles move them), the same hours as fields, the home's time zone, the
// night's work, and everything done by the clock. The quiet hours were on the agent's window and the schedule was a
// window of «Мои»: both lead here now (shell/links.ts).

import { useEffect, useState } from 'preact/hooks';

import { api, can, problemOf, type HomeZone, type OutboxSettings, type QuietHours, type SleepView } from '../../api';
import { locale, tr } from '../../i18n';
import { DayPicture, type DayMark } from '../../kit/day-picture';
import { KGlobe } from '../../kit/icons';
import { Note, Row, Section, SkeletonRows, Toggle } from '../../kit/parts';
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

export function TimePage() {
    const t = tr.time;
    const panel = usePanel();
    const mayEdit = can('settings.edit');
    const clock = useClockSchedule();
    const [quiet, setQuiet] = useState<QuietHours | null>(null);
    const [last, setLast] = useState<QuietHours>(USUAL);
    /** «Не беспокоить»: until when; null: off; undefined: an older gateway has no switch for it. */
    const [dnd, setDnd] = useState<number | null | undefined>(undefined);
    const [zone, setZone] = useState<HomeZone | null>(null);
    const [sleep, setSleep] = useState<SleepView | null>(null);
    const [picking, setPicking] = useState(false);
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
    const setHours = (next: QuietHours) => {
        const before = last;
        const was = on ? before : quiet;
        setQuiet(next);
        if (was && next.from === was.from && next.to === was.to) return;
        save(() => api.setQuietHours(next), () => setQuiet(was));
    };

    const on = !!quiet && quiet.from !== quiet.to;
    const home = zone?.chosen ?? zone?.own ?? undefined;
    const wall = useWallTime(home);
    const now = wall.hours * 60 + wall.minutes;
    const marks: DayMark[] = [
        ...clock.lines
            .filter((line) => line.enabled && line.next)
            .map((line) => ({ minute: minuteOf(line.next!.slice(-5)), title: line.title || line.task }))
            .filter((mark): mark is DayMark => mark.minute !== null),
        ...(sleep ? [{ minute: minuteOf(sleep.time) ?? 0, title: t.nightWork }] : []),
    ];
    const ownTitle = panel.health?.placement?.role === 'station' ? t.zoneOwnStation : t.zoneOwn;
    const shown = home ? zoneOf(home) : null;
    return (
        <SetPage id="time">
            {!ready && <SkeletonRows label={t.quiet} />}
            {quiet && (
                <>
                    <DayPicture
                        quiet={on ? quiet : null}
                        now={now}
                        marks={marks}
                        disabled={!mayEdit}
                        words={{ picture: t.picture, night: t.night, day: on ? t.day : t.dayAll, from: t.fromChip, to: t.toChip, fromLabel: t.fromLabel, toLabel: t.toLabel, now: t.now }}
                        onMove={setQuiet}
                        onDone={setHours}
                    />
                    <Section group label={t.quiet}>
                        {dnd !== undefined && (
                            <Row
                                title={t.dnd}
                                sub={dnd ? t.dndOn(new Date(dnd).toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit', timeZone: home })) : t.dndOff}
                                end={<Toggle checked={!!dnd} label={t.dnd} disabled={busy || !mayEdit} onChange={(next) => save(() => api.setDoNotDisturb(next))} />}
                            />
                        )}
                        <Row
                            title={t.quiet}
                            sub={on ? t.quietAbout : t.quietOff}
                            end={
                                <Toggle
                                    checked={on}
                                    label={t.quiet}
                                    disabled={busy || !mayEdit}
                                    onChange={(next) => save(() => api.setQuietHours(next ? last : { from: 0, to: 0 }))}
                                />
                            }
                        />
                        {on && (
                            <Row
                                title={t.when}
                                end={
                                    <span class="k-time-span">
                                        <TimeField
                                            label={t.fromLabel}
                                            value={clockOf(quiet.from)}
                                            disabled={busy || !mayEdit}
                                            onChange={(time) => setHours({ ...quiet, from: minuteOf(time) ?? quiet.from })}
                                        />
                                        {t.until}
                                        <TimeField
                                            label={t.toLabel}
                                            value={clockOf(quiet.to)}
                                            disabled={busy || !mayEdit}
                                            onChange={(time) => setHours({ ...quiet, to: minuteOf(time) ?? quiet.to })}
                                        />
                                    </span>
                                }
                            />
                        )}
                    </Section>
                </>
            )}
            {(zone || sleep) && (
                <Section group label={t.zone}>
                    {zone && (
                        <Row
                            icon={<KGlobe size={18} />}
                            title={t.zone}
                            sub={!shown ? t.zoneNoneAbout : [zone.chosen ? null : ownTitle, zoneTitle(shown), shown.offset].filter(Boolean).join(' · ')}
                            value={home ? zoneClock(home) : t.zoneNone}
                            onClick={mayEdit ? () => setPicking(true) : undefined}
                            label={mayEdit ? t.zonePick : undefined}
                        />
                    )}
                    {sleep && (
                        <Row
                            icon={<KMoon size={18} />}
                            title={t.nightWork}
                            sub={t.nightAbout}
                            value={sleep.time}
                            onClick={() => panel.go('settings', 'memory', 'settings')}
                        />
                    )}
                </Section>
            )}
            {error && <Note tone="danger">{error}</Note>}
            <ScheduleList clock={clock} />
            {picking && zone && (
                <ZoneSheet
                    chosen={zone.chosen}
                    own={zone.own}
                    ownTitle={ownTitle}
                    onClose={() => setPicking(false)}
                    onPick={(id) => {
                        setPicking(false);
                        if (id !== (zone.chosen ?? '')) save(() => api.setHomeZone(id));
                    }}
                />
            )}
        </SetPage>
    );
}
