// French: a draft by scripts/i18n/draft-panel.mjs from en/placementMap.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/placementMap';

const fr: PartialTranslation<typeof ru> = {
    modelsTitle: 'Modèles et agents',
    modelsSub: 'ChatGPT, DeepSeek…',
    serviceTitle: 'Service cloud',
    alice: 'Enceinte',
    columnTitle: 'Enceinte',
    columnSub: 'écoute et parle',
    computerTitle: 'Ordinateur',
    pcOffSub: 'peut être éteint',
    pcHelpsSub: 'aide',
    homeSubPc: 'enceinte et ordinateur sur votre réseau',
    captionPc: 'L’écoute et la voix fonctionnent chez vous, sur l’ordinateur. Seul le texte de la requête part vers le modèle et le service cloud.',
    homeSubStation: 'juste l’enceinte, sans ordinateur',
    captionStation: 'Le hub fonctionne sur l’enceinte elle-même. L’enceinte ou le cloud écoute et parle, comme vous voulez, et un modèle cloud réfléchit.',
    homeSubTogether: 'enceinte et ordinateur ensemble',
    captionTogether: 'Tant que l’ordinateur est allumé, il reconnaît la parole et prononce les réponses. Quand il est éteint, le cloud ou l’enceinte s’en charge, l’enceinte ne reste jamais silencieuse.',
    capEar: 'Écoute',
    capVoice: 'Voix',
    capConn: 'Connexions',
    silent: 'La voix n’a nulle part où aller : le hub fonctionne sur l’ordinateur, et l’ordinateur dort.',
    mapLabel: (text: string) => `Schéma : où va la voix. ${text}`,
    zoneHome: 'Maison',
    zoneCloud: 'Cloud',
    zoneCloudSub: 'via internet',
    legendHome: 'reste à la maison',
    legendNet: 'via internet',
    legendGateway: 'hub',
    legendSettings: 'paramètres',
    hears: 'Écoute',
    thinks: 'Réfléchit',
    speaks: 'Parle',
};

export default fr;
