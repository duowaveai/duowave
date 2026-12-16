// German: a draft by scripts/i18n/draft-panel.mjs from en/mcpView.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/mcpView';

const de: PartialTranslation<typeof ru> = {
    closed: 'Fenster geschlossen',
    stopped: 'Das Fenster hat zu oft geschrieben, darum wurde es gestoppt.',
    failed: (why: string) => `Das Fenster hat nicht geöffnet. ${why}`,
    fullscreen: 'Vollbild',
    inline: 'Vollbild verlassen',
    close: 'Fenster schließen',
    frameTitle: (tool: string, server: string) => `Fenster „${tool}“, Server „${server}“`,
    asked: (list: string) => `Das Fenster braucht weitere Adressen: ${list}. Sie können sie unter „Verbindungen“ erlauben.`,
    callTitle: 'Das Fenster bittet, ein Werkzeug auszuführen',
    callOk: 'Ausführen',
    messageTitle: 'Das Fenster möchte in den Chat schreiben',
    messageOk: 'Senden',
    linkTitle: 'Link öffnen?',
    linkText: (server: string, url: string) => `Das Fenster von „${server}“ öffnet ${url}`,
    linkOk: 'Öffnen',
    declined: 'Die Person hat nicht zugestimmt.',
    appFrameTitle: (title: string) => `Fenster „${title}“`,
    appFailed: (why: string) => `Das Fenster hat nicht geöffnet: ${why}`,
    appNoResources: 'Ein App-Fenster liest keine Ressourcen. Holen Sie Daten mit einer App-Funktion.',
    appFileTooBig: 'Das Bild ist zu groß für das Fenster.',
};

export default de;
