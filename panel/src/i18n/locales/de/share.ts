// German: a draft by scripts/i18n/draft-panel.mjs from en/share.ts (a person who checked it writes «// checked» here).
// from an app's window).

import type { PartialTranslation } from '../../types';
import type ru from '../ru/share';

const de: PartialTranslation<typeof ru> = {
    rightsAdminOnly: 'die Verknüpfungen einer App erlaubt der Besitzer',
    cannotAsk: 'die Steuerzentrale kann nicht fragen',
    badSender: 'from: person oder app/<id>',
    cannotShare: 'die Steuerzentrale kann „Teilen“ nicht zeigen',
    fileNotHouse: 'die Datei muss eine Adresse in den Zuhause-Ordnern sein: files/…',
    nothingToSend: 'nichts zu senden: Adresse oder Text fehlt',
    cannotRecord: 'die Steuerzentrale kann nicht aufnehmen',
    folderNotHouse: 'der Ordner muss eine Adresse in den Zuhause-Ordnern sein: files/…',
    recordCancelled: 'Aufnahme abgebrochen',
    recordBusy: 'es läuft bereits eine Aufnahme',
    draftNoShare: 'ein Entwurf sendet nicht',
    draftNoFolder: 'ein Entwurf hat keinen eigenen Ordner',
    draftSettings: 'die Einstellungen eines Entwurfs ändert man in der Werkstatt',
    settingsAdminOnly: 'die Einstellungen einer App ändert der Besitzer',
    title: 'Teilen',
    textOnly: 'Text',
    fileNotReady: (why: string) => `Die Datei ist nicht bereit: ${why}`,
    menuFailed: (why: string) => `Das Menü hat sich nicht geöffnet: ${why}`,
    savedToVideos: (name: string) => `In „Videos“ gespeichert: ${name}`,
    downloaded: 'Heruntergeladen',
    textCopied: 'Text kopiert',
    copyRefused: 'Der Browser hat das Kopieren nicht erlaubt. Markieren Sie den Text und kopieren Sie ihn selbst.',
    pageOpened: (title: string, fromApp: boolean) =>
        `Die Seite „${title}“ hat sich in einem neuen Tab geöffnet: Wählen Sie dort die Datei ${fromApp ? 'aus „Videos“ oder Downloads' : 'aus Ihrem Ordner'}.`,
    sent: (title: string) => `Gesendet: ${title}`,
    done: 'Fertig',
    sendMenu: 'Senden…',
    saveToVideos: 'In „Videos“ speichern',
    download: 'Herunterladen',
    copyText: 'Text kopieren',
    sending: 'Wird gesendet…',
    gatewaySendsTitle: 'DuoWave sendet',
    pagesTitle: 'Plattformen, die Datei laden Sie selbst hoch',
    send: 'Senden',
    openPage: 'Öffnen',
    recordTitle: 'In eigener Stimme aufnehmen',
    upTo: (seconds: number) => `bis ${seconds} s`,
    saving: 'Wird gespeichert…',
    record: 'Aufnehmen',
    stop: (seconds: number) => `Stopp · ${seconds} s`,
    cancel: 'Abbrechen',
    micToApp: 'Das Mikrofon öffnet die Steuerzentrale, das Fenster der App bekommt es nie. Die Aufnahme landet im Ordner der App.',
    intoFolder: (name: string) => `Die Aufnahme landet in „${name}“.`,
    asks: (title: string) => `„${title}“ bittet um`,
    once: 'Einmal antworten, dann keine Fragen mehr. Ändern können Sie es unter „Verknüpfungen“ der App.',
    allowAll: 'Alles erlauben',
    notNow: 'Nicht jetzt',
    leavesHouseShort: 'verlässt das Haus',
};

export default de;
