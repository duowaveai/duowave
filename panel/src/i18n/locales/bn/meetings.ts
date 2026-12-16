// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/meetings.ts (a person who checked it writes «// checked» here).
// its transcript and its notes.
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/meetings';

const pieces = (n: number) => plural(n, { one: 'টুকরো', other: 'টুকরো' });

const bn: PartialTranslation<typeof ru> = {
    reading: 'মিটিং পড়া হচ্ছে',
    notHere: 'মিটিং এই কম্পিউটারের DuoWave অ্যাপে রেকর্ড হয়।',

    recordSection: 'রেকর্ডিং',
    start: 'রেকর্ড শুরু করুন',
    startSub: 'আপনার মাইক্রোফোন আর কম্পিউটারের শব্দ, অর্থাৎ কলের অন্যরা, রেকর্ড হয়। ট্রান্সক্রিপ্ট চলতে চলতেই আসে।',
    startSubMic: 'আপনার মাইক্রোফোন রেকর্ড হয়। ট্রান্সক্রিপ্ট চলতে চলতেই আসে।',
    stop: 'থামান',
    recording: 'রেকর্ড হচ্ছে',
    microphone: (name: string) => `মাইক্রোফোন: ${name}`,
    fellBack: 'বাছাই করা মাইক্রোফোন নেই, অটোমেটিকটা শুনছে।',
    withSystem: 'কম্পিউটারের শব্দও রেকর্ড হচ্ছে।',
    withoutSystem: 'কম্পিউটারের শব্দ রেকর্ড হচ্ছে না, শুধু মাইক্রোফোন।',
    finishing: (left: number) => (left > 0 ? `ট্রান্সক্রিপ্ট শেষ করা হচ্ছে: ${left} ${pieces(left)} বাকি।` : 'মিটিং সেভ হচ্ছে।'),
    waitingWords: 'শনাক্ত হতেই শব্দগুলো এখানে আসবে।',
    missed: (n: number) => `${n} ${pieces(n)} শনাক্ত হয়নি। এগুলোর শব্দ রেকর্ডিংয়ে আছে।`,
    micStopped: (problem: string) => `মাইক্রোফোন শোনা বন্ধ করেছে: ${problem}`,
    systemStopped: (problem: string) => `কম্পিউটারের শব্দ রেকর্ড হওয়া বন্ধ হয়েছে: ${problem}`,
    savingFailed: (problem: string) => `রেকর্ডিং ডিস্কে সেভ হচ্ছে না: ${problem}`,
    you: 'আপনি',
    others: 'অন্যরা',

    settingsSection: 'কীভাবে রেকর্ড হবে',
    systemSound: 'কম্পিউটারের শব্দ',
    systemSoundSub: 'Zoom, Meet, Telegram আর অন্য কলে অন্যদের কথা। এটা ছাড়া শুধু আপনার মাইক্রোফোন রেকর্ড হয়।',
    systemSoundMac: 'Mac নিজের শব্দ macOS 14.6 থেকে রেকর্ড করে। এই Mac-এ শুধু মাইক্রোফোন রেকর্ড হবে।',
    systemSoundLinux: 'Linux-এ কম্পিউটারের শব্দ এখনো রেকর্ড হয় না। শুধু মাইক্রোফোন রেকর্ড হয়।',
    systemSoundNo: 'এই কম্পিউটার নিজের শব্দ রেকর্ড করতে পারে না। শুধু মাইক্রোফোন রেকর্ড হয়।',
    systemSoundAsk: 'প্রথমবার macOS কম্পিউটারের শব্দ রেকর্ড করার অনুমতি চাইবে।',
    languageTitle: 'মিটিংয়ের ভাষা',
    languageSub: 'সবাই যে ভাষায় কথা বলে। নোটও সেই ভাষায় লেখা হয়।',
    hearingTitle: 'কী শনাক্ত করে',
    hearingNote: 'ক্লাউড বাছলে তবেই শব্দ ক্লাউডে যায়।',
    micTitle: 'মাইক্রোফোন',

    notesSection: 'নোট',
    templateTitle: 'নোটের ধরন',
    templateSub: 'Thinking মিটিংটা কীভাবে সাজাবে: কী নিয়ে কথা হলো, কী ঠিক হলো, কে কী করবে।',
    templates: {
        standard_meeting: 'সাধারণ মিটিং',
        daily_standup: 'দৈনিক স্ট্যান্ড-আপ',
        project_sync: 'প্রজেক্ট সিঙ্ক',
        retrospective: 'রেট্রোস্পেক্টিভ',
        client_call: 'ক্লায়েন্ট কল',
    },
    notesAtEnd: 'মিটিংয়ের ঠিক পরেই নোট',
    notesAtEndSub: 'নাহলে মিটিংয়ের “নোট বানান” দিয়ে নোট বানানো হয়।',
    writer: (model: string) => `Thinking নোট লিখছে: ${model}।`,
    writerAny: 'Thinking নোট লিখছে।',
    writerCloud: 'এটা একটা ক্লাউড মডেল: নোটের জন্য ট্রান্সক্রিপ্ট সেখানে যায়।',
    writerNone: 'Thinking নোট লেখে, আর এখনো সেটআপ হয়নি।',
    openModel: '“মডেল” খুলুন',

    listSection: 'রেকর্ড করা মিটিং',
    listEmpty: 'এখনো কোনো মিটিং নেই। কল শুরু হলে রেকর্ড চালু করুন।',
    untitled: (when: string) => `মিটিং ${when}`,
    minutes: (n: number) => `${n} মিনিট`,
    stateCut: 'থেমে গেছে',
    stateRecording: 'রেকর্ড হচ্ছে',
    notesChip: 'নোট',
    writingChip: 'নোট লেখা হচ্ছে',
    kept: 'শব্দ, ট্রান্সক্রিপ্ট আর নোট এই কম্পিউটারে, DuoWave-এর ডেটা ফোল্ডারে রাখা থাকে।',

    back: 'মিটিং',
    notFound: 'এমন কোনো মিটিং নেই।',
    cut: 'রেকর্ডিং থেমে গেছে: শেষ হওয়ার আগেই অ্যাপ বন্ধ হয়ে গিয়েছিল। শেষ সেভ পর্যন্ত সব রাখা আছে।',
    makeNotes: 'নোট বানান',
    remakeNotes: 'আবার বানান',
    writingNotes: 'নোট লেখা হচ্ছে…',
    noNotes: 'এখনো কোনো নোট নেই।',
    notesFailed: (problem: string) => `নোট হয়নি: ${problem}`,
    copyNotes: 'কপি করুন',
    copied: 'কপি হয়েছে',
    transcript: 'ট্রান্সক্রিপ্ট',
    transcriptEmpty: 'মিটিংয়ে কোনো কথা ছিল না।',
    reveal: (mac: boolean) => (mac ? 'Finder-এ দেখান' : 'ফোল্ডারে দেখান'),
    remove: 'মিটিং মুছুন',
    removeTitle: 'মিটিং মুছবেন?',
    removeText: 'শব্দ, ট্রান্সক্রিপ্ট আর নোট এই কম্পিউটার থেকে মুছে যাবে। ফেরানো যাবে না।',
    removeYes: 'মুছুন',
};

export default bn;
