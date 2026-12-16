// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/news.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/news';

const es: PartialTranslation<typeof ru> = {
    opmlTitleSpeaker: 'Noticias del altavoz',
    opmlTitleOwn: 'Noticias de DuoWave',
    noNewFeeds: 'El archivo no tiene fuentes nuevas.',
    title: 'Noticias',
    checkBusy: 'Abriendo fuentes…',
    check: 'Revisar fuentes',
    aboutSpeaker:
        'Di «¿Qué hay de nuevo?» y el altavoz leerá los titulares de estas fuentes y el modelo los resumirá. «Noticias de deportes» y otros temas del catálogo toman las fuentes de su tema. Sin fuentes, el altavoz cuenta las noticias.',
    aboutOwn:
        'Di «¿Qué hay de nuevo?» y DuoWave leerá los titulares de estas fuentes y el modelo los resumirá. «Noticias de deportes» y otros temas del catálogo toman las fuentes de su tema. Sin fuentes, no hay noticias.',
    yourFeeds: 'Tus fuentes',
    yourFeedsAside: (on: number, all: number) => `${on} de ${all} activadas`,
    noFeeds: 'Aún ninguna: añade una del catálogo de abajo o la tuya por dirección.',
    feedLabel: (name: string) => `Fuente ${name}`,
    remove: 'Quitar',
    catalog: 'Catálogo',
    topics: 'Temas del catálogo',
    readingCatalog: 'Leyendo el catálogo…',
    added: 'Añadida',
    add: 'Añadir',
    catalogNote: 'El catálogo se arma con listas abiertas (awesome-rss-feeds, Wikidata) y las fuentes de las propias publicaciones. Cada fuente se revisó desde el hogar.',
    ownFeed: 'Tu propia fuente',
    addressLabel: 'Dirección de fuente RSS o Atom',
    addressPlaceholder: 'Dirección RSS o Atom: https://…',
    look: 'Vista previa',
    headlines: (count: number, first: string) => `Ahora tiene ${count} titulares. Los primeros: ${first}`,
    topicLabel: 'Tema de la fuente',
    noTopic: 'Sin tema',
    alreadyHave: 'Ya la tienes',
    opmlTitle: 'Desde otro lector',
    opmlNote: 'Trae las fuentes de otro lector con un archivo OPML o guarda las tuyas para él.',
    opmlReading: 'Leyendo…',
    opmlImport: 'Abrir un archivo OPML',
    opmlExport: 'Guardar un archivo OPML',
};

export default es;
