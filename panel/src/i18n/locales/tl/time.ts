// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/time.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/time';

const words: PartialTranslation<typeof ru> = {
    picture: 'Ang araw sa Home, kasama ang tahimik na oras',
    night: 'Tahimik',
    day: 'Pwedeng maunang magsalita ang DuoWave',
    dayAll: 'Walang tahimik na oras',
    fromChip: 'Mula',
    toChip: 'Hanggang',
    fromLabel: 'Simula ng tahimik na oras',
    toLabel: 'Katapusan ng tahimik na oras',
    now: (time: string) => `Ngayon ${time}`,
    dnd: 'Huwag istorbohin',
    dndOn: (at: string) => `Tahimik hanggang ${at}: sumasagot lang ang DuoWave, mga agent at app. Maghihintay ang mga balita.`,
    dndOff: 'I-on kapag kailangan mo ng katahimikan ngayon. Kusang mag-o-off pagkalipas ng 12 oras.',
    quiet: 'Tahimik na oras',
    quietAbout: 'Sa oras na ito, sumasagot lang ang DuoWave, ang mga Agent at ang mga App at hindi sila nauunang magsalita. Maghihintay ang balita hanggang umaga.',
    quietOff: 'Naka-off: pwedeng magsalita ang DuoWave, ang mga Agent at ang mga App anumang oras.',
    when: 'Kailan tahimik',
    until: 'hanggang',
    zone: 'Time zone',
    zoneAbout: 'Dito nakabatay ang tahimik na oras, ang mga schedule, ang Trabaho sa gabi at ang oras sa mga sagot.',
    zoneOwn: 'Gaya ng sa computer na ito',
    zoneOwn__mac: 'Gaya ng sa Mac na ito',
    zoneOwnStation: 'Gaya ng sa Speaker',
    zoneNone: 'Hindi pa napili',
    zoneNoneAbout: 'Hindi sinabi ng computer na ito ang time zone nito. Piliin kung saan ka nakatira.',
    zoneNoneAbout__mac: 'Hindi sinabi ng Mac na ito ang time zone nito. Piliin kung saan ka nakatira.',
    zonePick: 'Pumili ng time zone',
    zoneSearch: 'Lungsod o bansa',
    zoneNotFound: 'Walang nahanap. Subukan ang isang bansa o mas malaking lungsod.',
    zoneMore: (n: number) => `Ipinapakita ang unang ${n}. Paliitin ang paghahanap.`,
    nightWork: 'Trabaho sa gabi',
    nightAbout: 'Inaayos ni Deevi ang alaala at mga aral niya habang tulog ka.',
    schedule: 'Schedule',
    toTime: 'Tahimik na oras at schedule',
    toTimeSub: 'Kailan tahimik ang Agent, ang mga binabantayan, paalala at gawain nito ayon sa oras',
};

export default words;
