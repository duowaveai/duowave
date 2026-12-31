// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/time.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/time';

const words: PartialTranslation<typeof ru> = {
    picture: 'Hari di rumah, dengan jam tenang di dalamnya',
    night: 'Tenang',
    day: 'DuoWave boleh bicara duluan',
    dayAll: 'Tanpa jam tenang',
    fromChip: 'Dari',
    toChip: 'Sampai',
    fromLabel: 'Jam tenang mulai',
    toLabel: 'Jam tenang selesai',
    now: (time: string) => `Sekarang ${time}`,
    dnd: 'Jangan ganggu',
    dndOn: (at: string) => `Hening sampai ${at}: DuoWave, agen, dan aplikasi hanya menjawab. Kabar baru menunggu.`,
    dndOff: 'Nyalakan saat Anda butuh hening sekarang juga. Mati sendiri setelah 12 jam.',
    quiet: 'Jam tenang',
    quietAbout: 'Saat itu DuoWave, agen, dan aplikasi hanya menjawab, tidak pernah bicara duluan. Berita menunggu sampai pagi.',
    quietOff: 'Mati: DuoWave, agen, dan aplikasi boleh bicara kapan saja.',
    when: 'Kapan tenang',
    until: 'sampai',
    zone: 'Zona waktu',
    zoneAbout: 'Jam tenang, jadwal, pekerjaan malam, dan waktu dalam jawaban mengikuti zona ini.',
    zoneOwn: 'Sama dengan komputer ini',
    zoneOwn__mac: 'Sama dengan Mac ini',
    zoneOwnStation: 'Sama dengan speaker',
    zoneNone: 'Belum dipilih',
    zoneNoneAbout: 'Komputer ini tidak memberi tahu zona waktunya. Pilih tempat Anda tinggal.',
    zoneNoneAbout__mac: 'Mac ini tidak memberi tahu zona waktunya. Pilih tempat Anda tinggal.',
    zonePick: 'Pilih zona waktu',
    zoneSearch: 'Kota atau negara',
    zoneNotFound: 'Tidak ditemukan. Coba negara atau kota yang lebih besar.',
    zoneMore: (n: number) => `Ditampilkan ${n} yang pertama. Persempit pencarian.`,
    nightWork: 'Pekerjaan malam',
    nightAbout: 'Deevi merapikan ingatan dan pelajarannya saat Anda tidur.',
    schedule: 'Jadwal',
    toTime: 'Jam tenang dan jadwal',
    toTimeSub: 'Kapan agen diam, pantauan, pengingat, dan tugas terjadwalnya',
};

export default words;
