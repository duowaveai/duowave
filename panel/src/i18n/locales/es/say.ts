// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/say.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/say';

const es: PartialTranslation<typeof ru> = {
    title: 'Decir',
    stationOnline: 'altavoz en línea',
    stationOffline: 'altavoz sin conexión',
    placeholder: '¿Qué debe decir?',
    inputLabel: 'Texto a decir',
    sendLabel: 'Decir',
    said: 'El altavoz lo dijo.',
    noAnswer: 'El altavoz no respondió. Puede que esté ocupado ahora; inténtalo de nuevo.',
    noSession: 'No hay una sesión activa con el altavoz.',
    failed: 'No funcionó. Inténtalo de nuevo.',
    voiceLabel: 'Con qué voz',
    voiceOwn: 'Voz del personaje',
    voiceAlice: 'Altavoz',
    onStation: 'Suena en el altavoz.',
    onComputer: 'Suena en este equipo.',
    onComputer__mac: 'Suena en este Mac.',
    saying: 'Diciendo…',
    saidHere: 'Dicho.',
    noOwnVoiceHere: 'Este equipo no tiene voz propia. Elige una en «Ajustes» → «Deevi».',
    noOwnVoiceHere__mac: 'Este Mac no tiene voz propia. Elige una en «Ajustes» → «Deevi».',
    rowTitle: 'Decir un texto',
    rowSub: 'DuoWave dice lo que escribes',
};

export default es;
