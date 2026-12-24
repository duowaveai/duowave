// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/appPlaces.ts (a person who checked it writes «// checked» here).
// «More», the setup of the places. How many are in sight is decided in shell/app-places.ts (SIDE_ROWS, DOCK_WIDE,
// DOCK_NARROW): the numbers in words are the same.
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/appPlaces';

const words: PartialTranslation<typeof ru> = {
    more: 'Más',
    moreCount: (n: number) => `${n} más`,
    moreApps: 'Más apps',
    fold: 'Mostrar menos',
    pageComes: 'La app se está cargando',
    pageAway: 'El hub no responde. La página se abrirá cuando vuelva.',
    title: 'Apps en el menú',
    setup: 'Qué mostrar a la izquierda y abajo',
    tune: 'Personalizar',
    side: 'A la izquierda',
    dock: 'Abajo',
    inSide: (app: string) => `${app}, a la izquierda`,
    inDock: (app: string) => `${app}, abajo`,
    drag: 'Arrastra para reordenar',
    move: (app: string) => `${app}: muévela con las flechas arriba y abajo`,
    moved: (app: string, at: number, of: number) => `${app}: posición ${at} de ${of}`,
    under: 'en «Más»',
    sideNote: 'Con más de seis apps se ven las cinco primeras y las demás se despliegan.',
    dockNote: (n: number) => `En esta pantalla caben ${n} apps abajo. Si eliges más, el último botón pasa a ser «Más».`,
    dockEverywhere: 'En una computadora caben cuatro apps y en un teléfono, dos. Las demás van a «Más».',
    appsCome: 'Las apps se están cargando',
    away: 'El hub no responde. Podrás configurar el menú cuando vuelva.',
    none: 'Aquí aparecerán las apps que tienen su propia página.',
    newApps: 'Apps nuevas',
    after: 'Tras la instalación, poner la app',
    afterAbout: 'Solo las apps con página propia',
    afterAsks: 'Donde pida la app',
    afterSide: 'A la izquierda',
    afterNone: 'En ningún sitio',
    where: 'Dónde mostrarla',
    whereSide: 'En la lista de la izquierda',
    whereDock: 'Abajo',
    whole: 'Todas las apps del menú',
    news: (n: number) => `${n} ${plural(n, { one: 'nuevo', many: 'nuevos', other: 'nuevos' })}`,
    hasNews: 'Hay novedades',
    showNews: 'Mostrar el número',
    showNewsAbout: 'Cuántas novedades hay en la app',
    newsOf: (app: string) => `${app}, número de novedades`,
};

export default words;
