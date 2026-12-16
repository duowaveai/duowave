// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/placementMap.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/placementMap';

const tl: PartialTranslation<typeof ru> = {
    modelsTitle: 'Mga Model at Agent',
    modelsSub: 'ChatGPT, DeepSeek…',
    serviceTitle: 'Cloud service',
    alice: 'Speaker',
    columnTitle: 'Speaker',
    columnSub: 'nakikinig at nagsasalita',
    computerTitle: 'Computer',
    pcOffSub: 'pwedeng i-off',
    pcHelpsSub: 'tumutulong',
    homeSubPc: 'Speaker at computer sa iyong network',
    captionPc: 'Ang pandinig at boses ay gumagana sa bahay, sa computer. Text lang ng request ang lumalabas, papunta sa Model at sa cloud service.',
    homeSubStation: 'Speaker lang, walang computer',
    captionStation: 'Ang Hub ay tumatakbo mismo sa Speaker. Ang Speaker o ang cloud ang nakikinig at nagsasalita, ayon sa napili mo, at ang cloud Model ang nag-iisip.',
    homeSubTogether: 'Speaker at computer sabay',
    captionTogether: 'Habang naka-on ang computer, ito ang kumikilala ng pananalita at nagbibigay-boses sa mga sagot. Kapag naka-off ito, ang cloud o ang Speaker ang gumagawa niyon, kaya hindi kailanman tumatahimik ang Speaker.',
    capEar: 'Pandinig',
    capVoice: 'Boses',
    capConn: 'Mga Koneksyon',
    silent: 'Walang pupuntahan ang boses: ang Hub ay tumatakbo sa computer, at natutulog ang computer.',
    mapLabel: (text: string) => `Diagram: kung saan pupunta ang boses. ${text}`,
    zoneHome: 'Home',
    zoneCloud: 'Cloud',
    zoneCloudSub: 'sa internet',
    legendHome: 'nananatili sa bahay',
    legendNet: 'sa internet',
    legendGateway: 'Hub',
    legendSettings: 'mga setting',
    hears: 'Nakikinig',
    thinks: 'Nag-iisip',
    speaks: 'Nagsasalita',
};

export default tl;
