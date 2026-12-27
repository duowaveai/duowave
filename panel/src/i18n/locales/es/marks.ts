// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/marks.ts (a person who checked it writes «// checked» here).

import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/marks';

const words: PartialTranslation<typeof ru> = {
    // The window with the file.
    start: 'Marcar',
    ready: 'Listo',
    title: 'Marcas',
    startOn: (title) => `Marcar en «${title}»`,
    empty: 'Señala un lugar del archivo y escribe qué hacer con él. Las marcas se juntan aquí.',
    none: 'No hay marcas.',
    waiting: 'Sin enviar',
    sent: 'Enviadas',
    count: (count) => `${count} ${plural(count, { one: 'marca', many: 'marcas', other: 'marcas' })}`,
    inFiles: (count) => `en ${count} ${plural(count, { one: 'archivo', many: 'archivos', other: 'archivos' })}`,
    send: 'Enviar',
    sendAll: 'Enviar todo',
    toList: 'A la lista',
    drop: (n) => `Quitar la marca ${n}`,
    more: (count) => `${count} más`,

    // The place.
    mark: (n, words) => (words ? `Marca ${n}: ${words}` : `Marca ${n}`),
    fresh: 'Marca nueva',
    page: (page) => `Página ${page}`,
    cell: (cell) => `celda ${cell}`,
    cells: (from, to) => `celdas ${from}–${to}`,
    part: 'Una parte de la página',
    whole: 'Todo el archivo',
    all: 'Todo',
    answerOf: (n) => `Respuesta a la pregunta ${n}`,
    secondOrWhole: 'Este segundo o todo el archivo',
    unpick: 'Quitar el lugar',

    // The line.
    show: {
        picture: 'Toca un lugar de la foto',
        first: 'Toca un lugar de la página',
        pdf: 'Toca un lugar de la página',
        page: 'Toca un lugar de la página',
        text: 'Selecciona palabras o un párrafo',
        markdown: 'Selecciona palabras o un párrafo',
        document: 'Selecciona palabras o un párrafo',
        message: 'Selecciona palabras o un párrafo',
        table: 'Toca una celda',
        film: 'Toca el fotograma o escribe',
        sound: 'Desliza por la pista',
    },
    here: '¿Qué cambiar aquí?',
    toWhole: '¿Qué hacer con todo el archivo?',
    change: 'Cambiar la marca',
    answer: 'Tu respuesta',
    noRoom: {
        many: 'De una vez se envían 50 marcas como máximo. Envía estas y empieza una lista nueva.',
        long: 'Demasiado largo para una marca, caben hasta 1000 caracteres.',
        all: 'Ya hay demasiado texto en las marcas. Envía estas y empieza una lista nueva.',
    },

    // The track of a film or a sound.
    play: 'Reproducir',
    pause: 'Pausa',
    track: 'Tiempo',

    // The task that makes them.
    doing: 'Haciendo los cambios',

    // What became of it.
    states: { wait: 'Espera', done: 'Hecho', asks: 'Falta tu respuesta', left: 'Sin hacer', said: 'Respondida en el chat' },
    was: 'Antes',
    became: 'Después',
    compare: 'Comparar las versiones',
};

export default words;
