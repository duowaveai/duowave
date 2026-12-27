// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/marks.ts (a person who checked it writes «// checked» here).

import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/marks';

const words: PartialTranslation<typeof ru> = {
    // The window with the file.
    start: 'চিহ্ন দিন',
    ready: 'হয়ে গেছে',
    title: 'চিহ্ন',
    startOn: (title) => `“${title}”-এ চিহ্ন দিন`,
    empty: 'ফাইলে একটা জায়গা দেখান আর সেখানে কী করতে হবে লিখুন। চিহ্নগুলো এখানে জমা হবে।',
    none: 'কোনো চিহ্ন নেই।',
    waiting: 'এখনো পাঠানো হয়নি',
    sent: 'পাঠানো হয়েছে',
    count: (count) => `${count} ${plural(count, { one: 'চিহ্ন', other: 'চিহ্ন' })}`,
    inFiles: (count) => `${count} ${plural(count, { one: 'ফাইলে', other: 'ফাইলে' })}`,
    send: 'পাঠান',
    sendAll: 'সব পাঠান',
    toList: 'তালিকায় যোগ করুন',
    drop: (n) => `${n} নম্বর চিহ্ন সরান`,
    more: (count) => `আরও ${count}টি`,

    // The place.
    mark: (n, words) => (words ? `চিহ্ন ${n}: ${words}` : `চিহ্ন ${n}`),
    fresh: 'নতুন চিহ্ন',
    page: (page) => `পৃষ্ঠা ${page}`,
    cell: (cell) => `ঘর ${cell}`,
    cells: (from, to) => `ঘর ${from}–${to}`,
    part: 'পৃষ্ঠার একটা অংশ',
    whole: 'পুরো ফাইল',
    all: 'পুরো',
    answerOf: (n) => `${n} নম্বর প্রশ্নের উত্তর`,
    secondOrWhole: 'এই সেকেন্ড বা পুরো ফাইল',
    unpick: 'জায়গাটা বাদ দিন',

    // The line.
    show: {
        picture: 'ছবির কোনো জায়গায় ট্যাপ করুন',
        first: 'পৃষ্ঠার কোনো জায়গায় ট্যাপ করুন',
        pdf: 'পৃষ্ঠার কোনো জায়গায় ট্যাপ করুন',
        page: 'পৃষ্ঠার কোনো জায়গায় ট্যাপ করুন',
        text: 'শব্দ বা অনুচ্ছেদ বেছে নিন',
        markdown: 'শব্দ বা অনুচ্ছেদ বেছে নিন',
        document: 'শব্দ বা অনুচ্ছেদ বেছে নিন',
        message: 'শব্দ বা অনুচ্ছেদ বেছে নিন',
        table: 'একটা ঘরে ট্যাপ করুন',
        film: 'ফ্রেমে ট্যাপ করুন বা লিখুন',
        sound: 'ট্র্যাক ধরে টানুন',
    },
    here: 'এখানে কী বদলাবে?',
    toWhole: 'পুরো ফাইলটা নিয়ে কী করতে হবে?',
    change: 'চিহ্ন বদলান',
    answer: 'আপনার উত্তর',
    noRoom: {
        many: 'একবারে ৫০টির বেশি চিহ্ন যায় না। এগুলো পাঠিয়ে নতুন তালিকা শুরু করুন।',
        long: 'একটা চিহ্নের জন্য বেশি বড়, ১০০০ অক্ষর পর্যন্ত ধরে।',
        all: 'চিহ্নগুলোতে লেখা বেশি হয়ে গেছে। এগুলো পাঠিয়ে নতুন তালিকা শুরু করুন।',
    },

    // The track of a film or a sound.
    play: 'চালান',
    pause: 'থামান',
    track: 'সময়',

    // The task that makes them.
    doing: 'বদলগুলো করা হচ্ছে',

    // What became of it.
    states: { wait: 'অপেক্ষায়', done: 'হয়ে গেছে', asks: 'উত্তর দরকার', left: 'হয়নি', said: 'উত্তর চ্যাটে আছে' },
    was: 'আগে',
    became: 'পরে',
    compare: 'ভার্সন তুলনা করুন',
};

export default words;
