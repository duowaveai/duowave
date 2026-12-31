// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/permissions.ts (a person who checked it writes «// checked» here).
// Settings → Access, the guide window beside the Mac's System Settings and the drawn macOS windows.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/permissions';

const bn: PartialTranslation<typeof ru> = {
    stepTitleMac: 'DuoWave-কে দুটি জিনিসের অনুমতি দিন',
    stepAboutMac:
        'কোনো প্রোগ্রাম যেন আপনাকে শুনতে বা বাড়ির নেটওয়ার্কে ডিভাইস খুঁজে পেতে না পারে, তার আগে macOS জিজ্ঞেস করে। এখানে “অনুমতি দিন” চাপুন, তারপর macOS-এর উইন্ডোতে।',
    stepTitleWindows: 'Windows কিছু একটা আটকে দিচ্ছে',
    stepAboutWindows: 'এটা ছাড়া DuoWave স্পিকার খুঁজে পাবে না বা আপনাকে শুনতে পাবে না। প্রতিটি সারিতে একটি বোতাম আছে, সেটা দিয়ে ঠিক হয়ে যায়।',
    later: 'পরে',
    allDone: 'সব অনুমতি দেওয়া হয়েছে। এগিয়ে যাচ্ছি।',

    localNetwork: 'লোকাল নেটওয়ার্ক',
    localNetworkWhy: 'স্পিকার আর বাড়ির অন্য কম্পিউটার খুঁজে পেতে।',
    microphone: 'মাইক্রোফোন',
    microphoneWhy: 'আপনি “বলুন” বা কথা বলার কী চাপলে যেন আপনাকে শুনতে পায়।',
    microphoneWhyWindows: 'প্রোগ্রামের জন্য Windows মাইক্রোফোন বন্ধ করে দিয়েছে, তাই DuoWave আপনাকে শুনতে পাচ্ছে না।',
    notifications: 'নোটিফিকেশন',
    notificationsWhy: 'কোনো কাজ শেষ হলে বা Deevi-র আপনার উত্তর দরকার হলে জানাতে।',
    accessibility: 'অ্যাক্সেসিবিলিটি',
    accessibilityWhy: 'ডিকটেশন করা লেখা যেকোনো প্রোগ্রামে বসাতে।',
    screenRecording: 'স্ক্রিন রেকর্ডিং',
    screenRecordingWhy: 'ভয়েস দিয়ে স্ক্রিন চালাতে: DuoWave দেখতে পায় কোথায় ক্লিক করতে হবে।',
    firewall: 'ফায়ারওয়াল',
    firewallWhy: 'Windows ফায়ারওয়াল অন্য ডিভাইসকে এই কম্পিউটারে পৌঁছাতে দিচ্ছে না: স্পিকার, ফোন, দ্বিতীয় কম্পিউটার।',
    firewallWhyLinux: 'ফায়ারওয়াল (ufw বা firewalld) স্পিকার, ফোন আর হাবকে এই কম্পিউটারে পৌঁছাতে দিচ্ছে না, খুঁজেও পাওয়া যায় না।',
    networkProfile: 'পাবলিক নেটওয়ার্ক',
    networkProfileWhy: (names: string) =>
        `“${names}” নেটওয়ার্কটি Windows-এ পাবলিক হিসেবে চিহ্নিত। এমন নেটওয়ার্কে Windows কাউকে কম্পিউটারে পৌঁছাতে দেয় না।`,

    granted: 'অনুমতি দেওয়া হয়েছে',
    waiting: 'আপনার উত্তরের অপেক্ষায়',
    ask: 'অনুমতি দিন',
    open: 'সেটিংস খুলুন',
    allowFirewall: 'ফায়ারওয়ালে অনুমতি দিন',

    noWindowMac: 'macOS-এর উইন্ডো আসেনি, নাকি আপনি “অনুমতি দেবেন না” চেপেছেন? সেটিংস খুলে DuoWave চালু করুন।',
    stepsMicrophoneWindows: 'সেটিংসে “মাইক্রোফোনের অ্যাক্সেস” আর “ডেস্কটপ অ্যাপকে মাইক্রোফোন ব্যবহারের অনুমতি দিন” চালু করুন।',
    stepsNetworkWindows: 'কম্পিউটার যে নেটওয়ার্কে আছে সেটি খুলে “প্রাইভেট নেটওয়ার্ক” বেছে নিন।',
    stepsFirewall: 'Windows অ্যাডমিনের অনুমতি চাইবে।',
    stepsFirewallLinux: 'সিস্টেম আপনার পাসওয়ার্ড চাইবে। DuoWave তার পোর্ট আর ডিভাইস খোঁজা শুধু বাড়ির নেটওয়ার্কের জন্য খুলবে।',
    notHere: 'বোতামগুলো শুধু এই কম্পিউটারের DuoWave অ্যাপে কাজ করে।',
    notHere__mac: 'বোতামগুলো শুধু এই Mac-এর DuoWave অ্যাপে কাজ করে।',
    failed: 'হয়নি। আবার চেষ্টা করুন।',

    pictureCaption: 'macOS-এর উইন্ডোটি এমন দেখায়। এতে “অনুমতি দিন” চাপুন।',
    promptLocalNetwork: '“DuoWave”-কে লোকাল নেটওয়ার্কে ডিভাইস খুঁজে পেতে অনুমতি দেবেন?',
    promptLocalNetworkBody: 'গেটওয়ে আপনার বাড়ির নেটওয়ার্কে স্পিকার খুঁজে পায় আর তার সঙ্গে কথা বলে।',
    promptMicrophone: '“DuoWave” মাইক্রোফোন ব্যবহার করতে চায়।',
    promptMicrophoneBody: 'আপনি “বলুন” বা কথা বলার কী চাপলে DuoWave আপনাকে শোনে, আর আপনার নিজের ভয়েসের জন্য আপনার ভয়েস রেকর্ড করে।',
    promptDeny: 'অনুমতি দেবেন না',
    promptAllow: 'অনুমতি দিন',
    guideIn: 'সিস্টেম সেটিংসে খুলুন',
    guideFind: 'DuoWave খুঁজে চালু করুন।',

    guideMicrophone: 'মাইক্রোফোন',
    guideLocalNetwork: 'লোকাল নেটওয়ার্ক',
    guideNotifications: 'নোটিফিকেশন',
    guideAccessibility: 'অ্যাক্সেসিবিলিটি',
    guideScreenRecording: 'স্ক্রিন ও সিস্টেম অডিও রেকর্ডিং',
    guideDoneTitle: 'হয়ে গেছে',
    guideDone: 'সেটিংস বন্ধ করতে পারেন।',
    guideClose: 'হিন্টটি বন্ধ করুন',

    sectionTitle: 'এই কম্পিউটারের অনুমতি',
    sectionTitle__mac: 'এই Mac-এর অনুমতি',
    sectionAbout: 'সিস্টেমকে DuoWave-কে কী অনুমতি দিতে হবে। টিকগুলো নিজে নিজে আপডেট হয়।',
    sectionEmpty: 'এই কম্পিউটারে কিছুই অনুমতি দিতে হবে না।',

    micForComputer: 'কম্পিউটার নিজেই আপনাকে শুনবে। মাইক্রোফোনের অনুমতি দিন।',
};

export default bn;
