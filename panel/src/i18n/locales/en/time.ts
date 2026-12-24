// Texts: «Time and schedule» (screens/set/time.tsx): the quiet hours, the home's time zone, what is done by the clock.
import type { Translation } from '../../types';
import type ru from '../ru/time';

const en: Translation<typeof ru> = {
    picture: 'The day at home, with the quiet hours on it',
    night: 'Quiet',
    day: 'DuoWave may speak first',
    dayAll: 'No quiet hours',
    fromChip: 'From',
    toChip: 'Until',
    fromLabel: 'Quiet hours start',
    toLabel: 'Quiet hours end',
    now: (time: string) => `Now ${time}`,
    quiet: 'Quiet hours',
    quietAbout: 'DuoWave, the agents and the apps only answer then and never speak first. News waits for the morning.',
    quietOff: 'Off: DuoWave, the agents and the apps may speak at any time.',
    when: 'When it is quiet',
    until: 'until',
    zone: 'Time zone',
    zoneAbout: 'The quiet hours, the schedules, the night work and the time in answers go by it.',
    zoneOwn: 'As on this computer',
    zoneOwnStation: 'As on the speaker',
    zoneNone: 'Not chosen',
    zoneNoneAbout: 'This computer did not tell its time zone. Choose where you live.',
    zonePick: 'Choose a time zone',
    zoneSearch: 'City or country',
    zoneNotFound: 'Nothing found. Try a country or a bigger city.',
    zoneMore: (n: number) => `The first ${n} are shown. Narrow the search.`,
    nightWork: 'Night work',
    nightAbout: 'Deevi sorts its memory and lessons while you sleep.',
    schedule: 'Schedule',
    toTime: 'Quiet hours and schedule',
    toTimeSub: 'When the agent keeps quiet, its watches, reminders and tasks by the clock',
};

export default en;
