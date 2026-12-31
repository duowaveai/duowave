// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/voiceHome.ts (a person who checked it writes «// checked» here).
// rows of the own voice) and of «a voice is waiting» on any screen (voice/pending-voice.tsx).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/voiceHome';

const id: PartialTranslation<typeof ru> = {
    pageVoice: 'Suara',
    pageVoiceSub: 'Siapa yang bicara, model, suara Anda sendiri',
    pageHearing: 'Pendengaran',
    pageHearingSub: 'Siapa yang mendengar, model, kata',

    waitTitle: 'Suara menunggu',
    waitPill: (name: string) => `${name} menunggu keputusan Anda`,
    waitPillFailed: (name: string) => `${name}: suara tidak bisa dimulai`,
    waitPillModel: (name: string, model: string) => `${name}: memasang ${model}`,
    waitPillAnyModel: (name: string) => `${name}: memasang model suara`,
    waitPillBackup: (name: string) => `${name}: memasang suara cadangan`,
    backupCant: (name: string) => `Suara ${name} tidak bisa jalan di komputer ini.`,
    backupCant__mac: (name: string) => `Suara ${name} tidak bisa jalan di Mac ini.`,
    backupInstall: (name: string, voice: string) => `Memasang suara cadangan ${voice}. Di sini ${name} akan bicara dengannya.`,
    backupChip: (name: string) => `${name} · suara cadangan`,
    waitPillFile: (name: string) => `${name}: mengunduh suara`,
    waitPillImprint: (name: string) => `${name}: merekam suara`,
    waitPillPercent: (line: string, percent: number) => `${line} · ${percent} %`,
    waitDot: 'Suara menunggu keputusan Anda',
    waitOn: (computer: string) => `di "${computer}"`,
    waitMeanwhile: 'Sampai Anda menjawab, suara sebelumnya yang bicara.',
    waitLater: 'Putuskan nanti',
    waitAdminOnly: 'Hanya pemilik yang bisa menjawab.',

    modelTitle: (name: string) => `Model suara "${name}"`,
    modelSub: (computer: string) => `Bunyi di "${computer}"`,
    modelNow: (engine: string, state: string) => `Sekarang ${engine}, ${state}`,
    modelApply: (engine: string) => `Pindah ke ${engine}`,
    modelApplied: 'Pilihan disimpan: model akan terpasang di komputer, dan suara berganti sendiri.',
    modelAway: 'Komputer dengan suara ini sedang offline. Anda bisa memilih model saat komputer itu kembali.',
    modelNone: 'Komputer tidak punya model yang bisa membunyikan suara ini, jadi suara cadangan yang bicara.',
    modelNoRoom: (list: string, free: string) => `Ini tidak muat di disk: ${list}. ${free} GB tersedia.`,
    ownHereOnly: 'Suara sendiri direkam di komputer Turbo. Buka DuoWave di sana: “Pengaturan” → “Deevi”.',

    ownRowSub: 'Suara dari rekaman Anda',
    ownCount: (n: number) => `Suara direkam: ${n}`,
    ownCreate: 'Buat suara Anda',

    computerVoices: 'Suara komputer',
    computerHearing: 'Pendengaran komputer',

    wordTitle: 'Kata pengaktif',
    wordsTitle: 'Kata-kata',
    wordIs: (word: string) => `Merespons "${word}".`,
    wordDefault: (word: string) => `Merespons "${word}", seperti bawaan pabrik.`,
    wordAbout: 'Kata sendiri datang bersama karakter. Belum ada kata, Anda bisa menemukannya di katalog.',
    wordAboutMany: 'Speaker mendengarkan satu kata: nyalakan kata lain, dan kata sebelumnya mati. Kata yang mati tidak memakai ingatan speaker.',
    wordAliceOnly: (word: string) => `Hanya "${word}"`,
    wordListening: 'Mendengarkan',
    wordOff: 'Mati',
    wordTurnOn: 'Nyalakan',
    wordTurnOff: 'Matikan',
    wordFind: 'Cari kata',
    wordRemoveAll: 'Hapus semua kata',
    wordRemoveAllTitle: 'Hapus semua kata?',
    wordRemoveAllText: 'Kata-kata akan dihapus dari speaker, dan ingatan serta penyimpanannya menjadi lega. Speaker akan merespons kata bawaannya. Anda bisa mengembalikan kata-kata dari katalog.',
    wordOpen: 'Pilih karakter',

    briefTitle: 'Suara dan pendengaran',
    briefVoice: 'Suara',
    briefHearing: 'Pendengaran',
    briefVoiceAbout: 'Siapa yang bicara, model, suara Anda sendiri',
    briefHearingAbout: 'Model pengenalan',

    onbOwnTitle: 'Atau suara Anda sendiri',
    onbOwnAbout: 'Speaker bisa menjawab dengan suara Anda: bacakan teks selama satu menit, dan suaranya siap dalam semenit.',
    onbOwnCreate: 'Buat suara Anda',
    onbOwnOn: 'Selesai: speaker bicara dengan suara Anda.',
    onbOwnStationMissed: (problem: string) => `Suaranya sudah siap, tetapi speaker belum beralih: ${problem}. Ganti di “Pengaturan” → “Deevi”.`,
};

export default id;
