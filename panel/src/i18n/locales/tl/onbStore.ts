// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/onbStore.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbStore';

const tl: PartialTranslation<typeof ru> = {
    title1: 'Lahat ng maaari mong',
    title2: 'i-add sa DuoWave',
    about: 'Ang store sa loob ng DuoWave: mga character, Boses, personalidad at mga App. Ang lahat ay naka-install at naa-uninstall sa isang tap.',
    checkSigned: 'Wala sa catalog kundi mga naka-check. Bawat App ay nagpapakita kung ano ang pwede niyang i-access at saan siya tumatakbo.',
    checkUpdates: 'Dumadating ang mga update nang mag-isa; ang bilang nila ay nakikita sa “Mga App”.',
    checkSources: 'Mga sarili mong source: ang feed ng ibang author ay dine-add sa pamamagitan ng link.',
    ownLine: 'Wala sa catalog? Sabihin kung ano ang kailangan mo at gagawin ito ni DuoWave mismo, tulad ng snake sa nakaraang step.',
    open: 'Buksan ang catalog',
    tabsLabel: 'Ano ang ipapakita',
    tabs: {
        apps: 'Mga App',
        chars: 'Mga Character',
        voices: 'Mga Boses',
        manners: 'Mga Personalidad',
    },
    abouts: {
        apps: 'Mga Widget sa Desk, mga Kakayahan sa boses at mga window. Bawat isa ay nagpapakita kung saan ito tumatakbo: sa Speaker, sa computer o online.',
        chars: 'Ang character ay personalidad at Boses nang magkasama. Kapag pinalitan mo ito, agad na siya sasagot; nananatiling magkasama ang Alaala ng Home.',
        voices: 'Ang mga Boses ay pwedeng i-install nang mag-isa at ibigay kahit kaninong character. I-tap para makinig.',
        manners: 'Ang personalidad ay kung paano nagsasalita ang character: ang manner, haba ng sagot, at kung ano ang naaalala. Mga halimbawa sa ibaba para may idea ka.',
    },
    install: 'I-install',
    installing: 'Ini-install…',
    installed: 'Naka-install ✓',
    update: 'I-update',
    switchOn: 'I-on',
    make: 'Gumawa',
    chipRecommended: 'inirerekomenda',
    wordLine: (word: string) => `Wake word: “${word}”`,
    chipSoon: 'malapit na',
    chipHave: 'mayroon',
    chipExample: 'halimbawa',
    chipUpdate: 'update',
    chipBoth: 'sa Speaker at computer',
    reading: 'Binabasa ang catalog…',
    noApps: 'Wala pang App sa catalog para sa Home na ito — pwede kang gumawa ng sarili mo: “Gumawa ng sarili”.',
    noChars: 'Wala pang character sa catalog — i-add ang mga ito sa pamamagitan ng invitation o gumawa ng sarili mo sa “Character”.',
    more: (count: number) => `${count} pa sa catalog.`,
    examples: {
        own: { t: 'Gumawa ng sarili', s: 'Ilarawan kung ano ang kailangan mo: Widget, Kakayahan o window. Gagawin at ipapakita ito ng workshop.' },
        vEn: { t: 'Mga Boses sa English', s: 'Mga Boses para sa English: sumasagot ang character sa wikong ginamit mo sa pagtanong.' },
        vOwn: { t: 'Sarili mong Boses', s: 'Boses mula sa sample, ginawa sa voice lab sa computer na ito.',
        s__mac: 'Boses mula sa sample, ginawa sa voice lab sa Mac na ito.' },
        mShort: { t: 'Maikli at diretso', s: 'Isa o dalawang pangungusap, walang paligoy-ligoy. “Gaano katagal ang byahe papunta sa Trabaho?” “22 minutos.”' },
        mNanny: { t: 'Yaya', s: 'Malambot, simple at maalaga, para sa mga bata: fairy tale, “bakit blue ang langit”.' },
        mTeacher: { t: 'Guro ng English', s: 'Sumasagot at nagtatama habang nag-uusap: “ tama ay I went, hindi I goed”.' },
        mCook: { t: 'Kusinero', s: 'Mga recipe mula sa nasa bahay, at naaalala kung sino ang hindi kumakain ng ano.' },
        mCoach: { t: 'Coach', s: 'Pinupush ka, bumibilang ng set at pahinga, pumupuri kapag na-earn mo.' },
        mOwn: { t: 'Sarili mong personalidad', s: 'Ilarawan sa mga salita kung ano dapat ang character, kahit anong Boses.' },
    },
};

export default tl;
