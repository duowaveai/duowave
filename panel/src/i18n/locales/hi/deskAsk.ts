// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/deskAsk.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/deskAsk';

const hi: PartialTranslation<typeof ru> = {
    asked: (title: string, times: number) => `आपने ‘${title}’ के बारे में ${times === 2 ? 'दो बार' : 'कई बार'} पूछा। इसे होम स्क्रीन पर रखें?`,
    put: 'रख दें',
    no: 'नहीं, शुक्रिया',
};

export default hi;
