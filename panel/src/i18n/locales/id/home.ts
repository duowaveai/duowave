// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/home.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/home';

const id: PartialTranslation<typeof ru> = {
    modeRelay: 'Speaker',
    modeGateway: 'Speaker + AI Anda',
    modeOwn: 'AI Anda',
    modeUnavailable: 'Mode ini belum bisa diaktifkan di sini sekarang.',
    modeGroup: 'Siapa yang menjawab',
    switching: 'Beralih — speaker akan tersambung ulang dalam beberapa detik…',
    reconnecting: 'Speaker tersambung ulang ke mode baru…',
    collapse: 'lipat',
    more: 'selengkapnya',
    adminSwitches: ' Dialihkan oleh administrator.',
    yandexEar: 'Pendengaran cloud speaker',
    yandexEarNote: 'Tanpa pendengaran sendiri, cloud speaker mengenali pertanyaan dan AI Anda menjawab. Suaranya dikirim ke cloud speaker untuk itu.',
    autoNow: (mode, reason, since, from) => `Sekarang “${mode}”: ${reason} sejak ${since}. Saya akan kembali ke “${from}” saat tersedia lagi.`,
    stayIn: (mode) => `Tetap di “${mode}”`,
    warnTitle: 'Suara speaker dipilih — tidak akan berbunyi tanpa cloud speaker',
    warnText: 'Di mode “AI Anda”, suara kami yang akan bicara (atau speaker akan diam jika tidak ada server suara sendiri). Pilih suara Anda sendiri — atau lanjutkan seperti ini.',
    pickOwnVoice: 'Pilih suara sendiri',
    proceed: 'Lanjutkan',
    cancel: 'Batal',
    whoAnswered: 'Siapa menjawab berapa banyak',
    relayObserves: 'Mode “Speaker”: speaker menjawab, DuoWave hanya mengamati.',
    warmingUp: 'DuoWave sedang memuat — ini akan muncul sebentar lagi.',
    legendOwn: 'sendiri',
    legendYandex: 'Speaker',
    legendOff: 'mati',
    capabilities: (n) => `${n} ${plural(n, { one: 'kemampuan', other: 'kemampuan' })}`,
    sayToStation: 'Katakan sesuatu ke speaker — siapa yang menjawab akan muncul di sini.',
    servedSince: (own, yandex) => `dilayani sejak mulai: oleh kami — ${own} · oleh speaker — ${yandex}`,
    couldNot: (n) => ` · tidak tertangani — ${n}`,
    recentRequests: 'Permintaan terbaru',
    conversationHistory: 'Riwayat percakapan',
    notYet: 'Belum didukung',
    allCount: (n) => `Semua ${n}`,
    quoted: (text) => `“${text}”`,
};

export default id;
