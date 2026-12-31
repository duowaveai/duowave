// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/onbHub.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbHub';

const bn: PartialTranslation<typeof ru> = {
    machine: {
        ram: (gb: number) => `${gb} GB RAM`,
        laptop: 'ল্যাপটপ',
        weak: 'নিজে মডেল চালাতে দুর্বল',
    },
    speaker: {
        alice: 'অ্যালিস',
        callNote: 'স্পিকারে প্রতিটি শব্দ ৮–১৪ MB RAM নেয়।',
    },
    mind: {
        why: {
            parakeet: '২৫টি ইউরোপীয় ভাষা বোঝে আর এই কম্পিউটারে দ্রুত চলে',
            parakeet__mac: '২৫টি ইউরোপীয় ভাষা বোঝে আর এই Mac-এ দ্রুত চলে',
            whisperTurbo: 'প্রায় সব ভাষা বোঝে আর এই কম্পিউটারে ভালো চলে',
            whisperTurbo__mac: 'প্রায় সব ভাষা বোঝে আর এই Mac-এ ভালো চলে',
            gigaam: 'রাশিয়ান সবচেয়ে ভালো বোঝে আর RAM বাঁচায়',
            whisperSmall: 'হালকা: দুর্বল কম্পিউটারে চাপ দেয় না',
            whisperSmall__mac: 'হালকা: দুর্বল Mac-এ চাপ দেয় না',
            piper: 'স্বাভাবিক শোনায় আর প্রসেসরেই চলে',
            alba: 'এই ভাষার নিজস্ব ভয়েস এখনো নেই, ইংরেজি ভয়েস বলে',
        },
    },
    agentStep: {
        loadMb: (done: string, total: string) => `${done} of ${total} MB`,
    },
    more: {
        phoneTitle: 'ফোন',
        phoneLead: 'ফোন থেকে প্যানেল আর কথা। ক্যামেরা কোডের উপর ধরুন।',
        phoneQr: 'কোড দেখান',
        phoneNext: 'ফোনের জন্য কোড',
        speakerTitle: 'স্পিকার',
        speakerLead: 'Yandex Station ঘরে শোনে আর উত্তর দেয়।',
        speakerMac: 'Mac লোকাল নেটওয়ার্কের অনুমতি চাইবে: এভাবেই DuoWave স্পিকার খোঁজে।',
        speakerRoot: 'স্পিকারে root আর SSH থাকতে হবে।',
        speakerGuide: 'কীভাবে root নেবেন',
        speakerOpen: 'স্পিকার খুঁজুন',
        speakerNext: 'স্পিকার খোঁজা',
        speakerDone: 'সংযুক্ত',
        turboLead: 'একটি মিনি-PC, Mac mini বা অন্য কম্পিউটার ভারী কাজ নেয়: কথা, মডেল আর এজেন্ট।',
        turboOpen: 'Turbo যোগ করুন',
        turboWait: 'এর ৬ সংখ্যার কোড এখানে দেখা যাবে। কম্পিউটারের জন্য অপেক্ষা করছি।',
        turboJoined: (name: string) => (name ? `«${name}» সংযুক্ত` : 'Turbo সংযুক্ত'),
        turboNext: 'দ্বিতীয় কম্পিউটার',
        wordDownloads: (size: string) => `${size} নামাবে`,
        deviceTitle: 'একটি DuoWave ডিভাইস',
        deviceLead: 'গোল একটি ফব, স্ক্রিনসহ: এতে থাকে Deevi, শোনে আর উত্তর দেয়। আরও ঘড়ি, ইয়ারবাড আর যাতেই মাইক্রোফোন আছে।',
        soon: 'শীঘ্রই',
        again: 'খুলুন',
        done: 'হয়ে গেছে',
    },
    done: {
        dictationOff: 'বন্ধ',
        notChosen: 'বাছা হয়নি',
    },
};

export default bn;
