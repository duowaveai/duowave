// German: a draft by scripts/i18n/draft-panel.mjs from en/setMain.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setMain';

const de: PartialTranslation<typeof ru> = {
    attention: 'Ein Blick lohnt sich',
    whereYandex: 'Yandex',
    // The state on the right
    broken: 'funktioniert nicht',
    notChosen: 'nicht gewählt',
    limit: 'Limit',
    look: 'braucht einen Blick',
    preparing: (percent: number | null) => (percent === null ? 'wird vorbereitet' : `wird vorbereitet, ${percent}%`),
    // Hearing
    // Model
    whereHearing: 'Wo Sprache erkannt wird',
    whereVoice: 'Wo die Stimme erklingt',
    whereModel: 'Wo das Modell denkt',
    whereAbout: 'Das gewählte Gerät läuft, solange es verbunden ist. Ist es das nicht, nimmt das Zuhause das nächste der Reihe nach.',
    whereHome: 'Wie das Zuhause entscheidet',
    whereHomeSub: 'Nach der Reihenfolge der Turbos in „Geräte“',
    whereNow: 'Läuft gerade',
    whereAway: 'Nicht verbunden',
    // Voice
    // Agent
    // Connections
    nobody: 'Niemand',
    // The models that think: DuoWave picks them, or a fast and a smart one
    modelAutoShort: 'DuoWave wählt die Modelle',
    modelPair: (fast: string, smart: string) => `Schnell ${fast}, schlau ${smart}`,
    // Voice
    // Agent
    // Connections
    connectedNone: 'Noch nichts verbunden',
    connectedMore: (names: string, more: number) => `${names} und ${more} weitere`,
    // Devices
    // This computer
    launchAtLogin: 'Beim Anmelden starten',
    launchAtLoginSub: 'DuoWave startet mit dem Computer und läuft im Hintergrund.',
    launchAtLoginSub__mac: 'DuoWave startet mit dem Mac und läuft im Hintergrund.',
    keepAwake: 'Computer wach halten',
    keepAwake__mac: 'Mac wach halten',
    keepAwakeSub: 'Der Agent fertigt Aufgaben, während Sie weg sind. Der Bildschirm darf dunkel werden.',
};

export default de;
