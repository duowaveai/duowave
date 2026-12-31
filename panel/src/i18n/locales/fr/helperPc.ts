// French: a draft by scripts/i18n/draft-panel.mjs from en/helperPc.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/helperPc';

const fr: PartialTranslation<typeof ru> = {
    watchTitle: 'Je surveille l’enceinte',
    reportTitle: 'Rapport pour les développeurs',
    reportAbout: 'Quelque chose ne fonctionne pas — rassemblez un rapport et envoyez-le-nous. Il contient la version, le système et la fin du journal ; les mots de passe, les clés, le dossier personnel, votre nom et votre e-mail sont retirés.',
    reportCollect: 'Rassembler le rapport',
    reportCopied: 'Le rapport est copié — collez-le dans un e-mail ou un message.',
    reportSelect: 'Impossible de le copier : sélectionnez le texte ci-dessous et copiez-le.',
    modelsLabel: 'Modèles sur cet ordinateur',
    hearingTitle: 'Ouïe sur cet ordinateur',
    hearingTitle__mac: 'Ouïe sur ce Mac',
    hearingAbout: 'modèles de reconnaissance que l’enceinte emprunte à l’ordinateur',
    hearingAbout__mac: 'modèles de reconnaissance que l’enceinte emprunte au Mac',
    voicesTitle: 'Voix sur cet ordinateur',
    voicesTitle__mac: 'Voix sur ce Mac',
    voicesAbout: 'toutes prêtes et les vôtres, dont l’enceinte se sert via l’ordinateur',
    sharesTitle: 'Ce que cet ordinateur donne à la maison',
    sharesNothing: 'rien n’est branché pour le moment',
    sharesSensitive: 'Désactivé par défaut : la maison ne reçoit une caméra, un micro et des appareils « clavier » que si vous les activez ici.',
    sharesAdminOnly: 'Seul le propriétaire peut modifier cela.',
};

export default fr;
