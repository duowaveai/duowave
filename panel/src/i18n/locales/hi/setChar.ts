// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/setChar.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setChar';

const hi: PartialTranslation<typeof ru> = {
    manners: {
        usual: 'सामान्य',
        shorter: 'छोटा',
        longer: 'ज़्यादा डिटेल',
        jokes: 'मज़ाक के साथ',
        stricter: 'सख़्त',
    },
    mannersNote: 'एक बटन नीचे की तीनों सेटिंग्स एक साथ लगाता है। इनमें से किसी को भी अलग से बदला जा सकता है।',
    path: 'पाथ',
    allTitle: 'सभी किरदार',
    allLead: 'कौन जवाब दे सकता है। चुना हुआ किरदार अगले सवाल से जवाब देगा।',
};

export default hi;
