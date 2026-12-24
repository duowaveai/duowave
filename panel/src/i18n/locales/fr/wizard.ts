// French: a draft by scripts/i18n/draft-panel.mjs from en/wizard.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/wizard';

const fr: PartialTranslation<typeof ru> = {
    quote: (name: string) => (/[«“]/.test(name) ? name : `«${name}»`),
    title: (name: string) => `Installer ${name}`,
    lead: 'J’installe tout ce qu’il faut et je vous dis quand vous pouvez l’appeler.',
    what: 'Ce qui sera installé',
    rights: 'Autoriser tout de suite',
    cancel: 'Pas maintenant',
    start: 'Tout installer',
    close: 'Fermer',
    hide: 'Réduire',
    retry: 'Réessayer',
    open: 'Ouvrir',
    later: 'Reprenez depuis la carte de l’application — l’assistant montre où il s’est arrêté.',
    resume: 'Reprendre l’installation',

    sizeMb: (mb: number) => `${mb} Mo`,

    stepCharacter: (name: string) => `${name} répondra à la maison`,
    stepVoice: 'La voix sur l’ordinateur',
    stepApp: (name: string) => `${name} démarre`,


    sayWord: (word: string) => `Dites : « ${word}, comment ça va ? »`,
    sayPhrase: (word: string, phrase: string) => `Dites : « ${word}, ${phrase} »`,
    vpnPhrase: 'allume le VPN',
    readyApp: (name: string) => `C’est fait : ${name} est en marche`,
    settling: (name: string) => `${name} finit de s’installer`,
    settlingModel: (name: string, percent: number) => `${name} finit de s’installer · modèle ${percent} %`,
    settlingVoice: (name: string, percent: number) => `${name} finit de s’installer · voix ${percent} %`,
    settlingStalled: (name: string) => `${name} finit de s’installer · le téléchargement est bloqué — nouvelle tentative`,
    settlingAway: (name: string) => `${name} finit de s’installer · en attente de l’ordinateur`,
    settlingFailed: (name: string) => `${name} : la voix ne s’est pas installée`,
    settlingTitle: (name: string) => `${name} finit de s’installer`,
    settlingAbout: 'Le personnage et son mot sont en place. La voix s’installe sur l’ordinateur — l’ancienne voix répond en attendant, la nouvelle s’activera toute seule.',
    settlingModelRow: 'Modèle de voix',
    settlingModelWait: 'préparation du téléchargement',
    settlingModelDone: 'installé',
    settlingAwayLong: 'l’ordinateur est hors ligne — cela reprendra à son retour',
    settlingVoiceRow: 'Voix du personnage',
    settlingVoiceOn: 'activation en cours',
    settlingVoiceLater: 'après le modèle',
    settlingDrop: 'Ne plus suivre',
    settlingNothingToRetry: 'Rien à réessayer : la voix n’attend plus le modèle.',
    pillWaits: (name: string) => `${name} — en attente de l’enceinte`,
    pillPreparing: (name: string) => `${name} — préparation sur l’enceinte`,
    pillBlocked: (name: string) => `${name} : l’enceinte ne peut pas télécharger son ensemble`,
    blockedTitle: (name: string) => `${name} n’est pas encore installé`,
    blockedText: (why: string) => `L’enceinte ne peut pas télécharger l’ensemble avec ce personnage. Je réessaie toutes les deux minutes. La raison : ${why}`,
    /** The speaker did not say why the feed cannot be read. */
    blockedAny: 'le flux ne répond pas',
    blockedDrop: 'Ne pas installer',
    blockedKeep: 'Attendre',
    pillGoing: (name: string, percent: number) => `Installation de ${name}, ${percent} %`,
    pillMany: (count: number, percent: number) => `Installation de ${count} ${plural(count, { one: 'application', other: 'applications' })}, ${percent} %`,
    pillStopped: (how: string, name: string) => `${how} : ${name}`,
    pillDone: (name: string) => `C’est fait : ${name}`,
    engineSection: 'Modèle de voix',
    engineOnReady: (engine: string) => `La voix sur ${engine} — déjà installée`,
    engineOther: 'En choisir une autre',
    engineReady: 'déjà sur l’ordinateur',
    engineLoading: (percent: number) => `téléchargement · ${percent} %`,
    engineMissing: (gb: string, ram: string) => `télécharge ${gb} Go · RAM environ ${ram} Go`,
    engineWay: { snapshot: 'la voix est déjà prête pour elle', reference: 'prend la voix depuis un échantillon', none: '' },
    engineNoRoom: (need: string, free: string) => `ne tiendra pas : il faut ${need} Go, ${free} Go libres`,
    diskSome: (names: string[], free: string, fit: string, size: string | null) =>
        `${free} Go libres sur l’ordinateur : ${names.join(' et ')} ne ${names.length > 1 ? 'tiendront' : 'tiendra'} pas. ${fit} ${size ? `tient — ${size} Go` : 'est déjà installé'}.`,
    diskNone: (free: string, smallest: string, need: string, more: string) =>
        `L’ordinateur a ${free} Go libres. Le plus petit modèle, ${smallest}, demande ${need} Go. Libérez encore ${more} Go.`,
    ramShort: (need: string, free: string) => `RAM juste juste : la voix demande environ ${need} Go, ${free} Go libres — cela peut ramer.`,
    turboAway: (computer: string) => `L’ordinateur « ${computer} » est hors ligne — la voix s’installera à son réveil. Le choix est gardé.`,
    stepModel: (engine: string, computer: string) => `Modèle ${engine} sur « ${computer} »`,
    stepVoiceOn: (name: string, computer: string) => `Voix de « ${name} » sur « ${computer} »`,
    doneTitle: 'Terminé',
    alice: 'Enceinte',
};

export default fr;
