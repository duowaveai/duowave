// What is done by the clock: the agents' watches, the reminders and the regular tasks, the apps' schedules, the delayed
// commands. One list on «Время и расписание» (screens/set/time.tsx); until 22.12 it was a window of «Мои».

import { useEffect, useState } from 'preact/hooks';

import { api, can, sessionStore, type PackageView } from '../api';
import { tr } from '../i18n';
import { Section, SkeletonRows } from '../kit/parts';
import { usePanel } from '../shell/context';
import { ClockLines, LaterLine, ScheduleBlock, SchedulesSwitchLine, keepsSchedule, useClockSchedule, useLaterCommands } from './plugins';

/** The apps that act by themselves at their time. */
export const isTimed = (entry: PackageView): boolean => entry.enabled && keepsSchedule(entry);

export type Clock = ReturnType<typeof useClockSchedule>;

export function ScheduleList({ clock }: { clock: Clock }) {
    const panel = usePanel();
    const later = useLaterCommands();
    const [timed, setTimed] = useState<PackageView[] | null>(null);
    const viewing = can('connectors.view');
    const admin = can('plugins.manage') && sessionStore.get()?.role === 'admin';
    useEffect(() => {
        if (!viewing) return setTimed([]);
        api.packages()
            .then((view) => setTimed(view.packages.filter(isTimed)))
            .catch(() => setTimed((was) => was ?? []));
    }, [panel.version, viewing]);
    if (!timed) return <SkeletonRows label={tr.time.schedule} />;
    const nothing = timed.length === 0 && later.commands.length === 0 && clock.lines.length === 0 && clock.offers.length === 0;
    return (
        <>
            <ClockLines clock={clock} />
            {timed.length > 0 && <SchedulesSwitchLine />}
            {timed.map((entry) => (
                <ScheduleBlock key={entry.id} id={entry.id} admin={admin} title={entry.title} />
            ))}
            <LaterLine later={later} />
            {nothing && (
                <Section title={tr.time.schedule}>
                    <p class="k-sub">{tr.apps.schedulesEmpty}</p>
                </Section>
            )}
        </>
    );
}
