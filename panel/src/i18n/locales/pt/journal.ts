// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/journal.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/journal';

const pt: PartialTranslation<typeof ru> = {
    keepNone: 'Não guardar',
    keepWeek: 'Uma semana',
    keepMonth: 'Um mês',
    keepYear: 'Um ano',
    keepDays: (days: number) => `${days} d`,
    noSessions: 'O hub não retornou as sessões. Tente de novo mais tarde.',

    stationTitle: 'Alto-falante',
    disconnected: (ago: string) => `desconectado ${ago}`,
    connected: (ago: string) => `conectado ${ago}`,
    firmware: 'firmware',
    events: 'eventos',
    canSpeak: 'pode falar',
    yandexOn: 'Nuvem do alto-falante conectada',
    yandexOff: 'Sem nuvem do alto-falante',

    noWords: 'Sem palavras',
    quote: (text: string) => `“${text}”`,
    quotePartial: (text: string) => `“${text}…”`,
    playAt: (time: string) => ` às ${time}`,
    noSteps: 'Sem etapas: o pedido terminou antes de começar.',

    keepLabel: 'Guardar o diário',
    keepAria: 'Por quanto tempo guardar o diário de pedidos',
    deleteAllNow: 'Todo o diário de pedidos será excluído agora.',
    deleteOlderNow: (days: number) => `Pedidos com mais de ${days} d serão excluídos agora.`,
    delete: 'Excluir',

    requests: 'Pedidos',
    notKept: 'não guardados',
    keptFor: (days: number) => `guardados por ${days} d`,
    emptyStation: 'Nada por enquanto. Pergunte ao alto-falante, e o pedido aparece aqui enquanto ele responde.',
    emptyComputer: 'Nada por enquanto. Toque em “Falar” e pergunte, e o pedido aparece aqui enquanto o DuoWave responde.',
    loading: 'Carregando…',
    more: 'Mais',

    noRightStation: 'O que foi dito ao alto-falante é visível para quem o administrador deu direito ao diário.',
    noRightComputer: 'O que foi dito ao DuoWave é visível para quem o administrador deu direito ao diário.',
    unsupported: 'Ainda não suportado',
    unsupportedEmpty: 'Vazio: tudo o que foi pedido foi atendido por alguém.',
    opened: (activator: 'word' | 'button' | 'answer' | 'text', name?: string) =>
        activator === 'word' ? `pela palavra “${name ?? '…'}”` : activator === 'button' ? 'pelo botão' : activator === 'answer' ? 'uma resposta a uma pergunta' : 'digitado',
    firstWord: (time: string) => `primeira palavra em ${time}`,
    tokens: (input: number, output: number, cached: number, rounds: number) =>
        `tokens ${input} → ${output}${cached ? `, ${cached} do cache` : ''}${rounds > 1 ? `, ${rounds} rodadas` : ''}`,
    deal: (seat: string, model: string, money: string) => [seat, model, money].filter(Boolean).join(' · '),

    thinkingTitle: 'Pensando',
    thinkingCard: (tokens: string, n: number) => `cartão ${tokens} ${plural(n, { one: 'token', other: 'tokens' })}`,
    thinkingFast: (step: string) => `atalho rápido: ${step}`,
    thinkingOpened: (groups: string) => `aberto: ${groups}`,
    thinkingRounds: (n: number) => `${n} ${plural(n, { one: 'rodada', other: 'rodadas' })}`,
    thinkingFirstWord: (time: string) => `primeira palavra ${time}`,
    thinkingShadow: {
        hit: 'cartão na sombra: seria suficiente',
        miss: 'cartão na sombra: não seria suficiente',
        none: 'cartão na sombra: sem necessidade de ferramentas',
    },
    thinkingWaits: (n: number) => `esperas: ${n}`,
    thinkingNext: {
        cut: 'interrompeu',
        repeated: 'repetiu',
        not_that: 'não é isso',
        answered: 'respondeu à pergunta',
    },
    thinkingGroups: {
        weather: 'clima',
        news: 'notícias',
        calendar: 'agenda',
        timers: 'temporizadores',
        alarms: 'alarmes',
        memory: 'memória',
        works: 'tarefas',
        music: 'música',
        radio: 'rádio',
        sound: 'som',
    },
};

export default pt;
