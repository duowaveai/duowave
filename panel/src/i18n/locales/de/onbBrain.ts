// German: a draft by scripts/i18n/draft-panel.mjs from en/onbBrain.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbBrain';

const de: PartialTranslation<typeof ru> = {
    dwInviteAsk: 'Haben Sie einen Einladungscode?',
    dwInviteLabel: 'Einladungscode',
    dwInvitePlaceholder: 's_…',
    dwInviteSave: 'Anwenden',
    dwInviteWhy: 'Geben Sie ihn vor der Anmeldung ein: Das Einladungsgeschenk gibt es nur bei Ihrer allerersten Anmeldung auf der Seite.',
    dwNoCode: 'Ohne Code verbinden',

    keyUnknown: 'Ich erkenne den Dienst an diesem Schlüssel nicht. Fügen Sie ihn unter „Einstellungen“ → „Denken“ hinzu, dort können Sie den Dienst selbst wählen.',
    keyUnknownNote: 'Ich erkenne den Dienst am Schlüssel nicht. Geben Sie seine Adresse ein – jede OpenAI-kompatible passt.',
    keyUrlLabel: 'Dienstadresse',
    keyUrlPlaceholder: 'https://api.example.com/v1',
    keyModelLabel: 'Modell',
    keyModelPlaceholder: 'Modell – falls der Dienst keines nennt',
    keyNeedsUrl: 'Geben Sie die Dienstadresse ein: Sie beginnt mit https://.',

    localAgain: 'Erneut prüfen',
    localFoundNote: (model: string) => `${model} antwortet, und Fragen verlassen nie das Zuhause. Wir haben es für Sie gewählt; ändern unter „Einstellungen“ → „Denken“.`,
    localFoundBackup: (model: string, title: string) =>
        `${model} antwortet. Schweigt das Modell auf diesem Computer, geht die Frage über das Internet an das Ersatzmodell „${title}“. Ändern unter „Einstellungen“ → „Denken“.`,
    localFoundSmart: (model: string, title: string) =>
        `${model} antwortet; schwere Fragen gehen über das Internet an „${title}“. Ändern unter „Einstellungen“ → „Denken“.`,
    noBackup: 'Ohne Ersatzmodell',

    step: {
        waitTitle: (name: string) => `Wir warten auf Sie auf der ${name}-Seite`,
        waitNote: 'Wir haben sie im Browser geöffnet. Melden Sie sich an und drücken Sie „Erlauben“. Hier passiert alles von selbst.',
        openAgain: 'Erneut öffnen',
        manual: 'Nicht von selbst zurückgekommen?',
        inviteSet: 'Der Einladungscode ist eingegeben. Das Geschenk kommt mit der Anmeldung.',
        thinks: (model: string) => `${model} denkt`,
        connect: 'Verbinden',
        hearingList: 'Was zuhört',
        hearCloud: 'Über das Internet',
        keyOfService: (names: string) => (names ? `Braucht den Schlüssel eines Dienstes: ${names}.` : 'Braucht den Schlüssel eines Dienstes.'),
        serviceKey: 'Der Schlüssel des Dienstes',
        keyUnknown: 'An diesem Schlüssel ist nicht zu erkennen, wem er gehört. Verbinden Sie den Dienst in den Einstellungen, auf der Seite „Gespräch“.',
        voiceList: 'Mit welcher Stimme geantwortet wird',
        voiceDownload: 'wird beim Auswählen heruntergeladen',
        voicesMore: 'Weitere Stimmen und Ihre eigene Stimme gibt es in den Einstellungen.',
        voiceDuowaveHead: 'DuoWave im Abo',
        voiceCloudHead: 'Über das Internet',
        voiceBy: (service: string) => `${service}, über das Internet`,
        voiceCloud: 'Eine Stimme aus dem Internet',
    },
};

export default de;
