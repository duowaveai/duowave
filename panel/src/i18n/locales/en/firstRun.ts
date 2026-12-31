// Texts: screens/first-run.tsx.
import type { Translation } from '../../types';
import type ru from '../ru/firstRun';

const en: Translation<typeof ru> = {
    title: (name: string) => `DuoWave is already running on the speaker “${name}”`,
    about: 'The speaker answers on its own, even when the computer sleeps. This computer can help it while it is on: recognise speech, speak the answers, take heavy tasks, keep settings backups. You can move DuoWave to the computer later: “Settings” → the speaker’s page → “Choose another hub”.',
    about__mac: 'The speaker answers on its own, even when the Mac sleeps. This Mac can help it while it is on: recognise speech, speak the answers, take heavy tasks, keep settings backups. You can move DuoWave to the Mac later: “Settings” → the speaker’s page → “Choose another hub”.',
    help: 'Computer as the speaker’s Turbo',
    help__mac: 'Mac as the speaker’s Turbo',
    moreStations: (names: string) => `More speakers with DuoWave: ${names}.`,
};

export default en;
