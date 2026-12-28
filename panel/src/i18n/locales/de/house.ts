// German: a draft by scripts/i18n/draft-panel.mjs from en/house.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/house';

const de: PartialTranslation<typeof ru> = {
    blockTitle: (name) => `„${name}“ blockieren?`,
    blockText: 'Sie antwortet nicht mehr, bis Sie sie wieder zulassen.',
    blockOk: 'Blockieren',
    addressUnknown: 'Adresse unbekannt',
    lastSeen: (address, ago) => `${address} · gesehen ${ago}`,
    feedNoAnswer: (error) => `Das Release-Feed hat nicht geantwortet: ${error}`,
    latestInstalled: 'Die neueste Version ist installiert.',
    installTitle: (version) => `Version ${version} installieren?`,
    installTextStation: 'DuoWave startet neu, der Lautsprecher verbindet sich von selbst wieder.',
    installTextDevice: 'DuoWave startet neu, die Steuerzentrale wartet von selbst auf ihn.',
    installTextFromComputer: 'Der Computer, der den Lautsprecher betreibt, installiert sie: Er legt eine Kopie der Einstellungen an, probiert die neue Version aus dem Arbeitsspeicher und startet DuoWave neu. Der Lautsprecher verbindet sich von selbst wieder.',
    fromComputerStarted: 'Der Computer installiert die neue Version auf dem Lautsprecher — etwa eine Minute.',
    installOk: 'Installieren',
    updates: 'Updates',
    version: (version) => `Version ${version}`,
    urgent: 'Dringendes Update',
    urgentText: 'Es behebt etwas Wichtiges in dieser Version.',
    urgentAuto: 'DuoWave installiert es von selbst innerhalb einer Stunde; Sie können es auch jetzt tun.',
    urgentManual: 'Installieren Sie es so bald wie möglich.',
    availableVersion: 'Verfügbare Version: ',
    noFeed: 'Kein Release-Feed festgelegt: DuoWave prüft nicht auf Updates.',
    checking: 'Suche nach einer neuen Version…',
    noNewVersions: (ago: string) => `Keine neuen Versionen, geprüft ${ago}`,
    notChecked: 'Noch nicht geprüft.',
    installing: 'Wird installiert. DuoWave startet neu und ist in wenigen Sekunden wieder da.',
    trialTrying: (version, until) =>
        `Version ${version} wird bis ${until} aus dem Speicher des Lautsprechers ausprobiert. Wenn sie versagt, kehrt der Lautsprecher von selbst zur vorherigen zurück.`,
    trialWaiting: (version) =>
        `Version ${version} hat die Probe bestanden und die vorherige ersetzt: DuoWave startet für ein paar Sekunden neu, sobald der Lautsprecher ruhig ist.`,
    trialStuck: (version, why) => `Version ${version} läuft aus dem Speicher, ist aber noch nicht auf der Festplatte: ${why}`,
    trialAppsPaused: 'Die Apps des Lautsprechers sind während der Probe aus und gehen von selbst wieder an.',
    check: 'Prüfen',
    installingShort: 'Wird installiert…',
    updateWindowTitle: (version: string) => `Update auf ${version}`,
    updateWindowStarting: 'Download wird gestartet…',
    updateWindowDownloaded: (done: string, total: string) => `${done} von ${total} MB geladen`,
    updateWindowDownloadedSoFar: (done: string) => `${done} MB geladen`,
    updateWindowInstalling: 'Neue Version wird installiert…',
    updateWindowRestarting: 'DuoWave startet neu. Die Steuerzentrale kommt von selbst wieder.',
    updateWindowKeepOn: 'Lassen Sie den Computer an und DuoWave offen. Wenn alles bereit ist, startet die App von selbst neu.',
    updateWindowHide: 'Ausblenden',
    updateWindowFailed: 'Das Update wurde nicht installiert',
    updateWindowRetry: 'Erneut versuchen',
    updateWindowDone: (version: string) => `Fertig: Version ${version} ist installiert`,
    update: 'Aktualisieren',
    updateBoth: (version) => `Computer und Lautsprecher auf ${version} aktualisieren`,
    installTextComputerFirst:
        'Der Computer gibt dem Lautsprecher nur seine eigene Version, und die ist älter. Zuerst aktualisiert sich DuoWave auf diesem Computer — er startet neu und das Fenster öffnet sich wieder. Dann installiert der Computer von selbst die neue Version auf dem Lautsprecher: Er legt eine Kopie der Einstellungen an, probiert sie aus dem Arbeitsspeicher und startet DuoWave neu. Sie müssen nichts weiter drücken.',
    computerFirstStarted: (version) => `DuoWave auf diesem Computer wird aktualisiert. Sobald ${version} läuft, folgt der Lautsprecher von selbst.`,
    followsComputer: (version) => `Der Lautsprecher aktualisiert sich nach dem Computer auf ${version} — von selbst, sobald der Computer die neue Version läuft.`,
    stationAhead: (station, computer) =>
        `Auf dem Lautsprecher läuft DuoWave ${station}, neuer als auf diesem Computer (${computer}). Aktualisieren Sie DuoWave auf dem Computer.`,
    computerFailed: (error) => `Der Computer hat den Lautsprecher nicht aktualisiert: ${error}`,
    installTextOwn: 'DuoWave auf diesem Computer startet neu, das Fenster öffnet sich wieder.',
    urgentByComputer: 'Der Computer, der den Lautsprecher betreibt, installiert es von selbst, sobald er online ist; Sie können es auch jetzt tun.',
    installAlone: 'Ohne Computer installieren',
    installAloneTitle: (version) => `${version} ohne Computer installieren?`,
    installAloneText:
        'Normalerweise aktualisiert der Computer, der den Lautsprecher betreibt, ihn: Er legt eine Kopie der Einstellungen an und installiert seine eigene Version. Ohne ihn lädt der Lautsprecher die neue Version selbst aus dem Release, prüft die Signatur und probiert sie aus dem Arbeitsspeicher — wenn es fehlschlägt, kehrt der Lautsprecher zur vorherigen zurück. Sobald der Computer wieder da ist, aktualisieren Sie DuoWave auch dort.',
};

export default de;
