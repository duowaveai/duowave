// Texts: screens/say.tsx («Say a text»).
import type { Translation } from '../../types';
import type ru from '../ru/say';

const en: Translation<typeof ru> = {
    title: 'Say',
    stationOnline: 'speaker online',
    stationOffline: 'speaker offline',
    placeholder: 'What should it say?',
    inputLabel: 'Text to say',
    sendLabel: 'Say',
    said: 'The speaker said it.',
    noAnswer: 'The speaker did not respond. It may be busy right now, so try again.',
    noSession: 'No live session with the speaker.',
    failed: 'That did not work. Try again.',
    voiceLabel: 'Whose voice',
    voiceOwn: 'Character’s voice',
    voiceAlice: 'Speaker',
    onStation: 'It plays on the speaker.',
    onComputer: 'It plays on this computer.',
    onComputer__mac: 'It plays on this Mac.',
    saying: 'Saying…',
    saidHere: 'Said.',
    noOwnVoiceHere: 'This computer has no voice of its own. Choose one in “Settings” → “Deevi”.',
    noOwnVoiceHere__mac: 'This Mac has no voice of its own. Choose one in “Settings” → “Deevi”.',
    rowTitle: 'Say a text',
    rowSub: 'DuoWave says what you write',
};

export default en;
