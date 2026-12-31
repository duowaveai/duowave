// French: a draft by scripts/i18n/draft-panel.mjs from en/updates.ts (a person who checked it writes «// checked» here).
// A phrase about a device is whole for each case: `mac`, `computer`, `speaker` (device-word.ts).

import { plural } from '../../format';

const WILL: Record<number, string> = { 2: 'Deux appareils à mettre à jour', 3: 'Trois appareils à mettre à jour', 4: 'Quatre appareils à mettre à jour' };

export default {
    lead: 'Quelle version est installée sur chaque appareil.',

    // A new version is out. `names`: “Mac in the study and speaker “Kitchen””
    out: (version: string) => `La version ${version} est sortie`,
    urgent: (version: string) => `Mise à jour urgente ${version}`,
    will: (names: string, _several: boolean) => `À mettre à jour : ${names}`,
    willCount: (n: number) => WILL[n] ?? plural(n, { one: `${n} appareil à mettre à jour`, other: `${n} appareils à mettre à jour` }),
    now: (version: string) => `Version installée : ${version}`,
    whatsNew: 'Nouveautés',
    whatsNewIn: (version: string) => `Nouveautés de la version ${version}`,
    whatsNewHere: 'Nouveautés de cette version',
    all: 'Tout mettre à jour',
    one: 'Mettre à jour',
    onlyOwner: 'Seul le propriétaire peut faire la mise à jour.',
    urgentAuto: 'Elle corrige quelque chose d’important. DuoWave l’installera tout seul dans l’heure, mais vous pouvez aussi le faire maintenant.',
    urgentManual: 'Elle corrige quelque chose d’important. Installez-la dès que possible.',

    // An update goes
    goes: (version: string) => `Installation de la version ${version}`,
    doneOf: (done: number, total: number) => `${done} sur ${total}`,
    left: { mac: 'Il ne reste que le Mac', computer: 'Il ne reste que l’ordinateur', speaker: 'Il ne reste que l’enceinte' },
    inTurn: 'Les appareils se mettent à jour l’un après l’autre',

    // Everything is fresh
    fresh: 'Tout est à jour',
    version: (version: string) => `Version ${version}`,
    newest: (checked: string) => `Il n’y a rien de plus récent. ${checked}`,
    checkedToday: (time: string) => `Vérifié aujourd’hui à ${time}`,
    checkedYesterday: (time: string) => `Vérifié hier à ${time}`,
    checkedOn: (day: string, time: string) => `Vérifié le ${day} à ${time}`,
    checking: 'Recherche d’une nouvelle version',
    check: 'Vérifier',
    notRead: 'La recherche de nouvelles versions a échoué',
    notReadYet: 'Les nouvelles versions n’ont pas encore été recherchées',
    noFeed: 'Les nouvelles versions ne sont pas recherchées ici',
    noFeedSub: 'Leur source n’est pas indiquée.',

    // The computer sleeps
    asleep: (name: string) => `${name} est en veille`,
    speakerWaits: 'L’enceinte l’attend pour se mettre à jour.',
    later: 'La mise à jour commencera toute seule à son réveil.',
    itself: 'Il se mettra à jour à son réveil.',
    wake: { mac: 'Réveiller le Mac', computer: 'Réveiller l’ordinateur' },
    waking: 'Réveil…',
    notWoke: { mac: 'Le Mac ne s’est pas réveillé. La mise à jour commencera toute seule quand il sera en ligne.', computer: 'L’ordinateur ne s’est pas réveillé. La mise à jour commencera toute seule quand il sera en ligne.' },
    whenAwake: 'Mettre à jour à son réveil',
    callOff: 'Annuler',

    // It did not go in
    failed: 'La nouvelle version n’a pas été installée',
    retry: 'Réessayer',

    // Only by hand
    byHand: 'Elle ne peut pas être installée d’ici. Ce qu’il faut faire est écrit à côté de l’appareil.',

    // The devices in their order. `first`, `next`: one of several, `only`: the only one
    inOrder: 'Appareils dans l’ordre',
    devices: 'Appareils',
    fromTo: (from: string, to: string) => `De ${from} à ${to}`,
    only: { itself: 'Téléchargera la nouvelle version', mac: 'Prendra la nouvelle version sur le Mac', computer: 'Prendra la nouvelle version sur l’ordinateur' },
    first: { itself: 'Passera en premier et téléchargera la nouvelle version', speaker: 'Passera en premier et téléchargera la nouvelle version', mac: 'Passera en premier et prendra la nouvelle version sur le Mac', computer: 'Passera en premier et prendra la nouvelle version sur l’ordinateur' },
    next: { itself: 'Passera ensuite et téléchargera la nouvelle version', mac: 'Passera ensuite et prendra la nouvelle version sur le Mac', computer: 'Passera ensuite et prendra la nouvelle version sur l’ordinateur' },
    short: { first: 'Premier', firstSpeaker: 'Première', next: 'Ensuite' },
    waits: 'Attend son tour',
    waitsFor: { mac: 'Attend le Mac', computer: 'Attend l’ordinateur' },
    downloads: 'Télécharge la nouvelle version',
    sends: { mac: 'Le Mac lui envoie la nouvelle version', computer: 'L’ordinateur lui envoie la nouvelle version' },
    installs: 'Installe la nouvelle version',
    restarts: 'Redémarre',
    tries: 'Essaie la nouvelle version',
    done: 'Terminé',
    sleeps: 'En veille',
    sleepsLater: 'En veille, se mettra à jour à son réveil',
    unknown: 'Hors ligne',

    // Under the list
    willRestart: 'DuoWave redémarrera pendant la mise à jour.',
    willRestartEach: 'DuoWave redémarrera sur chaque appareil pendant la mise à jour.',
    keepOn: { mac: 'N’éteignez pas le Mac pendant la mise à jour.', computer: 'N’éteignez pas l’ordinateur pendant la mise à jour.' },
    goesBack: (version: string) => `Si la nouvelle version ne démarre pas sur l’enceinte, l’enceinte reviendra toute seule à la version ${version}.`,
    whyFirst: { mac: 'C’est le Mac qui transmet la nouvelle version à l’enceinte, il passe donc en premier.', computer: 'C’est l’ordinateur qui transmet la nouvelle version à l’enceinte, il passe donc en premier.' },
    phoneApp: (store: string) => `L’application du téléphone se met à jour ici : ${store}.`,
    trialTrying: (version: string, until: string) => `L’enceinte essaie la version ${version} jusqu’à ${until}. Si cette version ne démarre pas, l’enceinte reviendra toute seule à la précédente.`,
    trialWaiting: 'La nouvelle version a réussi son essai. DuoWave redémarrera dès que l’enceinte sera silencieuse. Cela prendra quelques secondes.',
    trialStuck: (version: string, why: string) => `La version ${version} fonctionne, mais elle n’a pas été enregistrée sur l’enceinte. ${why}`,
    trialAppsPaused: 'Les applications de l’enceinte sont désactivées pendant l’essai et se réactiveront ensuite toutes seules.',

    // “More”: `inside` is what is in it, with commas between
    inside: { check: 'vérifier maintenant', auto: 'mettre l’enceinte à jour automatiquement', alone: { mac: 'la mettre à jour sans le Mac', computer: 'la mettre à jour sans l’ordinateur' }, notes: 'nouveautés de cette version' },
    checkNow: 'Vérifier maintenant',
    auto: 'Mettre l’enceinte à jour automatiquement',
    autoSub: { mac: 'Une fois à jour, le Mac transmet lui-même la nouvelle version à l’enceinte', computer: 'Une fois à jour, l’ordinateur transmet lui-même la nouvelle version à l’enceinte' },
    alone: { mac: 'Mettre l’enceinte à jour sans le Mac', computer: 'Mettre l’enceinte à jour sans l’ordinateur' },
    aloneSub: 'Elle téléchargera elle-même la nouvelle version',
    aloneTitle: { mac: 'Mettre l’enceinte à jour sans le Mac ?', computer: 'Mettre l’enceinte à jour sans l’ordinateur ?' },
    aloneText: {
        mac: 'D’habitude, c’est le Mac qui transmet la nouvelle version à l’enceinte. Sans lui, l’enceinte la télécharge elle-même, vérifie sa signature et l’essaie. Si la nouvelle version ne démarre pas, l’enceinte revient à la précédente. Quand le Mac sera en ligne, mettez aussi DuoWave à jour sur le Mac.',
        computer: 'D’habitude, c’est l’ordinateur qui transmet la nouvelle version à l’enceinte. Sans lui, l’enceinte la télécharge elle-même, vérifie sa signature et l’essaie. Si la nouvelle version ne démarre pas, l’enceinte revient à la précédente. Quand l’ordinateur sera en ligne, mettez aussi DuoWave à jour sur l’ordinateur.',
    },

    // The strip over a place
    strip: 'Nouvelle version de DuoWave',
    about: (name: string, what: string) => `${name}. ${what}`,
    open: 'Détails',
    hide: 'Masquer jusqu’à la prochaine version',
};
