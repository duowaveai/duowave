// «Возможности» (screens/set/features.tsx): dictation, the meetings and ScreenWave are the app's, on a computer. A browser
// and a home with a speaker only have none of them, and no page.

import { dictationShown } from './dictation';
import { meetingsShown } from './meetings';
import { touchShown } from './touch';

/** Whether this computer has any of the three. */
export const featuresShown = (): boolean => dictationShown() || meetingsShown() || touchShown();
