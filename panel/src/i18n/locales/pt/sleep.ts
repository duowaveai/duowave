// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/sleep.ts (a person who checked it writes «// checked» here).
import { formatList, plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/sleep';

const conversations = (n: number) => `${n} ${plural(n, { one: 'conversa', other: 'conversas' })}`;

const pt: PartialTranslation<typeof ru> = {
    nightManual: (day: string, time: string) => `Sono manual · ${day}, ${time}`,
    nightAt: (day: string) => `Noite de ${day}`,
    running: 'Em andamento…',
    rolledBack: 'Desfeita. Tudo o que ela fez foi restaurado.',
    didNothing: 'Não fez nada.',
    stateDone: 'feito',
    stateNothing: 'sem trabalho',
    stateWaiting: 'esperando',
    stateFailed: 'falhou',
    orderMerge: (said: string) => `Duplicata unida: ${said}`,
    orderClose: (said: string) => `Não é mais assim: ${said}`,
    orderPast: (said: string) => `Movido para o histórico: ${said}`,
    orderDate: (said: string) => `Uma data no lugar de “amanhã”: ${said}`,
    orderAlias: (summary: string) => `Outro nome: ${summary}`,
    orderImportance: (said: string) => `Importância recalculada: ${said}`,
    orderRewrite: (said: string) => `Reescrito: ${said}`,
    quote: (text: string) => `“${text}”`,
    diary: (name: string, day: string) => `Diário: ${name} · ${day}`,
    homeSummary: (day: string) => `Resumo do dia para a casa · ${day}`,

    offTitle: 'A reflexão está desligada',
    offAbout:
        'Ligue-a e, à noite, a memória pensa sobre as conversas do dia: une duplicatas, fecha o que ficou para trás e escreve um resumo do dia. De manhã, o relatório está aqui, e qualquer mudança pode ser desfeita.',
    turnOn: 'Ligar',
    nights: 'Noites',
    sleeping: 'Dormindo…',
    runNow: 'Rodar o sono agora',
    sleepAt: (time: string, owner: string) => `O sono começa às ${time} no relógio de ${owner}, se uma parte ligada tiver trabalho.`,
    sleepingNow: 'Dormindo agora.',
    pendingList: (n: number) => `Esperando a reflexão: ${conversations(n)}.`,
    pickModel: 'Escolha o modelo de memória',
    reading: 'Lendo…',
    noNights: 'Ainda não há noites. Uma noite sem conversas passa sem trabalho.',
    unfinished: 'não terminada',

    nightTitle: 'Noite',
    rollbackTitle: 'Desfazer a noite?',
    rollbackText: (parts: string[]) =>
        parts.length === 0
            ? 'Tudo o que foi feito nesta noite volta como estava, e o que a noite leu, a próxima noite lê de novo.'
            : parts.length === 1
              ? `Tudo o que a parte do sono “${parts[0]}” fez nesta noite volta como estava, e o que ela leu, a próxima noite lê de novo.`
              : `Tudo o que as partes do sono ${formatList(parts.map((part) => `“${part}”`))} fizeram nesta noite volta como estava, e o que elas leram, a próxima noite lê de novo.`,
    rollbackOk: 'Desfazer',
    undone: 'desfeito',
    undo: 'Desfazer',
    span: (from: string, to: string) => `${from}–${to}`,
    spanSince: (from: string) => `desde ${from}`,
    headManual: (day: string) => `Sono manual, ${day}`,
    headNight: (day: string) => `Noite de ${day}`,
    runningSpan: (span: string) => `Em andamento ${span}`,
    attempts: (n: number) => `tentativas: ${n}`,
    thought: (n: number) => `pensado: ${conversations(n)}`,
    rollBackNight: 'Desfazer a noite',
    rolledBackAt: (time: string) =>
        `A noite foi desfeita às ${time}. Tudo o que ela fez foi restaurado, e o que ela leu, a próxima noite lê de novo.`,
    parts: 'Partes do sono',
    partsRunning: 'As partes do sono ainda estão trabalhando…',
    partsSilent: 'As partes do sono não disseram nada.',
    orderGroup: (n: number) => `Ordem · ${n}`,
    lessonsGroup: (n: number) => `Lições das tarefas · ${n}`,
    lessonsAbout: 'Uma lição só é usada nas tarefas da pasta quando é aceita. Uma rejeitada nunca mais é proposta.',
    lessonAccept: 'Aceitar',
    lessonReject: 'Rejeitar',
    lessonWaits: 'aguardando decisão',
    lessonAccepted: 'aceita',
    lessonRejected: 'rejeitada',
    lessonClosed: 'não é mais assim',
    lessonNoFolder: 'a pasta não existe mais',
    notesGroup: (n: number) => `Resumos do dia · ${n}`,
    summaryOrDiary: 'Um resumo ou um diário',
    nextStep: 'Conclusões, lições dos personagens e planos para amanhã vêm no próximo passo da reflexão.',

    cloudTitle: 'Pensar na nuvem?',
    cloudText: (title: string) => `As conversas que a memória pensa irão para ${title}. Um modelo em casa dispensa isso.`,
    cloudOk: 'Permitir',
    brainName: 'o modelo das respostas',
    nowThinking: (title: string, model: string, where: string) => `${title}, ${model}, pensa agora ${where}`,
    whereCloud: 'na nuvem. O que pensa vai para lá.',
    whereHome: 'em casa. Nada sai daqui.',
    noHomeModel: 'Não há modelo em casa, então a memória espera. Escolha um da nuvem na lista ou adicione um em casa.',
    noBrainModel: 'Nenhum modelo foi escolhido na página “Modelo”, então a memória espera.',
    modelGone: 'Este modelo não está mais na página “Modelo”, então a memória espera. Escolha outro.',
    modelTitle: 'Modelo de memória',
    modelAbout:
        'Ele pensa pela memória: a reflexão à noite, depois a revisão das conversas. É escolhido à parte do modelo das respostas, em casa ou na nuvem.',
    addHomeModel: 'Um modelo em casa é adicionado na página “Modelo”: Ollama ou LM Studio neste computador.',
    optionHome: 'Próprio, em casa',
    optionHomeIs: (title: string, model: string) => `Próprio, em casa: ${title}, ${model}`,
    optionBrain: 'Igual ao das respostas',
    optionBrainIs: (title: string, model: string) => `Igual ao das respostas: ${title}, ${model}`,
    optionModel: (title: string, model: string) => `${title}, ${model}`,
    groupHome: 'Em casa',
    groupCloud: 'Na nuvem',
    notInBrain: (model: string) => `${model}: não está na página “Modelo”`,

    settingsTitle: 'Sono e reflexão',
    waitingHere: 'Espera o modelo de memória. Ele é escolhido acima, em “Como lembramos”.',
    thinkerUsing: (title: string, model: string, cloud: boolean) =>
        `O modelo de memória ${title}, ${model}, pensa ${cloud ? 'na nuvem' : 'em casa'}.`,
    sleepLabel: 'Sono',
    sleepAbout: (owner: string, zone: string | null) =>
        `À noite, numa hora tranquila no relógio de ${owner}${zone ? ` (${zone})` : ''}, se uma parte ligada tiver trabalho.`,
    sleepTimeLabel: 'Hora do sono',
    runNowTitle: 'Dormir agora',
    runNowAbout: 'Rodar o sono sem esperar a noite.',
    runShort: 'Rodar',
    reflection: 'Reflexão',
    reflectionDefault: 'Desligada por padrão.',
    reflectionAbout:
        'À noite, pensa sobre as conversas do dia. De manhã, o relatório está em “Da noite”, qualquer mudança pode ser desfeita, e a noite inteira desfeita.',
    partOrder: 'Ordem',
    partOrderAbout:
        'Une duplicatas, fecha o que ficou para trás, liga outros nomes, transforma “amanhã” em datas, move o passado para o histórico e recalcula a importância.',
    partDay: 'Resumo do dia',
    partDayAbout: 'Escreve um resumo curto para a casa e um registro no diário do personagem que falou, na voz dele.',
    workLessons: 'Lições das tarefas',
    workLessonsDefault: 'Desligadas por padrão.',
    workLessonsAbout:
        'À noite, lê o que aconteceu nas pastas de tarefas durante o dia e propõe lições: como os testes rodam aqui, onde há uma armadilha, o que a pessoa corrigiu. De manhã, elas são aceitas ou rejeitadas em “Da noite”.',
    senseLessons: 'O Sense aprende',
    senseLessonsDefault: 'Desligado por padrão.',
    senseLessonsAbout:
        'À noite, procura no registro de eventos onde você corrigiu o Sense e a janela de conversa, e propõe exemplos e ajustes de limiares. Eles são aceitos em Configurações → Sense.',
    senseGroup: (n: number) => `O Sense aprende · ${n}`,
    senseAbout: 'O que ele encontrou só é usado quando aceito em Configurações → Sense (ou com “Aplicar sozinho” ligado lá).',
    senseStates: {
        proposed: 'aguardando decisão',
        applied: 'em uso',
        rejected: 'rejeitado',
        removed: 'removido',
        reset: 'de volta como estava',
        rolled_back: 'desfeito',
        gone: 'não é mais guardado',
    },
    senseWindow: 'janela',
    nextStepShort: 'Conclusões, lições dos personagens e planos para amanhã vêm no próximo passo.',
};

export default pt;
