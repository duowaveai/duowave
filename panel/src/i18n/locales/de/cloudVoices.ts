// German: a draft by scripts/i18n/draft-panel.mjs from en/cloudVoices.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/cloudVoices';

const de: PartialTranslation<typeof ru> = {
    title: 'Cloud-Stimmen',
    forApps: 'für Apps',
    intro: 'Apps sprechen ihre Zeilen mit den Stimmen des Computers, mit einem Schlüssel auch mit Cloud-Stimmen. Der Text der Zeilen geht an den Anbieter und verbraucht Ihr Tarif, deshalb fragt jede App zuerst um Ihr „Ja“.',
    noKey: 'kein Schlüssel',
    none: 'Verbinden Sie einen Dienst, der eine Stimme hat, dann können Apps mit seinen Stimmen sprechen.',
    connected: 'verbunden',
    check: 'Prüfen',
    works: (voices: number) => `Es funktioniert. Stimmen: ${voices}`,
    left: (left: string, limit: string, unit: string, tier: string | null) =>
        `${left} ${unit} von ${limit} übrig${tier ? `, Tarif ${tier}` : ''}`,
    removeKey: 'Schlüssel entfernen',
    removeTitle: (title: string) => `${title}-Schlüssel entfernen?`,
    removeText: 'Apps hören auf, mit diesen Stimmen zu sprechen.',
    remove: 'Entfernen',
};

export default de;
