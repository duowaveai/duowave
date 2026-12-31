// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/onbComputer.ts (a person who checked it writes «// checked» here).
// AI tools.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbComputer';

const bn: PartialTranslation<typeof ru> = {
    mic: {
        check: 'পরীক্ষা করুন',
        stop: 'থামান',
        idle: '«পরীক্ষা করুন» চাপুন আর কয়েকটি কথা বলুন।',
        listening: 'আপনাকে শুনতে পাচ্ছি। কিছু বলুন। বারটি দেখায় আপনাকে কত ভালো শোনা যাচ্ছে।',
        heard: 'আপনাকে ভালোভাবে শোনা যাচ্ছে। কোথাও কিছু রেকর্ড হয় না।',
        level: 'শব্দের মাত্রা',
        unavailable: 'এখানে মাইক্রোফোন পাওয়া যাচ্ছে না।',
        output: 'স্পিকার',
        outputSystem: 'সিস্টেমের মতোই',
        listen: 'শুনুন',
        chimed: 'শব্দ শোনা যায়নি? অন্য স্পিকার বাছুন।',
    },
    hello: {
        listening: 'শুনছি…',
        keyOwn: 'নিজের',
        keyPress: 'কীগুলি চাপুন…',
        atTalk: 'কথা বলার জন্য',
        atDictation: 'ডিকটেশনের জন্য',
        atTalkHint: 'এই কীটি কথা বলা ধরে রাখে',
        atDictationHint: 'এই কীটি ডিকটেশন ধরে রাখে',
        heard: 'শুনেছে',
        thought: 'ভেবেছে',
        said: 'বলেছে',
        pendingHeard: 'চিনছি…',
        pendingThought: 'ভাবছি…',
        pendingSaid: 'উত্তর বলছি…',
        seconds: (ms: number) => `${(ms / 1000).toFixed(1)} সেকেন্ড`,
        allGood: 'সব কাজ করছে। আরও কিছু বলুন বা উদাহরণ দেখুন।',
        textOnly: 'উত্তরটি লেখা হিসেবে এসেছে: ভয়েস এখনো প্রস্তুত নয়।',
        notReady: 'এটি প্রস্তুত হওয়া পর্যন্ত আপনি এগিয়ে যেতে পারেন।',
    },
    tools: {
        looking: 'এই কম্পিউটারে টুল খুঁজছি…',
        looking__mac: 'এই Mac-এ টুল খুঁজছি…',
        pluginRun: 'চালান',
        pluginCancel: 'এখন নয়',
        pluginRunning: 'চালাচ্ছি…',
        pluginByHand: 'নিজে টার্মিনালে চালান:',
        pluginMoves: 'Claude Code এখন এই কম্পিউটারের আরেকটি DuoWave-এর সঙ্গে যুক্ত। নিচের কমান্ডগুলো এটিকে এখানে নিয়ে আসবে।',
        pluginMoves__mac: 'Claude Code এখন এই Mac-এর আরেকটি DuoWave-এর সঙ্গে যুক্ত। নিচের কমান্ডগুলো এটিকে এখানে নিয়ে আসবে।',
        copy: 'কপি করুন',
        copied: 'কপি হয়েছে',
    },
};

export default bn;
