// German: a draft by scripts/i18n/draft-panel.mjs from en/placementMap.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/placementMap';

const de: PartialTranslation<typeof ru> = {
    modelsTitle: 'Modelle und Agenten',
    modelsSub: 'ChatGPT, DeepSeek…',
    serviceTitle: 'Cloud-Dienst',
    alice: 'Lautsprecher',
    columnTitle: 'Lautsprecher',
    columnSub: 'hört und spricht',
    computerTitle: 'Computer',
    pcOffSub: 'kann ausgeschaltet werden',
    pcHelpsSub: 'hilft mit',
    homeSubPc: 'Lautsprecher und Computer in Ihrem Netzwerk',
    captionPc: 'Hören und Stimme funktionieren zu Hause, auf dem Computer. Nach draußen geht nur der Text der Anfrage, an das Modell und den Cloud-Dienst.',
    homeSubStation: 'nur der Lautsprecher, ohne Computer',
    captionStation: 'Der Hub läuft auf dem Lautsprecher selbst. Der Lautsprecher oder die Cloud hört und spricht, wie Sie möchten, und ein Cloud-Modell denkt.',
    homeSubTogether: 'Lautsprecher und Computer zusammen',
    captionTogether: 'Solange der Computer an ist, erkennt er Sprache und spricht die Antworten aus. Ist er aus, übernehmen die Cloud oder der Lautsprecher – so verstummt der Lautsprecher nie.',
    capEar: 'Hören',
    capVoice: 'Stimme',
    capConn: 'Verbindungen',
    silent: 'Die Stimme hat keinen Weg: Der Hub läuft auf dem Computer, und der Computer schläft.',
    mapLabel: (text: string) => `Diagramm: Wo die Stimme hingeht. ${text}`,
    zoneHome: 'Zuhause',
    zoneCloud: 'Cloud',
    zoneCloudSub: 'über das Internet',
    legendHome: 'bleibt zu Hause',
    legendNet: 'über das Internet',
    legendGateway: 'Hub',
    legendSettings: 'Einstellungen',
    hears: 'Hört',
    thinks: 'Denkt',
    speaks: 'Spricht',
};

export default de;
