// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/meetings.ts (a person who checked it writes «// checked» here).
// its transcript and its notes.
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/meetings';

const pieces = (n: number) => plural(n, { one: 'fragmento', other: 'fragmentos' });

const es: PartialTranslation<typeof ru> = {
    reading: 'Leyendo las reuniones',
    notHere: 'Las reuniones se graban en la app de DuoWave de este equipo.',

    recordSection: 'Grabación',
    start: 'Empezar a grabar',
    startSub: 'Se graban tu micrófono y el sonido del equipo, es decir, los demás de la llamada. La transcripción va saliendo sobre la marcha.',
    startSubMic: 'Se graba tu micrófono. La transcripción va saliendo sobre la marcha.',
    stop: 'Detener',
    recording: 'Grabando',
    microphone: (name: string) => `Micrófono: ${name}`,
    fellBack: 'El micrófono elegido no está; escucha el automático.',
    withSystem: 'El sonido del equipo también se graba.',
    withoutSystem: 'El sonido del equipo no se graba, solo el micrófono.',
    finishing: (left: number) => (left > 0 ? `Terminando la transcripción: faltan ${left} ${pieces(left)}.` : 'Guardando la reunión.'),
    waitingWords: 'Las palabras aparecerán aquí en cuanto se reconozcan.',
    missed: (n: number) => `${n} ${pieces(n)} sin reconocer. Su sonido está en la grabación.`,
    micStopped: (problem: string) => `El micrófono dejó de escuchar: ${problem}`,
    systemStopped: (problem: string) => `El sonido del equipo dejó de grabarse: ${problem}`,
    savingFailed: (problem: string) => `La grabación no se está guardando en el disco: ${problem}`,
    you: 'Tú',
    others: 'Los demás',

    settingsSection: 'Cómo grabar',
    systemSound: 'Sonido del equipo',
    systemSoundSub: 'Las voces de los demás en Zoom, Meet, Telegram y otras llamadas. Sin él solo se graba tu micrófono.',
    systemSoundMac: 'Un Mac graba su propio sonido a partir de macOS 14.6. En este Mac solo se graba el micrófono.',
    systemSoundLinux: 'En Linux el sonido del equipo aún no se graba. Solo se graba el micrófono.',
    systemSoundNo: 'Este equipo no puede grabar su propio sonido. Solo se graba el micrófono.',
    systemSoundAsk: 'La primera vez, macOS pide permiso para grabar el sonido del equipo.',
    languageTitle: 'Idioma de la reunión',
    languageSub: 'El idioma en que se habla. Las notas también se escriben en él.',
    hearingTitle: 'Qué reconoce',
    hearingNote: 'El sonido va a la nube solo si la nube está elegida.',
    micTitle: 'Micrófono',

    notesSection: 'Notas',
    templateTitle: 'Tipo de notas',
    templateSub: 'Cómo «Thinking» ordena la reunión: de qué se habló, qué se decidió, quién hace qué.',
    templates: {
        standard_meeting: 'Reunión estándar',
        daily_standup: 'Reunión diaria',
        project_sync: 'Sincronización de proyecto',
        retrospective: 'Retrospectiva',
        client_call: 'Llamada con cliente',
    },
    notesAtEnd: 'Notas justo después de la reunión',
    notesAtEndSub: 'Si no, se hacen con «Hacer notas» en la reunión.',
    writer: (model: string) => `Las notas las escribe «Thinking»: ${model}.`,
    writerAny: 'Las notas las escribe «Thinking».',
    writerCloud: 'Es un modelo en la nube: la transcripción le llega para las notas.',
    writerNone: 'Las notas las escribe «Thinking», y aún no está configurado.',
    openModel: 'Abrir «Modelo»',

    listSection: 'Reuniones grabadas',
    listEmpty: 'Aún no hay reuniones. Empieza a grabar cuando comience una llamada.',
    untitled: (when: string) => `Reunión ${when}`,
    minutes: (n: number) => `${n} min`,
    stateCut: 'Interrumpida',
    stateRecording: 'Grabando',
    notesChip: 'Notas',
    writingChip: 'Escribiendo notas',
    kept: 'El sonido, la transcripción y las notas se guardan en este equipo, en la carpeta de datos de DuoWave.',

    back: 'Reuniones',
    notFound: 'Esa reunión no existe.',
    cut: 'La grabación se interrumpió: la app se cerró antes de que terminara. Se conservó todo hasta el último punto de guardado.',
    makeNotes: 'Hacer notas',
    remakeNotes: 'Hacer de nuevo',
    writingNotes: 'Escribiendo notas…',
    noNotes: 'Aún no hay notas.',
    notesFailed: (problem: string) => `Las notas no salieron: ${problem}`,
    copyNotes: 'Copiar',
    copied: 'Copiado',
    transcript: 'Transcripción',
    transcriptEmpty: 'No hubo palabras en la reunión.',
    reveal: (mac: boolean) => (mac ? 'Mostrar en Finder' : 'Mostrar en la carpeta'),
    remove: 'Eliminar reunión',
    removeTitle: '¿Eliminar la reunión?',
    removeText: 'El sonido, la transcripción y las notas se eliminan de este equipo. No se podrán recuperar.',
    removeYes: 'Eliminar',
};

export default es;
