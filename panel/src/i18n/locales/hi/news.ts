// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/news.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/news';

const hi: PartialTranslation<typeof ru> = {
    opmlTitleSpeaker: 'स्पीकर की खबरें',
    opmlTitleOwn: 'DuoWave की खबरें',
    noNewFeeds: 'फ़ाइल में कोई नई फ़ीड नहीं है।',
    title: 'खबरें',
    checkBusy: 'फ़ीड खोली जा रही हैं…',
    check: 'फ़ीड जाँचें',
    aboutSpeaker:
        '“क्या नया है?” बोलिए, और स्पीकर इन फ़ीड के हेडलाइन पढ़ेगा और मॉडल उन्हें समझा देगा। “खेल की खबरें” और कैटलॉग के दूसरे टॉपिक अपने टॉपिक की फ़ीड लेते हैं। बिना फ़ीड के स्पीकर खुद खबरें बताता है।',
    aboutOwn:
        '“क्या नया है?” बोलिए, और DuoWave इन फ़ीड के हेडलाइन पढ़ेगा और मॉडल उन्हें समझा देगा। “खेल की खबरें” और कैटलॉग के दूसरे टॉपिक अपने टॉपिक की फ़ीड लेते हैं। बिना फ़ीड के खबरें नहीं मिलेंगी।',
    yourFeeds: 'आपकी फ़ीड',
    yourFeedsAside: (on: number, all: number) => `${on} चालू, कुल ${all} में से`,
    noFeeds: 'अभी कोई नहीं: नीचे कैटलॉग से जोड़िए, या अपनी फ़ीड पते से।',
    feedLabel: (name: string) => `फ़ीड ${name}`,
    remove: 'हटाएँ',
    catalog: 'कैटलॉग',
    topics: 'कैटलॉग के टॉपिक',
    readingCatalog: 'कैटलॉग पढ़ा जा रहा है…',
    added: 'जोड़ी गई',
    add: 'जोड़ें',
    catalogNote: 'कैटलॉग ओपन लिस्ट (awesome-rss-feeds, Wikidata) और प्रकाशनों की अपनी फ़ीड से बनाया गया है। हर फ़ीड घर से जाँची गई है।',
    ownFeed: 'अपनी फ़ीड',
    addressLabel: 'RSS या Atom फ़ीड का पता',
    addressPlaceholder: 'RSS या Atom पता: https://…',
    look: 'देखें',
    headlines: (count: number, first: string) => `अभी इसमें ${count} हेडलाइन हैं। पहली कुछ: ${first}`,
    topicLabel: 'फ़ीड का टॉपिक',
    noTopic: 'कोई टॉपिक नहीं',
    alreadyHave: 'पहले से जोड़ी है',
    opmlTitle: 'किसी दूसरे रीडर से',
    opmlNote: 'किसी दूसरे रीडर से फ़ीड OPML फ़ाइल से लाइए, या अपनी फ़ीड उसके लिए सेव कीजिए।',
    opmlReading: 'पढ़ा जा रहा है…',
    opmlImport: 'OPML फ़ाइल खोलें',
    opmlExport: 'OPML फ़ाइल सेव करें',
};

export default hi;
