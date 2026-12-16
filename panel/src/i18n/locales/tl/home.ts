// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/home.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/home';

const tl: PartialTranslation<typeof ru> = {
    modeRelay: 'Speaker',
    modeGateway: 'Speaker + ang iyong AI',
    modeOwn: 'Ang iyong AI',
    modeUnavailable: 'Hindi pa maaaring i-on ang mode na ito dito ngayon.',
    modeGroup: 'Kung sino ang sumasagot',
    switching: 'Nagpapalit — kakonekta muli ang Speaker sa loob ng ilang segundo…',
    reconnecting: 'Kakonekta muli ang Speaker sa bagong mode…',
    collapse: 'i-collapse',
    more: 'karagdagang detalye',
    adminSwitches: ' Isang administrator ang nagpapalit nito.',
    yandexEar: 'Cloud hearing ng Speaker',
    yandexEarNote: 'Kung walang sariling hearing, kinikilala ng cloud ng Speaker ang tanong at ang iyong AI ang sumasagot. Pumupunta sa cloud ng Speaker ang boses para rito.',
    autoNow: (mode, reason, since, from) => `Ngayon “${mode}”: ${reason} mula noong ${since}. Babalik ako sa “${from}” kapag available na ulit ito.`,
    stayIn: (mode) => `Manatili sa “${mode}”`,
    warnTitle: 'Boses ng Speaker ang napili — hindi ito tutunog nang walang cloud ng Speaker',
    warnText: 'Sa mode na “Ang iyong AI”, ang aming boses ang magsasalita (o titahimik ang Speaker kung walang sariling voice server). Piliin ang sarili mong boses — o magpatuloy nang ganto.',
    pickOwnVoice: 'Piliin ang sarili mong boses',
    proceed: 'Magpatuloy',
    cancel: 'Kanselahin',
    whoAnswered: 'Kung sino at ilang beses sumagot',
    relayObserves: 'Mode na “Speaker”: ang Speaker ang sumasagot, nakikita lang ni DuoWave.',
    warmingUp: 'Naghahanda pa si DuoWave — lalabas ito sa isang segundo.',
    legendOwn: 'sarili',
    legendYandex: 'Speaker',
    legendOff: 'off',
    capabilities: (n) => `${n} ${plural(n, { one: 'kakayahan', other: 'kakayahan' })}`,
    sayToStation: 'Magsabi ka ng something sa Speaker — lalabas dito kung sino ang sumagot.',
    servedSince: (own, yandex) => `nasilbihan mula noong simula: amin — ${own} · ng Speaker — ${yandex}`,
    couldNot: (n) => ` · hindi nahawakan — ${n}`,
    recentRequests: 'Mga kamakailang request',
    conversationHistory: 'History ng usapan',
    notYet: 'Hindi pa suportado',
    allCount: (n) => `Lahat ${n}`,
    quoted: (text) => `“${text}”`,
};

export default tl;
