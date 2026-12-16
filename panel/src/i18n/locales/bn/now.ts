// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/now.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/now';

const bn: PartialTranslation<typeof ru> = {
    title: 'এখন',
    view: 'কীভাবে দেখাবেন',
    desk: 'ডেস্কটপ',
    list: 'তালিকা',
    loading: 'কী চলছে দেখা হচ্ছে…',
    unavailable: '«এখন» ফিড লোড হয়নি।',
    nothing: 'এখন কিছু চলছে না, আপনার জন্য কিছু অপেক্ষাও করছে না।',
    summary: (going: number, asking: number) =>
        asking > 0
            ? `${asking} ${asking === 1 ? 'কাজ অপেক্ষা করছে' : 'কাজ অপেক্ষা করছে'} আপনার জন্য, ${going} চলছে।`
            : going > 0
              ? `${going} ${going === 1 ? 'কাজ চলছে' : 'কাজ চলছে'}।`
              : 'এখন কিছু চলছে না।',
    all: 'পুরো তালিকা',
    hintsLead: 'যেমন বলতে পারেন:',
    toolsHint: 'আপনার AI টুল যুক্ত করুন, তাহলে সেগুলোর কাজ এখানে দেখা যাবে। এটা অ্যাপে, সংযোগ ট্যাবে।',
    toolsOpen: 'যুক্ত করুন',
};

export default bn;
