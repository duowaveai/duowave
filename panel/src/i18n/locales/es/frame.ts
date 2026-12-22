// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/frame.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/frame';

const es: PartialTranslation<typeof ru> = {
    appCrashedLog: 'Ventana: la app se cerró por un error',
    appCrashed: 'La ventana de la app se cerró por un error:',
    moduleNotHere: 'el módulo no es de este hub',
    noPlugin: 'el módulo no exporta ningún plugin: export default definePlugin({…})',
    noPart: (part: string) => `la app no tiene «${part}»`,
    failed: 'no funcionó',
    noTask: 'sin tarea',
    midiTooBig: 'El archivo pesa más de 256 KB — no es una melodía simple.',
    probeSilent: (id: string) => `la ventana de la app ${id} no respondió`,
    frameTitle: (id: string) => `Ventana de la app ${id}`,
    reloadedItself: 'la ventana se recargó sola — cerrada',
    notAFile: 'no es un archivo',
    asks: (id: string, title: string) => `«${id}» pregunta: ${title}`,
    didNotOpen: 'La ventana no se abrió:',
    tileFailed: 'No se abrió',
};

export default es;
