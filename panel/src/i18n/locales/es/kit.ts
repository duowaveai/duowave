// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/kit.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/kit';

const things = (n: number) => `${n === 1 ? 'Una' : n} ${plural(n, { one: 'tarea', many: 'tareas', other: 'tareas' })}`;
const waits = (n: number) => (n === 1 ? 'te espera' : 'te esperan');
const runs = (n: number) => (n === 1 ? 'en curso' : 'en curso');

const words: PartialTranslation<typeof ru> = {
    faceLabel: (name: string, waiting: number, running: number) => {
        const parts: string[] = [];
        if (waiting > 0) parts.push(`${things(waiting)} ${waiting === 1 ? 'te espera' : 'te esperan'}`);
        if (running > 0) parts.push(`${waiting > 0 ? (running === 1 ? 'una' : running) : things(running)} ${running === 1 ? 'en curso' : 'en curso'}`);
        return parts.length ? `${name}. ${parts.join(', ')}. Ajustes rápidos` : `${name}. Ajustes rápidos`;
    },
    waitingWord: (n: number) => (n === 1 ? 'te espera' : 'te esperan'),
    runningWords: (n: number) => `${n} en curso`,
    stepGo: (step: string) => `En curso: ${step} Ver en el chat`,
    waitingGo: (n: number) => `${things(n)} ${waits(n)}. Ver en el chat`,
    backTo: (label: string) => `Atrás: ${label}`,
    close: 'Cerrar',
    more: 'Más',
    page: {
        title: 'El kit',
        lead: 'Cada parte está dibujada según los tableros del lienzo «Una interfaz de DuoWave». Compáralos.',
        buttons: 'Botones',
        dark: 'Guardar',
        plain: 'Cancelar',
        outline: 'Ajustar',
        danger: 'Desconectar',
        busy: 'Guardando',
        switches: 'Interruptores y opciones',
        rows: 'Filas',
        rowTitle: 'Escucha',
        rowSub: 'Reconoce la voz en este equipo',
        works: 'funciona',
        toggleTitle: 'Mantener el equipo despierto',
        toggleSub: 'El agente termina sus tareas mientras no estás. La pantalla puede apagarse.',
        fields: 'Campos',
        fieldLabel: 'Firma de los mensajes',
        search: 'Buscar una conexión',
        cards: 'Tarjetas',
        cardTitle: 'Noticias sobre Linux 6.18',
        cardSub: 'El agente lee las fuentes: 4 de 6',
        stop: 'Detener',
        progress: 'Fuentes leídas',
        board: 'Tablero de proyectos',
        boardPlan: [
            { text: 'Buscar vuelos directos por la mañana', state: 'done' as const },
            { text: 'Un hotel tranquilo junto al mar', state: 'working' as const },
            { text: 'Una mesa para la primera noche', state: 'pending' as const },
            { text: 'Reservar y pagar', state: 'pending' as const },
        ],
        boardLead: 'DuoWave',
        boardPerson: 'Lena',
        windows: 'Ventanas',
        openWindow: 'Abrir una ventana',
        openConfirm: 'Preguntar',
        windowTitle: 'Telegram',
        windowAbout: 'conectado',
        innerTitle: 'A quién escribir',
        innerOpen: 'Abrir una ventana desde la ventana',
        confirmTitle: '¿Desconectar Telegram?',
        confirmText: 'DuoWave dejará de escribirte y de recibir tareas de ahí. Puedes volver a conectarlo cuando quieras.',
        chips: ['Normal', 'Más corto', 'Con más detalle', 'Con chistes', 'Más estricto'],
        segments: ['Inicio', 'Lista', 'Catálogo'],
        filters: ['Todos', 'En el inicio', 'Hechos por ti'],
        chip: 'widget',
    },
};

export default words;
