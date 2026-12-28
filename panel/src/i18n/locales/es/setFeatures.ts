// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/setFeatures.ts (a person who checked it writes «// checked» here).
// (screens/set/features.tsx, screens/dictation.tsx, meetings.tsx, touch.tsx).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setFeatures';

const words: PartialTranslation<typeof ru> = {
    // The cards
    dictation: 'Habla, y el texto va donde está el cursor.',
    meetings: 'Graba una llamada y escribe lo que se acordó.',
    touch: 'Hace clic y escribe en la pantalla según le digas.',
    recordings: (n: number): string => (n > 0 ? `Grabaciones: ${n}` : 'Aún no hay grabaciones'),
    needsAccess: 'Necesita permiso',
    unfit: 'No es para este equipo',
    apps: 'Apps con sus propios ajustes',

    // What a feature hears with
    auto: 'Automático',
    thisComputer: 'En este equipo',
    openPage: (page: string) => `Abrir «${page}»`,

    // Dictation
    moreDictation: 'Idioma, reconocimiento, micrófono, sonidos, entrada de texto',
    hearing: 'Escucha',
    sound: 'Sonido',
    input: 'Entrada',

    // Meeting notes
    moreMeetings: 'Sonido del equipo, idioma, micrófono, tipo de notas',
    recent: 'Recientes',
    all: (n: number) => `Ver todo: ${n}`,
    fewer: 'Ver menos',
    transcriptAndNotes: 'Transcripción y notas',

    // ScreenWave
    moreTouch: 'Quién puede llamarlo, teléfonos, notas para las apps',
    touchKey: 'Púlsala y di qué hacer.',
    change: 'Cambiar',
    choose: 'Elegir',
    works: 'Cómo funciona',
    touchHearing: 'Escucha',
    touchHearingSub: 'Las órdenes las oye lo mismo que te oye en una conversación.',
    touchVoice: 'Voz de las respuestas',
    touchVoiceSub: 'La misma con la que responde Deevi.',
};

export default words;
