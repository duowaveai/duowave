// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/sense.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/sense';

const words: PartialTranslation<typeof ru> = {
    reading: 'Lendo…',
    // «How it learns»
    learnTitle: 'Como aprende',
    learn: 'Aprender de noite',
    learnAbout:
        'De noite, o sono procura no registro de eventos onde você corrigiu o Sense ou a janela de conversa, e encontra exemplos e mudanças de limite — por regras simples, sem modelo. Uma noite pode ser iniciada agora em Memória → Sono.',
    learnOff: 'Desligado: o Sense decide como o código diz.',
    apply: 'Aplicar sozinho',
    applyAbout: 'O que a noite encontra entra em uso na hora, e pode ser removido aqui. Desligado — cada um espera o “Aceitar”.',
    onlySee: 'Só quem pode mudar as configurações pode mudar isto.',
    // «Awaiting a decision»
    waitingTitle: (n: number) => `Aguardando decisão · ${n}`,
    waitingAbout: 'Até ser aceito, o Sense não usa.',
    accept: 'Aceitar',
    reject: 'Rejeitar',
    acceptAll: 'Aceitar tudo',
    rejectAll: 'Rejeitar tudo',
    // «In use»
    inUseTitle: 'Em uso',
    noneInUse: 'Ainda nada: o Sense decide como o código diz.',
    remove: 'Remover',
    reset: 'Voltar como era',
    resetTitle: 'Voltar como era?',
    resetText:
        'Todos os exemplos e mudanças de limite agora em uso vão embora, e o Sense volta a decidir como o código diz. O que aguarda decisão fica.',
    resetOk: 'Voltar',
    // An example
    forSense: 'Sense',
    forWindow: 'Janela de conversa',
    rights: {
        self: 'responder sozinho',
        new: 'uma nova tarefa para o agente',
        work: 'para a tarefa de que se trata',
        take: 'dito à casa: pegue',
    },
    whys: {
        undone: 'a tarefa foi parada na hora',
        moved: 'as palavras foram para outra tarefa',
        gave_away: 'a pessoa deu a tarefa por conta própria',
        asked_agent: 'pediram o agente',
        again: 'repetido com a palavra de ativação',
    },
    // Thresholds
    thresholdsTitle: 'Limites',
    thresholdsAbout:
        'Uma noite move um limite em até 0,05, e só depois de 20 decisões desde seu último movimento: escolhas erradas acima dele sobem o limite, respostas “sozinho” corrigidas logo abaixo o descem.',
    keys: {
        agent: 'Dar ao agente',
        small: (lang: string) => `Modelo pequeno · ${lang}`,
        seat: (lang: string) => `Assento do Sense · ${lang}`,
    },
    keyAbout: {
        agent: 'Quão certo o Sense precisa estar para dar uma tarefa ao agente por conta própria.',
        small: 'Quão certo o modelo pequeno precisa estar para sua resposta valer.',
        seat: 'Quão certo o modelo do assento do Sense precisa estar para sua resposta valer.',
    },
    value: (now: string, code: string, tuned: boolean) => (tuned ? `${now} · no código ${code}` : `${now}, como no código`),
    bounds: (min: string, max: string) => `de ${min} a ${max}`,
    // A threshold's move: “Give to the agent: 0.85 → 0.87” (screens/set/sense-words.ts).
    move: (name: string, from: string, to: string) => `${name}: ${from} → ${to}`,
    moveWhy: (wrong: number, missed: number, decisions: number) =>
        `erradas acima do limite: ${wrong}, corrigidas abaixo: ${missed}, decisões: ${decisions}`,
    removeMove: (then: string) => `Remover — volta a ${then}`,
    // «Last 7 days»
    weekTitle: 'Últimos 7 dias',
    weekAbout: 'Do registro de eventos.',
    picks: 'Para onde foram as palavras',
    by: {
        sense: 'Sense',
        face: 'A pessoa',
        reader: 'Leitura da frase',
        rules: 'Regras',
    },
    decisions: 'Decisões do Sense',
    corrections: 'Correções',
    moved: 'Palavras movidas',
    receipts: 'Disse “feito” sem nada que confirmasse',
    offers: 'Ofereceu dar ao agente',
    offersLine: (yes: number, no: number, late: number) => `sim ${yes} · não ${no} · tarde ${late}`,
    window: 'Janela de conversa',
    windowLine: (taken: number, dropped: number, missed: number) => `pegou ${taken} · não pegou ${dropped} · à toa ${missed}`,
};

export default words;
