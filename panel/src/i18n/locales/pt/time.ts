// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/time.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/time';

const words: PartialTranslation<typeof ru> = {
    picture: 'O dia em casa, com as horas de silêncio',
    night: 'Silêncio',
    day: 'O DuoWave pode falar primeiro',
    dayAll: 'Sem horas de silêncio',
    fromChip: 'De',
    toChip: 'Até',
    fromLabel: 'Início das horas de silêncio',
    toLabel: 'Fim das horas de silêncio',
    now: (time: string) => `Agora ${time}`,
    dnd: 'Não perturbe',
    dndOn: (at: string) => `Silêncio até ${at}: DuoWave, agentes e aplicativos só respondem. As novidades esperam.`,
    dndOff: 'Ligue quando precisar de silêncio agora. Desliga sozinho depois de 12 horas.',
    quiet: 'Horas de silêncio',
    quietAbout: 'Nesse horário, o DuoWave, os agentes e os apps só respondem e nunca falam primeiro. As notícias esperam até de manhã.',
    quietOff: 'Desligadas: o DuoWave, os agentes e os apps podem falar a qualquer hora.',
    when: 'Quando fica em silêncio',
    until: 'até',
    zone: 'Fuso horário',
    zoneAbout: 'As horas de silêncio, as agendas, o trabalho noturno e a hora nas respostas seguem esse fuso.',
    zoneOwn: 'Igual a este computador',
    zoneOwn__mac: 'Igual a este Mac',
    zoneOwnStation: 'Igual ao alto-falante',
    zoneNone: 'Não escolhido',
    zoneNoneAbout: 'Este computador não informou o fuso horário. Escolha onde você mora.',
    zoneNoneAbout__mac: 'Este Mac não informou o fuso horário. Escolha onde você mora.',
    zonePick: 'Escolher o fuso horário',
    zoneSearch: 'Cidade ou país',
    zoneNotFound: 'Nada encontrado. Tente um país ou uma cidade maior.',
    zoneMore: (n: number) => `Mostrando os primeiros ${n}. Refine a busca.`,
    nightWork: 'Trabalho noturno',
    nightAbout: 'O Deevi organiza a memória e as lições enquanto você dorme.',
    schedule: 'Agenda',
    toTime: 'Horas de silêncio e agenda',
    toTimeSub: 'Quando o agente fica em silêncio, o que ele monitora, lembretes e tarefas com horário',
};

export default words;
