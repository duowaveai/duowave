// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/say.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/say';

const tl: PartialTranslation<typeof ru> = {
    title: 'Sabihin',
    stationOnline: 'online ang Speaker',
    stationOffline: 'offline ang Speaker',
    placeholder: 'Ano ang sasabihin?',
    inputLabel: 'Text na sasabihin',
    sendLabel: 'Sabihin',
    said: 'Sinabi ito ng Speaker.',
    noAnswer: 'Walang sagot ang Speaker. Baka abala ito ngayon, subukan ulit.',
    noSession: 'Walang live session sa Speaker.',
    failed: 'Hindi naging matagumpay. Subukan ulit.',
    voiceLabel: 'Boses ng sino',
    voiceOwn: 'Boses ng karakter',
    voiceAlice: 'Speaker',
    onStation: 'Ito po-play sa Speaker.',
    onComputer: 'Ito po-play sa computer na ito.',
    onComputer__mac: 'Ito po-play sa Mac na ito.',
    saying: 'Sinasabi…',
    saidHere: 'Nasabi na.',
    noOwnVoiceHere: 'Walang sariling boses ang computer na ito. Pumili sa “Mga Setting” → “Deevi”.',
    noOwnVoiceHere__mac: 'Walang sariling boses ang Mac na ito. Pumili sa “Mga Setting” → “Deevi”.',
    rowTitle: 'Magsabi ng text',
    rowSub: 'Sasabihin ng DuoWave ang isusulat mo',
};

export default tl;
