// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/voiceHome.ts (a person who checked it writes «// checked» here).
// rows of the own voice) and of «a voice is waiting» on any screen (voice/pending-voice.tsx).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/voiceHome';

const hi: PartialTranslation<typeof ru> = {
    pageVoice: 'आवाज़',
    pageVoiceSub: 'कौन बोलता है, मॉडल, आपकी अपनी आवाज़',
    pageHearing: 'सुनना',
    pageHearingSub: 'कौन सुनता है, मॉडल, शब्द',

    waitTitle: 'आवाज़ इंतज़ार में है',
    waitPill: (name: string) => `${name} आपके फ़ैसले का इंतज़ार कर रही है`,
    waitPillFailed: (name: string) => `${name}: आवाज़ शुरू नहीं हुई`,
    waitPillModel: (name: string, model: string) => `${name}: ${model} इंस्टॉल हो रहा है`,
    waitPillAnyModel: (name: string) => `${name}: आवाज़ का मॉडल इंस्टॉल हो रहा है`,
    waitPillBackup: (name: string) => `${name}: बैकअप आवाज़ इंस्टॉल हो रही है`,
    backupCant: (name: string) => `${name} की आवाज़ इस कंप्यूटर पर नहीं चलेगी।`,
    backupCant__mac: (name: string) => `${name} की आवाज़ इस Mac पर नहीं चलेगी।`,
    backupInstall: (name: string, voice: string) => `बैकअप आवाज़ ${voice} इंस्टॉल हो रही है। यहाँ ${name} इसी से बोलेगा।`,
    backupChip: (name: string) => `${name} · बैकअप आवाज़`,
    waitPillFile: (name: string) => `${name}: आवाज़ डाउनलोड हो रही है`,
    waitPillImprint: (name: string) => `${name}: आवाज़ ली जा रही है`,
    waitPillPercent: (line: string, percent: number) => `${line} · ${percent} %`,
    waitDot: 'एक आवाज़ आपके फ़ैसले का इंतज़ार कर रही है',
    waitOn: (computer: string) => `“${computer}” पर`,
    waitMeanwhile: 'जब तक आप जवाब नहीं देते, पुरानी आवाज़ ही बोलती रहेगी।',
    waitLater: 'बाद में तय करें',
    waitAdminOnly: 'जवाब सिर्फ़ मालिक दे सकता है।',

    modelTitle: (name: string) => `“${name}” की आवाज़ का मॉडल`,
    modelSub: (computer: string) => `“${computer}” पर सुनाई देती है`,
    modelNow: (engine: string, state: string) => `अभी ${engine}, ${state}`,
    modelApply: (engine: string) => `${engine} पर ले जाएँ`,
    modelApplied: 'चुनाव सेव हो गया: मॉडल कंप्यूटर पर इंस्टॉल होगा और आवाज़ अपने आप बदल जाएगी।',
    modelAway: 'आवाज़ वाला कंप्यूटर ऑफ़लाइन है। जब वह वापस आए, तब आप मॉडल चुन सकते हैं।',
    modelNone: 'कंप्यूटर पर ऐसा कोई मॉडल नहीं है जिस पर यह आवाज़ चल सके, इसलिए बैकअप आवाज़ बोलती है।',
    modelNoRoom: (list: string, free: string) => `ये डिस्क पर जगह नहीं लेते: ${list}। ${free} GB खाली है।`,
    ownHereOnly: 'अपनी आवाज़ Turbo कंप्यूटर पर रिकॉर्ड होती है। उस पर DuoWave खोलें: “सेटिंग्स” → “Deevi”।',

    ownRowSub: 'आपकी रिकॉर्डिंग से बनी आवाज़',
    ownCount: (n: number) => `ली गई आवाज़ें: ${n}`,
    ownCreate: 'अपनी आवाज़ बनाएँ',

    computerVoices: 'कंप्यूटर की आवाज़ें',
    computerHearing: 'कंप्यूटर का सुनना',

    wordTitle: 'वेक वर्ड',
    wordsTitle: 'शब्द',
    wordIs: (word: string) => `“${word}” पर जवाब देता है।`,
    wordDefault: (word: string) => `“${word}” पर जवाब देता है, जैसा शुरू से आता है।`,
    wordAbout: 'अपना शब्द किरदार के साथ आता है। अभी कोई शब्द नहीं है, इन्हें कैटलॉग में ढूँढा जा सकता है।',
    wordAboutMany: 'यह एक ही शब्द सुनता है: दूसरा चालू करें, तो पहला अपने आप बंद हो जाता है। बंद शब्द स्पीकर की मेमोरी नहीं लेता।',
    wordAliceOnly: (word: string) => `सिर्फ़ “${word}”`,
    wordListening: 'सुन रहा है',
    wordOff: 'बंद',
    wordTurnOn: 'चालू करें',
    wordTurnOff: 'बंद करें',
    wordFind: 'शब्द ढूँढें',
    wordRemoveAll: 'सभी शब्द हटाएँ',
    wordRemoveAllTitle: 'सभी शब्द हटाएँ?',
    wordRemoveAllText: 'शब्द स्पीकर से मिट जाएँगे और उसकी मेमोरी व स्टोरेज खाली होगी। स्पीकर अपने अपने शब्द पर जवाब देगा। शब्द कैटलॉग से वापस लाए जा सकते हैं।',
    wordOpen: 'किरदार चुनें',

    briefTitle: 'आवाज़ और सुनना',
    briefVoice: 'आवाज़',
    briefHearing: 'सुनना',
    briefVoiceAbout: 'कौन बोलता है, मॉडल, आपकी अपनी आवाज़',
    briefHearingAbout: 'पहचान का मॉडल',

    onbOwnTitle: 'या आपकी अपनी आवाज़',
    onbOwnAbout: 'स्पीकर आपकी आवाज़ में जवाब दे सकता है: एक मिनट का टेक्स्ट ज़ोर से पढ़ें, और आवाज़ एक मिनट में तैयार।',
    onbOwnCreate: 'अपनी आवाज़ बनाएँ',
    onbOwnOn: 'हो गया: स्पीकर अब आपकी आवाज़ में बोलता है।',
    onbOwnStationMissed: (problem: string) => `आवाज़ तैयार है, लेकिन स्पीकर उस पर नहीं बदला: ${problem}। इसे “सेटिंग्स” → “Deevi” में बदलें।`,
};

export default hi;
