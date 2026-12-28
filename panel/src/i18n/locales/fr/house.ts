// French: a draft by scripts/i18n/draft-panel.mjs from en/house.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/house';

const fr: PartialTranslation<typeof ru> = {
    blockTitle: (name) => `Bloquer « ${name} » ?`,
    blockText: 'Elle cessera de répondre jusqu’à ce que vous l’y autorisiez.',
    blockOk: 'Bloquer',
    addressUnknown: 'adresse inconnue',
    lastSeen: (address, ago) => `${address} · vue ${ago}`,
    feedNoAnswer: (error) => `Le flux n’a pas répondu : ${error}`,
    latestInstalled: 'La dernière version est installée.',
    installTitle: (version) => `Installer la version ${version} ?`,
    installTextStation: 'DuoWave va redémarrer, et l’enceinte se reconnectera toute seule.',
    installTextDevice: 'DuoWave va redémarrer, et le tableau de bord l’attendra tout seul.',
    installTextFromComputer: 'C’est l’ordinateur qui fait tourner l’enceinte qui l’installera : il fait une copie des paramètres, essaie la nouvelle version depuis la RAM et redémarre DuoWave. L’enceinte se reconnecte toute seule.',
    fromComputerStarted: 'L’ordinateur installe la nouvelle version sur l’enceinte — environ une minute.',
    installOk: 'Installer',
    updates: 'Mises à jour',
    version: (version) => `version ${version}`,
    urgent: 'Mise à jour urgente',
    urgentText: 'Elle corrige quelque chose d’important dans cette version.',
    urgentAuto: 'DuoWave l’installera tout seul dans l’heure ; vous pouvez le faire maintenant.',
    urgentManual: 'Installez-la dès que possible.',
    availableVersion: 'Version disponible : ',
    noFeed: 'Aucun flux de versions n’est défini : DuoWave ne vérifie pas les mises à jour.',
    checking: 'Recherche d’une nouvelle version…',
    noNewVersions: (ago: string) => `Aucune nouvelle version, vérifié ${ago}`,
    notChecked: 'Pas encore vérifié.',
    installing: 'Installation en cours. DuoWave va redémarrer et revenir dans quelques secondes.',
    trialTrying: (version, until) =>
        `La version ${version} est à l’essai depuis la mémoire de l’enceinte jusqu’à ${until}. Si elle tombe en panne, l’enceinte revient toute seule à la précédente.`,
    trialWaiting: (version) =>
        `La version ${version} a passé son essai et remplace la précédente : DuoWave va redémarrer quelques secondes quand l’enceinte sera au repos.`,
    trialStuck: (version, why) => `La version ${version} tourne depuis la mémoire mais n’est pas encore sur le disque : ${why}`,
    trialAppsPaused: 'Les applications de l’enceinte sont coupées pendant l’essai et reviendront toutes seules.',
    check: 'Vérifier',
    installingShort: 'Installation…',
    updateWindowTitle: (version: string) => `Mise à jour vers ${version}`,
    updateWindowStarting: 'Début du téléchargement…',
    updateWindowDownloaded: (done: string, total: string) => `${done} sur ${total} Mo téléchargés`,
    updateWindowDownloadedSoFar: (done: string) => `${done} Mo téléchargés`,
    updateWindowInstalling: 'Installation de la nouvelle version…',
    updateWindowRestarting: 'DuoWave redémarre. Le tableau de bord revient tout seul.',
    updateWindowKeepOn: 'Laissez l’ordinateur allumé et DuoWave ouvert. Quand tout est prêt, l’application redémarre toute seule.',
    updateWindowHide: 'Masquer',
    updateWindowFailed: 'La mise à jour ne s’est pas installée',
    updateWindowRetry: 'Réessayer',
    updateWindowDone: (version: string) => `Terminé : la version ${version} est installée`,
    update: 'Mettre à jour',
    updateBoth: (version) => `Mettre à jour l’ordinateur et l’enceinte vers ${version}`,
    installTextComputerFirst:
        'L’ordinateur ne donne à l’enceinte que sa propre version, et elle est plus ancienne. D’abord DuoWave se met à jour sur cet ordinateur — il redémarre et la fenêtre se rouvre. Puis l’ordinateur installe tout seul la nouvelle version sur l’enceinte : il fait une copie des paramètres, l’essaie depuis la RAM et redémarre DuoWave. Plus rien à appuyer.',
    computerFirstStarted: (version) => `DuoWave se met à jour sur cet ordinateur. Une fois qu’il tourne en ${version}, l’enceinte suit toute seule.`,
    followsComputer: (version) => `L’enceinte se met à jour vers ${version} après l’ordinateur — toute seule, dès que l’ordinateur tourne en nouvelle version.`,
    stationAhead: (station, computer) =>
        `L’enceinte tourne en DuoWave ${station}, plus récent que cet ordinateur (${computer}). Mettez à jour DuoWave sur l’ordinateur.`,
    computerFailed: (error) => `L’ordinateur n’a pas mis à jour l’enceinte : ${error}`,
    installTextOwn: 'DuoWave redémarre sur cet ordinateur, et la fenêtre se rouvre.',
    urgentByComputer: 'L’ordinateur qui fait tourner l’enceinte l’installe tout seul quand il est en ligne ; vous pouvez aussi le faire maintenant.',
    installAlone: 'Installer sans l’ordinateur',
    installAloneTitle: (version) => `Installer ${version} sans l’ordinateur ?`,
    installAloneText:
        'D’habitude, c’est l’ordinateur qui fait tourner l’enceinte qui la met à jour : il fait une copie des paramètres et installe sa propre version. Sans lui, l’enceinte télécharge elle-même la nouvelle version depuis la version publiée, vérifie sa signature et l’essaie depuis la RAM — si ça échoue, l’enceinte revient à la précédente. Quand l’ordinateur revient, mettez à jour DuoWave dessus aussi.',
};

export default fr;
