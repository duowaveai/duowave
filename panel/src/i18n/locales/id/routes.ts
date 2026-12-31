// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/routes.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/routes';

const id: PartialTranslation<typeof ru> = {
    whoAnswers: 'Siapa yang menjawab',
    pillOwn: 'sendiri',
    pillOwnYandex: 'sendiri + speaker',
    pillYandex: 'Speaker',
    pillYandexOwn: 'Speaker + sendiri',
    pillOff: 'mati',
    noteOwn: 'hanya kode kami yang menjawab',
    noteOwnYandex: 'kami dulu, sisanya diambil alih speaker',
    noteYandex: 'diserahkan sepenuhnya ke speaker',
    noteOff: 'tidak ada: permintaan masuk ke “Belum didukung”',
    musicOwn: 'hanya folder “Musik” Anda dan aplikasi musik',
    musicOwnYandex: 'folder “Musik” Anda dulu, yang tidak ada di sana diputar speaker',
    musicFolder: 'Folder “Musik”',
    musicEmpty: 'Masih kosong. Taruh lagu Anda di sini',
    musicAlso: {
        mac: (name: string) => `Folder “Musik” di Mac “${name}” juga diputar`,
        computer: (name: string) => `Folder “Musik” di komputer “${name}” juga diputar`,
    },
    waitingGateway: 'Menunggu hub…',
    search: 'Cari',
    searchLabel: 'Cari kemampuan',
    changeSuffix: ', ubah',
    served: (mine: number, yandex: number) => `oleh kami ${mine}, oleh speaker ${yandex}`,
    noRequests: 'belum ada permintaan',
    noOwnImplementation: 'tidak ada implementasi sendiri',
    nothingFound: 'Tidak ada hasil.',
    relayNote: 'Mode sekarang “Speaker”: ini berlaku di “Speaker + AI Anda” dan “AI Anda”. ',
    ownNote: 'Mode sekarang “AI Anda”: langkah “Speaker” dilewati, dan di “Speaker + AI Anda” langkah tersebut bekerja apa adanya. ',
    mayEditNote: 'Ketuk baris untuk memilih siapa yang menjawab. Pilihan langsung berlaku, tanpa mulai ulang. ',
    adminOnlyNote: 'Hanya pemilik yang bisa memilih siapa yang menjawab. ',
    envDefault: 'ROUTES di .env tetap menjadi bawaan untuk basis data baru.',
    envChanged: ' Perubahan dari panel sekarang berlaku. ',
    envIsDefault: ' Bawaan sekarang berlaku. ',
    count: (n: number) => `${n} ${plural(n, { other: 'kemampuan' })}.`,
    sheetLabel: (title: string) => `Siapa yang menjawab: ${title}`,
    close: 'Tutup',
    withoutYandexInOwn: 'Speaker tidak menjawab di “AI Anda”.',
    willBecome: (to: string, from: string) => `Akan menjadi “${to}” sebagai pengganti “${from}”`,
    applying: 'Menerapkan…',
    apply: 'Terapkan',
    cancel: 'Batal',
    adminOnly: 'Hanya pemilik yang bisa memilih siapa yang menjawab.',
};

export default id;
