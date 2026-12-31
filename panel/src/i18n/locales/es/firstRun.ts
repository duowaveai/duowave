// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/firstRun.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/firstRun';

const es: PartialTranslation<typeof ru> = {
    title: (name: string) => `DuoWave ya está funcionando en el altavoz «${name}»`,
    about: 'El altavoz responde por sí solo, incluso cuando el computador duerme. Este computador puede ayudarlo mientras está encendido: reconocer la voz, decir las respuestas, tomar las tareas pesadas, guardar copias de los ajustes. Puedes mover DuoWave al computador más tarde: «Ajustes» → la página del altavoz → «Elegir otro hub».',
    about__mac: 'El altavoz responde por sí solo, incluso cuando el Mac duerme. Este Mac puede ayudarlo mientras está encendido: reconocer la voz, decir las respuestas, tomar las tareas pesadas, guardar copias de los ajustes. Puedes mover DuoWave al Mac más tarde: «Ajustes» → la página del altavoz → «Elegir otro hub».',
    help: 'El computador como Turbo del altavoz',
    help__mac: 'El Mac como Turbo del altavoz',
    moreStations: (names: string) => `Más altavoces con DuoWave: ${names}.`,
};

export default es;
