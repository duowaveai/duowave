// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/setVoice.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setVoice';

const pt: PartialTranslation<typeof ru> = {
    hearing: 'Audição',
    voice: 'Voz',
    whereHear: 'Onde reconhecer',
    whereHearLabel: 'Onde reconhecer a fala',
    whereSpeak: 'Onde falar',
    whereSpeakLabel: 'Onde falar as respostas',
    sideHere: 'No computador',
    sideCloud: 'Na nuvem',
    bridge: 'Ouvir pela internet enquanto baixa',
    cloudService: 'Serviço na nuvem',
    modelServing: 'Ouvindo agora',
    modelBetter: 'Mais preciso para o seu idioma',
    modelFirst: 'O primeiro para o seu idioma',
    modelSub: (note: string, mb: number) => `${note}, ${mb} MB`,
    modelReady: 'baixado',
    choose: 'Escolher',
    download: 'Baixar',
    chooseModel: (title: string) => `Escolher ${title}`,
    downloadModel: (title: string) => `Baixar ${title}`,
    languageNeeds: (language: string) => `O idioma “${language}” precisa de outro modelo`,
    languageNeedsSub: 'Baixa uma vez e começa sozinho',
    allHearing: 'Todos os modelos de audição',
    hearingModels: 'Modelos de audição',
    where: 'Onde funciona',
    whereCloud: 'Na nuvem',
    whereYandex: 'Alto-falante com Yandex',
    whereNone: 'Em lugar nenhum ainda',
    answerVoice: 'Voz da resposta',
    change: 'Alterar',
    noVoice: 'Sem voz',
    aliceVoice: 'Alto-falante',
    cloudVoice: 'Voz da nuvem',
    computerVoice: 'Voz do computador',
    reading: 'Lendo o que ouve e fala agora',
    samplePhrase: 'Olá! É assim que soa a voz com que eu respondo.',
};

export default pt;
