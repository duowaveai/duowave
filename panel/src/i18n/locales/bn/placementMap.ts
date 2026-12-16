// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/placementMap.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/placementMap';

const bn: PartialTranslation<typeof ru> = {
    modelsTitle: 'মডেল ও এজেন্ট',
    modelsSub: 'ChatGPT, DeepSeek…',
    serviceTitle: 'ক্লাউড পরিষেবা',
    alice: 'স্পিকার',
    columnTitle: 'স্পিকার',
    columnSub: 'শোনে ও বলে',
    computerTitle: 'কম্পিউটার',
    pcOffSub: 'বন্ধ করা যায়',
    pcHelpsSub: 'সাহায্য করছে',
    homeSubPc: 'আপনার নেটওয়ার্কে স্পিকার ও কম্পিউটার',
    captionPc: 'শোনা ও ভয়েস বাড়িতে, কম্পিউটারেই চলে। বাইরে যায় শুধু অনুরোধের লেখা, মডেল ও ক্লাউড পরিষেবায়।',
    homeSubStation: 'শুধু স্পিকার, কম্পিউটার ছাড়া',
    captionStation: 'হাব স্পিকারের ভেতরেই চলে। আপনার পছন্দমতো স্পিকার বা ক্লাউড শোনে ও বলে, আর ভাবে ক্লাউড মডেল।',
    homeSubTogether: 'স্পিকার ও কম্পিউটার একসাথে',
    captionTogether: 'কম্পিউটার চালু থাকলে এটাই কথা চেনে আর উত্তর বলে। বন্ধ থাকলে সেটা করে ক্লাউড বা স্পিকার, তাই স্পিকার কখনো চুপ হয় না।',
    capEar: 'শোনা',
    capVoice: 'ভয়েস',
    capConn: 'সংযোগ',
    silent: 'ভয়েসের যাওয়ার জায়গা নেই: হাব চলে কম্পিউটারে, আর কম্পিউটার ঘুমিয়ে আছে।',
    mapLabel: (text: string) => `ছক: ভয়েস কোথায় যায়। ${text}`,
    zoneHome: 'বাড়ি',
    zoneCloud: 'ক্লাউড',
    zoneCloudSub: 'ইন্টারনেটের মাধ্যমে',
    legendHome: 'বাড়িতেই থাকে',
    legendNet: 'ইন্টারনেটের মাধ্যমে',
    legendGateway: 'হাব',
    legendSettings: 'সেটিংস',
    hears: 'শোনে',
    thinks: 'ভাবে',
    speaks: 'বলে',
};

export default bn;
