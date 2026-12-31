// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/routes.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/routes';

const es: PartialTranslation<typeof ru> = {
    whoAnswers: 'Quién responde',
    pillOwn: 'propio',
    pillOwnYandex: 'propio + altavoz',
    pillYandex: 'Altavoz',
    pillYandexOwn: 'Altavoz + propio',
    pillOff: 'desactivado',
    noteOwn: 'solo responde nuestro código',
    noteOwnYandex: 'primero el nuestro, y el altavoz toma lo que no conoce',
    noteYandex: 'se entrega por completo al altavoz',
    noteOff: 'nadie: la petición va a «Aún no disponible»',
    musicOwn: 'solo tu carpeta «Música» y las apps de música',
    musicOwnYandex: 'primero tu carpeta «Música», y lo que no esté en ella lo pone el altavoz',
    musicFolder: 'Carpeta «Música»',
    musicEmpty: 'Aún está vacía. Pon aquí tus canciones',
    musicAlso: {
        mac: (name: string) => `También suena la carpeta «Música» del Mac «${name}»`,
        computer: (name: string) => `También suena la carpeta «Música» de la computadora «${name}»`,
    },
    waitingGateway: 'Esperando el hub…',
    search: 'Buscar',
    searchLabel: 'Buscar capacidades',
    changeSuffix: ', cambiar',
    served: (mine: number, yandex: number) => `por nosotros ${mine}, por el altavoz ${yandex}`,
    noRequests: 'aún no hay peticiones',
    noOwnImplementation: 'no hay implementación propia',
    nothingFound: 'No se encontró nada.',
    relayNote: 'El modo actual es «Altavoz»: esto funciona en «Altavoz + tu IA» y «Tu IA». ',
    ownNote: 'El modo actual es «Tu IA»: los pasos de «Altavoz» se omiten, y en «Altavoz + tu IA» funcionan tal cual. ',
    mayEditNote: 'Toca una fila para elegir quién responde. La elección se aplica de inmediato, sin reiniciar. ',
    adminOnlyNote: 'Solo el dueño puede elegir quién responde. ',
    envDefault: 'ROUTES en .env sigue siendo el valor predeterminado para una base de datos nueva.',
    envChanged: ' Ahora están aplicados los cambios del panel. ',
    envIsDefault: ' Ahora está aplicado el valor predeterminado. ',
    count: (n: number) => `${n} ${plural(n, { one: 'capacidad', many: 'capacidades', other: 'capacidades' })}.`,
    sheetLabel: (title: string) => `Quién responde: ${title}`,
    close: 'Cerrar',
    withoutYandexInOwn: 'El altavoz no responde en «Tu IA».',
    willBecome: (to: string, from: string) => `Pasará a ser «${to}» en vez de «${from}»`,
    applying: 'Aplicando…',
    apply: 'Aplicar',
    cancel: 'Cancelar',
    adminOnly: 'Solo el dueño puede elegir quién responde.',
};

export default es;
