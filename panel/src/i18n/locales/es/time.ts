// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/time.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/time';

const words: PartialTranslation<typeof ru> = {
    picture: 'El día en casa, con las horas de silencio',
    night: 'Silencio',
    day: 'DuoWave puede hablar primero',
    dayAll: 'Sin horas de silencio',
    fromChip: 'Desde',
    toChip: 'Hasta',
    fromLabel: 'Inicio de las horas de silencio',
    toLabel: 'Fin de las horas de silencio',
    now: (time: string) => `Ahora ${time}`,
    dnd: 'No molestar',
    dndOn: (at: string) => `Silencio hasta las ${at}: DuoWave, los agentes y las aplicaciones solo responden. Las novedades esperarán.`,
    dndOff: 'Actívelo cuando necesite silencio ahora mismo. Se apaga solo a las 12 horas.',
    quiet: 'Horas de silencio',
    quietAbout: 'En ese tiempo DuoWave, los agentes y las apps solo responden y nunca hablan primero. Las noticias esperan a la mañana.',
    quietOff: 'Desactivadas: DuoWave, los agentes y las apps pueden hablar en cualquier momento.',
    when: 'Cuándo hay silencio',
    until: 'a',
    zone: 'Zona horaria',
    zoneAbout: 'Las horas de silencio, los horarios, las tareas nocturnas y la hora en las respuestas se rigen por ella.',
    zoneOwn: 'Como en este equipo',
    zoneOwn__mac: 'Como en este Mac',
    zoneOwnStation: 'Como en el altavoz',
    zoneNone: 'Sin elegir',
    zoneNoneAbout: 'Este equipo no indicó su zona horaria. Elige dónde vives.',
    zoneNoneAbout__mac: 'Este Mac no indicó su zona horaria. Elige dónde vives.',
    zonePick: 'Elegir zona horaria',
    zoneSearch: 'Ciudad o país',
    zoneNotFound: 'No se encontró nada. Prueba con un país o una ciudad más grande.',
    zoneMore: (n: number) => `Se muestran los primeros ${n}. Afina la búsqueda.`,
    nightWork: 'Tareas nocturnas',
    nightAbout: 'Deevi ordena su memoria y sus lecciones mientras duermes.',
    schedule: 'Horario',
    toTime: 'Horas de silencio y horario',
    toTimeSub: 'Cuándo calla el agente, sus vigilancias, recordatorios y tareas programadas',
};

export default words;
