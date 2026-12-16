// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/memory.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/memory';

const hi: PartialTranslation<typeof ru> = {
    pressureNormal: 'मेमोरी काफ़ी है',
    pressureWarn: 'मेमोरी कम है',
    pressureCritical: 'मेमोरी बहुत कम है',
    segSystem: 'सिस्टम और स्पीकर',
    segGateway: 'DuoWave',
    segPlugins: 'ऐप्स',
    segFree: 'खाली',
    title: 'स्पीकर के रिसोर्सेज़',
    segLine: (label: string, mb: number) => `${label} · ${mb} MB`,
    budget: (budget: number, reserve: number) =>
        `ऐप्स को ${budget} MB मेमोरी मिलती है। कोई ऐप अपना हिस्सा तभी लेता है, जब वह लोडेड हो। निष्क्रिय ऐप्स अनलोड हो जाते हैं और मेमोरी खाली कर देते हैं। सिस्टम और स्पीकर के लिए ${reserve} MB रिज़र्व रखा जाता है।`,
    actionWarn: ' जब मेमोरी बहुत कम हो, तो ऐप्स बंद नहीं होते, पैनल सिर्फ़ चेतावनी देता है।',
    actionOff: ' जब मेमोरी बहुत कम हो, तो लोडेड ऐप्स में से आख़िरी चालू किया गया ऐप खुद बंद हो जाता है।',
    disk: (free: number, packages: number, reserve: number) =>
        `स्टोरेज: ${free} MB खाली, ऐप्स ${packages} MB लेते हैं, और ${reserve} MB और DuoWave अपडेट के लिए रखे गए हैं।`,
    pictures: (used: string, limit: string | null) => `ऐप की तस्वीरें: ${used} MB${limit ? ` कुल ${limit} में से` : ''}।`,
    lineMemory: (used: string, budget: number) => `मेमोरी ${budget} MB में से ${used}`,
    lineBudget: (budget: number) => `मेमोरी बजट ${budget} MB`,
    lineCalls: (n: number) => `कॉल ${n}`,
    lineErrors: (n: number) => `एरर ${n}`,
};

export default hi;
