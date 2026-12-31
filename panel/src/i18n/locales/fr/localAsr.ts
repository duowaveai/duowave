// French: a draft by scripts/i18n/draft-panel.mjs from en/localAsr.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/localAsr';

const fr: PartialTranslation<typeof ru> = {
    backendMetal: 'le GPU du Mac',
    backendVulkan: 'le GPU',
    backendCuda: 'le GPU NVIDIA',
    backendRocm: 'le GPU AMD',
    backendCpu: 'le processeur',
    backendThis: 'cet ordinateur',
    backendThis__mac: 'ce Mac',

    downloading: (done: number, total: number) => `téléchargement du modèle · ${done} sur ${total} Mo`,
    loadingWhile: (serving: string) => `chargement d’un nouveau modèle pendant que ${serving} continue de fonctionner`,
    loading: 'chargement du modèle…',
    readyHere: (where: string, device: string, fallback: string) => `fonctionne ici, sur ${where}${device}${fallback}`,
    gpuFailed: ', le GPU a échoué',
    failedServing: (serving: string) => `${serving} fonctionne, et le nouveau n’a pas démarré`,
    failed: 'ne fonctionne pas',
    noModel: 'aucun modèle sélectionné',

    titleFailed: 'L’écoute n’a pas démarré',
    titleSetup: 'Préparation de l’écoute',
    downloadingNote: 'Téléchargement du modèle de reconnaissance vocale une seule fois. Ensuite, il fonctionne sur cet ordinateur, hors ligne.',
    downloadingNote__mac: 'Téléchargement du modèle de reconnaissance vocale une seule fois. Ensuite, il fonctionne sur ce Mac, hors ligne.',
    progressLabel: 'Modèle de reconnaissance',
    notStarted: 'La reconnaissance n’a pas démarré.',
    listening: (serving: string) => `${serving} écoute pour le moment.`,
    retrying: 'Nouvel essai…',
    retry: 'Réessayer',
};

export default fr;
