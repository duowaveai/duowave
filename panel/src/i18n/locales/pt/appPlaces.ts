// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/appPlaces.ts (a person who checked it writes «// checked» here).
// «More», the setup of the places. How many are in sight is decided in shell/app-places.ts (SIDE_ROWS, DOCK_WIDE,
// DOCK_NARROW): the numbers in words are the same.
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/appPlaces';

const words: PartialTranslation<typeof ru> = {
    more: 'Mais',
    moreCount: (n: number) => `Mais ${n}`,
    moreApps: 'Mais apps',
    fold: 'Mostrar menos',
    pageComes: 'O app está carregando',
    pageAway: 'O hub não responde. A página abre quando ele voltar.',
    title: 'Apps no menu',
    setup: 'O que mostrar à esquerda e embaixo',
    tune: 'Personalizar',
    side: 'À esquerda',
    dock: 'Embaixo',
    inSide: (app: string) => `${app}, à esquerda`,
    inDock: (app: string) => `${app}, embaixo`,
    drag: 'Arraste para reordenar',
    move: (app: string) => `${app}: mova com as setas para cima e para baixo`,
    moved: (app: string, at: number, of: number) => `${app}: posição ${at} de ${of}`,
    under: 'em “Mais”',
    sideNote: 'Com mais de seis apps, aparecem os cinco primeiros e os demais ficam recolhidos.',
    dockNote: (n: number) => `Nesta tela cabem ${n} apps embaixo. Se você escolher mais, o último botão vira “Mais”.`,
    dockEverywhere: 'Cabem quatro apps no computador e dois no celular. Os demais vão para “Mais”.',
    appsCome: 'Os apps estão carregando',
    away: 'O hub não responde. Você poderá configurar o menu quando ele voltar.',
    none: 'Os apps que têm uma página própria aparecem aqui.',
    newApps: 'Novos apps',
    after: 'Depois de instalar, colocar o app',
    afterAbout: 'Só apps com página própria',
    afterAsks: 'Onde o app pedir',
    afterSide: 'À esquerda',
    afterNone: 'Em lugar nenhum',
    where: 'Onde mostrar',
    whereSide: 'Na lista à esquerda',
    whereDock: 'Embaixo',
    whole: 'Todos os apps do menu',
    news: (n: number) => `${n} ${plural(n, { one: 'novo', many: 'novos', other: 'novos' })}`,
    hasNews: 'Há novidades',
    showNews: 'Mostrar o número',
    showNewsAbout: 'Quantas novidades há no app',
    newsOf: (app: string) => `${app}, número de novidades`,
};

export default words;
