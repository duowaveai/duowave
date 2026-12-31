// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/cloudVoices.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/cloudVoices';

const id: PartialTranslation<typeof ru> = {
    title: 'Suara cloud',
    forApps: 'untuk aplikasi',
    intro: 'Aplikasi mengucapkan kalimatnya dengan suara komputer, dan dengan kunci juga dengan suara cloud. Teks kalimatnya dikirim ke penyedia dan memakai kuota paket Anda, jadi setiap aplikasi meminta “ya” Anda dulu.',
    noKey: 'belum ada kunci',
    none: 'Hubungkan layanan yang punya suara, lalu aplikasi bisa berbicara dengan suaranya.',
    connected: 'terhubung',
    check: 'Periksa',
    works: (voices: number) => `Berfungsi. Suara: ${voices}`,
    left: (left: string, limit: string, unit: string, tier: string | null) =>
        `${left} ${unit} tersisa dari ${limit}${tier ? `, paket ${tier}` : ''}`,
    removeKey: 'Hapus kunci',
    removeTitle: (title: string) => `Hapus kunci ${title}?`,
    removeText: 'Aplikasi tidak akan lagi berbicara dengan suaranya.',
    remove: 'Hapus',
};

export default id;
