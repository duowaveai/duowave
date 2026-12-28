// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/firstRun.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/firstRun';

const id: PartialTranslation<typeof ru> = {
    title: (name: string) => `DuoWave sudah berjalan di speaker “${name}”`,
    about: 'Speaker menjawab sendiri, bahkan saat komputer tidur. Komputer ini bisa membantunya selama menyala: mengenali ucapan, mengucapkan jawaban, mengambil tugas berat, menyimpan cadangan pengaturan. Anda bisa memindahkan DuoWave ke komputer nanti: “Pengaturan” → “Perangkat” → “Perangkat mana yang utama”.',
    help: 'Komputer sebagai Turbo speaker',
    moreStations: (names: string) => `Speaker lain dengan DuoWave: ${names}.`,
};

export default id;
