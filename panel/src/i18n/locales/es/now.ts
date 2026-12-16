// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/now.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/now';

const es: PartialTranslation<typeof ru> = {
    title: 'Ahora',
    view: 'Cómo mostrarlo',
    desk: 'Inicio',
    list: 'Lista',
    loading: 'Leyendo qué está pasando…',
    unavailable: 'La fuente «Ahora» no se cargó.',
    nothing: 'No pasa nada y nada te espera.',
    summary: (going: number, asking: number) =>
        asking > 0
            ? `${asking} ${asking === 1 ? 'tarea te espera' : 'tareas te esperan'}, ${going} en curso.`
            : going > 0
              ? `${going} ${going === 1 ? 'tarea está' : 'tareas están'} en curso.`
              : 'Ahora no pasa nada.',
    all: 'Toda la lista',
    hintsLead: 'Di, por ejemplo:',
    toolsHint: 'Conecta tus herramientas de IA y sus tareas aparecerán aquí. Eso está en Apps, en la pestaña Conexiones.',
    toolsOpen: 'Conectar',
};

export default es;
