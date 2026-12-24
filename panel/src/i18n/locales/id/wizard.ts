// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/wizard.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/wizard';

const id: PartialTranslation<typeof ru> = {
    quote: (name: string) => (/[«“]/.test(name) ? name : `“${name}”`),
    title: (name: string) => `Pasang ${name}`,
    lead: 'Saya akan memasang semua yang diperlukan dan memberi tahu Anda saat bisa dipanggil.',
    what: 'Yang akan dipasang',
    rights: 'Izinkan sekaligus',
    cancel: 'Jangan sekarang',
    start: 'Pasang semua',
    close: 'Tutup',
    hide: 'Sembunyikan',
    retry: 'Coba lagi',
    open: 'Buka',
    later: 'Lanjutkan dari kartu aplikasi — wizard menunjukkan di mana ia berhenti.',
    resume: 'Lanjutkan pemasangan',

    sizeMb: (mb: number) => `${mb} MB`,

    stepCharacter: (name: string) => `${name} akan menjawab di rumah`,
    stepVoice: 'Suara di komputer',
    stepApp: (name: string) => `${name} sedang dimulai`,


    sayWord: (word: string) => `Ucapkan: “${word}, apa kabar?”`,
    sayPhrase: (word: string, phrase: string) => `Ucapkan: “${word}, ${phrase}”`,
    vpnPhrase: 'nyalakan VPN',
    readyApp: (name: string) => `Selesai: ${name} berjalan`,
    settling: (name: string) => `${name} masih menyesuaikan diri`,
    settlingModel: (name: string, percent: number) => `${name} menyesuaikan diri · model ${percent} %`,
    settlingVoice: (name: string, percent: number) => `${name} menyesuaikan diri · suara ${percent} %`,
    settlingStalled: (name: string) => `${name} menyesuaikan diri · unduhan berhenti — mencoba lagi`,
    settlingAway: (name: string) => `${name} menyesuaikan diri · menunggu komputer`,
    settlingFailed: (name: string) => `${name}: suara tidak terpasang`,
    settlingTitle: (name: string) => `${name} menyesuaikan diri`,
    settlingAbout: 'Karakter dan katanya sudah siap. Suara sedang dipasang di komputer — suara lama yang menjawab sampai saat itu, suara baru menyala sendiri.',
    settlingModelRow: 'Model suara',
    settlingModelWait: 'menyiapkan unduhan',
    settlingModelDone: 'terpasang',
    settlingAwayLong: 'komputer sedang offline — akan lanjut saat komputer kembali',
    settlingVoiceRow: 'Suara karakter',
    settlingVoiceOn: 'menyalakan',
    settlingVoiceLater: 'setelah model',
    settlingDrop: 'Berhenti memantau',
    settlingNothingToRetry: 'Tidak ada yang dicoba lagi: suara tidak lagi menunggu model.',
    pillWaits: (name: string) => `${name} — menunggu speaker`,
    pillPreparing: (name: string) => `${name} — menyiapkan di speaker`,
    pillBlocked: (name: string) => `${name}: speaker tidak bisa mengunduh paketnya`,
    blockedTitle: (name: string) => `${name} belum terpasang`,
    blockedText: (why: string) => `Speaker tidak bisa mengunduh paket dengan karakter ini. Saya mencoba lagi setiap dua menit. Penyebabnya: ${why}`,
    /** The speaker did not say why the feed cannot be read. */
    blockedAny: 'umpan tidak menjawab',
    blockedDrop: 'Jangan pasang',
    blockedKeep: 'Tunggu',
    pillGoing: (name: string, percent: number) => `Memasang ${name}, ${percent}%`,
    pillMany: (count: number, percent: number) => `Memasang ${count} ${plural(count, { other: 'aplikasi' })}, ${percent}%`,
    pillStopped: (how: string, name: string) => `${how}: ${name}`,
    pillDone: (name: string) => `Selesai: ${name}`,
    engineSection: 'Model suara',
    engineOnReady: (engine: string) => `Suara di ${engine} — sudah terpasang`,
    engineOther: 'Pilih lainnya',
    engineReady: 'sudah di komputer',
    engineLoading: (percent: number) => `mengunduh · ${percent} %`,
    engineMissing: (gb: string, ram: string) => `mengunduh ${gb} GB · RAM sekitar ${ram} GB`,
    engineWay: { snapshot: 'suaranya sudah siap untuk itu', reference: 'mengambil suara dari sampel', none: '' },
    engineNoRoom: (need: string, free: string) => `tidak muat: butuh ${need} GB, tersedia ${free} GB`,
    diskSome: (names: string[], free: string, fit: string, size: string | null) =>
        `${free} GB tersedia di komputer: ${names.join(' dan ')} tidak muat. ${fit} ${size ? `muat — ${size} GB` : 'sudah terpasang'}.`,
    diskNone: (free: string, smallest: string, need: string, more: string) =>
        `Komputer punya ${free} GB kosong. Model terkecil, ${smallest}, butuh ${need} GB. Kosongkan ${more} GB lagi.`,
    ramShort: (need: string, free: string) => `RAM hampir habis: suara butuh sekitar ${need} GB, tersedia ${free} GB — mungkin agak lambat.`,
    turboAway: (computer: string) => `Komputer “${computer}” sedang offline — suara dipasang saat ia bangun. Pilihan Anda tetap disimpan.`,
    stepModel: (engine: string, computer: string) => `Model ${engine} di “${computer}”`,
    stepVoiceOn: (name: string, computer: string) => `Suara ${name} di “${computer}”`,
    doneTitle: 'Selesai',
    alice: 'Speaker',
};

export default id;
