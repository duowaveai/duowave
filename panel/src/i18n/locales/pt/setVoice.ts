// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/setVoice.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setVoice';

const pt: PartialTranslation<typeof ru> = {
    hearing: 'Audição',
    voice: 'Voz',
    bridge: 'Ouvir pela internet enquanto baixa',
    modelServing: 'Ouvindo agora',
    modelBetter: 'Mais preciso para o seu idioma',
    modelFirst: 'O primeiro para o seu idioma',
    modelSub: (note: string, mb: number) => `${note}, ${mb} MB`,
    choose: 'Escolher',
    download: 'Baixar',
    downloadModel: (title: string) => `Baixar ${title}`,
    languageNeeds: (language: string) => `O idioma “${language}” precisa de outro modelo`,
    languageNeedsSub: 'Baixa uma vez e começa sozinho',
    allHearing: 'Todos os modelos de audição',
    hearingModels: 'Modelos de audição',
    where: 'Onde funciona',
    whereCloud: 'Na nuvem',
    whereYandex: 'Alto-falante com Yandex',
    whereNone: 'Em lugar nenhum ainda',
    change: 'Alterar',
    noVoice: 'Sem voz',
    aliceVoice: 'Alto-falante',
    cloudVoice: 'Voz da nuvem',
    computerVoice: 'Voz do computador',
    reading: 'Lendo o que ouve e fala agora',
    samplePhrase: 'Olá! É assim que soa a voz com que eu respondo.',
};

export default pt;
