// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/voiceHome.ts (a person who checked it writes «// checked» here).
// rows of the own voice) and of «a voice is waiting» on any screen (voice/pending-voice.tsx).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/voiceHome';

const es: PartialTranslation<typeof ru> = {
    pageVoice: 'Voz',
    pageVoiceSub: 'Quién habla, el modelo, tu propia voz',
    pageHearing: 'Escucha',
    pageHearingSub: 'Quién escucha, el modelo, la palabra',

    waitTitle: 'Una voz espera',
    waitPill: (name: string) => `${name} espera tu decisión`,
    waitPillFailed: (name: string) => `${name}: la voz no arrancó`,
    waitPillModel: (name: string, model: string) => `${name}: instalando ${model}`,
    waitPillAnyModel: (name: string) => `${name}: instalando el modelo de voz`,
    waitPillBackup: (name: string) => `${name}: instalando una voz de respaldo`,
    backupCant: (name: string) => `La voz de ${name} no funcionará en este ordenador.`,
    backupCant__mac: (name: string) => `La voz de ${name} no funcionará en este Mac.`,
    backupInstall: (name: string, voice: string) => `Instalando la voz de respaldo ${voice}. Aquí ${name} hablará con ella.`,
    backupChip: (name: string) => `${name} · voz de respaldo`,
    waitPillFile: (name: string) => `${name}: descargando la voz`,
    waitPillImprint: (name: string) => `${name}: grabando la voz`,
    waitPillPercent: (line: string, percent: number) => `${line} · ${percent} %`,
    waitDot: 'Una voz espera tu decisión',
    waitOn: (computer: string) => `en «${computer}»`,
    waitMeanwhile: 'Hasta que respondas, habla la voz anterior.',
    waitLater: 'Decidir más tarde',
    waitAdminOnly: 'Solo el dueño puede responder.',

    modelTitle: (name: string) => `Modelo de voz «${name}»`,
    modelSub: (computer: string) => `Suena en «${computer}»`,
    modelNow: (engine: string, state: string) => `Ahora ${engine}, ${state}`,
    modelApply: (engine: string) => `Cambiar a ${engine}`,
    modelApplied: 'La elección está guardada: el modelo se instala en el ordenador y la voz cambia sola.',
    modelAway: 'El ordenador con la voz está desconectado. Podrás elegir el modelo cuando vuelva.',
    modelNone: 'El ordenador no tiene ningún modelo en el que esta voz pueda sonar, así que habla la voz de respaldo.',
    modelNoRoom: (list: string, free: string) => `No caben en el disco: ${list}. Quedan ${free} GB libres.`,
    ownHereOnly: 'La voz propia se graba en el equipo Turbo. Abre DuoWave en él: «Ajustes» → «Deevi».',

    ownRowSub: 'Una voz a partir de tu grabación',
    ownCount: (n: number) => `Voces grabadas: ${n}`,
    ownCreate: 'Crea tu voz',

    computerVoices: 'Voces del ordenador',
    computerHearing: 'Escucha del ordenador',

    wordTitle: 'Palabra de activación',
    wordsTitle: 'Palabras',
    wordIs: (word: string) => `Responde a «${word}».`,
    wordDefault: (word: string) => `Responde a «${word}», de fábrica.`,
    wordAbout: 'Cada palabra propia viene con un personaje. Todavía no hay palabras; puedes encontrarlas en el catálogo.',
    wordAboutMany: 'Escucha una sola palabra: activa otra y la anterior se desactiva. Una palabra apagada no usa memoria del altavoz.',
    wordAliceOnly: (word: string) => `Solo «${word}»`,
    wordListening: 'Escuchando',
    wordOff: 'Apagada',
    wordTurnOn: 'Activar',
    wordTurnOff: 'Desactivar',
    wordFind: 'Buscar una palabra',
    wordRemoveAll: 'Quitar todas las palabras',
    wordRemoveAllTitle: '¿Quitar todas las palabras?',
    wordRemoveAllText: 'Las palabras se borran del altavoz y se libera su memoria y almacenamiento. El altavoz responderá a su palabra propia. Puedes recuperar las palabras desde el catálogo.',
    wordOpen: 'Elige un personaje',

    briefTitle: 'Voz y escucha',
    briefVoice: 'Voz',
    briefHearing: 'Escucha',
    briefVoiceAbout: 'Quién habla, el modelo, tu propia voz',
    briefHearingAbout: 'El modelo de reconocimiento',

    onbOwnTitle: 'O tu propia voz',
    onbOwnAbout: 'El altavoz puede responder con tu voz: lee un minuto de texto en voz alta y la voz estará lista en un minuto.',
    onbOwnCreate: 'Crea tu voz',
    onbOwnOn: 'Listo: el altavoz habla con tu voz.',
    onbOwnStationMissed: (problem: string) => `La voz está lista, pero el altavoz no cambió: ${problem}. Cámbialo en «Ajustes» → «Deevi».`,
};

export default es;
