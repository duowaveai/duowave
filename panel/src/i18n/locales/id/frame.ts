// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/frame.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/frame';

const id: PartialTranslation<typeof ru> = {
    appCrashedLog: 'Jendela: aplikasi berhenti mendadak',
    appCrashed: 'Jendela aplikasi berhenti mendadak:',
    moduleNotHere: 'modul bukan dari hub ini',
    noPlugin: 'modul tidak mengekspor plugin: export default definePlugin({…})',
    noPart: (part: string) => `aplikasi tidak punya “${part}”`,
    failed: 'tidak berhasil',
    noTask: 'tidak ada tugas',
    midiTooBig: 'File lebih dari 256 KB — ini bukan melodi sederhana.',
    probeSilent: (id: string) => `jendela aplikasi ${id} tidak menjawab`,
    frameTitle: (id: string) => `Jendela aplikasi ${id}`,
    reloadedItself: 'jendela memuat ulang sendiri — ditutup',
    notAFile: 'bukan file',
    asks: (id: string, title: string) => `“${id}” bertanya: ${title}`,
    didNotOpen: 'Jendela tidak terbuka:',
    tileFailed: 'Tidak terbuka',
};

export default id;
