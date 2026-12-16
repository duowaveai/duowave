// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/news.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/news';

const pt: PartialTranslation<typeof ru> = {
    opmlTitleSpeaker: 'Notícias do alto-falante',
    opmlTitleOwn: 'Notícias do DuoWave',
    noNewFeeds: 'Não há novos feeds no arquivo.',
    title: 'Notícias',
    checkBusy: 'Abrindo feeds…',
    check: 'Verificar feeds',
    aboutSpeaker:
        'Diga “Quais são as novidades?”, e o alto-falante lê as manchetes destes feeds e o modelo as reconta. “Notícias de esportes” e outros tópicos do catálogo usam os feeds do seu tema. Sem feeds, o alto-falante conta as notícias.',
    aboutOwn:
        'Diga “Quais são as novidades?”, e o DuoWave lê as manchetes destes feeds e o modelo as reconta. “Notícias de esportes” e outros tópicos do catálogo usam os feeds do seu tema. Sem feeds, não há notícias.',
    yourFeeds: 'Seus feeds',
    yourFeedsAside: (on: number, all: number) => `${on} de ${all} ativados`,
    noFeeds: 'Nenhum ainda: adicione um do catálogo abaixo, ou o seu próprio por endereço.',
    feedLabel: (name: string) => `Feed ${name}`,
    remove: 'Remover',
    catalog: 'Catálogo',
    topics: 'Tópicos do catálogo',
    readingCatalog: 'Lendo o catálogo…',
    added: 'Adicionado',
    add: 'Adicionar',
    catalogNote: 'O catálogo é montado a partir de listas abertas (awesome-rss-feeds, Wikidata) e dos feeds das próprias publicações. Cada feed foi verificado de casa.',
    ownFeed: 'Seu próprio feed',
    addressLabel: 'Endereço do feed RSS ou Atom',
    addressPlaceholder: 'Endereço RSS ou Atom: https://…',
    look: 'Visualizar',
    headlines: (count: number, first: string) => `Ele tem ${count} manchetes agora. As primeiras: ${first}`,
    topicLabel: 'Tema do feed',
    noTopic: 'Sem tema',
    alreadyHave: 'Já adicionado',
    opmlTitle: 'De outro leitor',
    opmlNote: 'Traga feeds de outro leitor como um arquivo OPML, ou salve os seus para ele.',
    opmlReading: 'Lendo…',
    opmlImport: 'Abrir um arquivo OPML',
    opmlExport: 'Salvar um arquivo OPML',
};

export default pt;
