// Texts of the one interface (docs/plans/one-interface.md): setChar, the pages «Character» and «Memory».
import type { Translation } from '../../types';
import type ru from '../ru/setChar';

const en: Translation<typeof ru> = {
    manners: {
        usual: 'Usual',
        shorter: 'Shorter',
        longer: 'More detail',
        jokes: 'With jokes',
        stricter: 'Stricter',
    },
    mannersNote: 'A button sets the three settings below at once. Any of them can be changed on its own.',
    path: 'Path',
    allTitle: 'All characters',
    allLead: 'Who can answer. The chosen one answers from the next question.',
};

export default en;
