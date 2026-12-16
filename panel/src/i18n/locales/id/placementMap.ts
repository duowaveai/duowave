// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/placementMap.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/placementMap';

const id: PartialTranslation<typeof ru> = {
    modelsTitle: 'Model dan agen',
    modelsSub: 'ChatGPT, DeepSeek…',
    serviceTitle: 'Layanan cloud',
    alice: 'Speaker',
    columnTitle: 'Speaker',
    columnSub: 'mendengar dan berbicara',
    computerTitle: 'Komputer',
    pcOffSub: 'bisa dimatikan',
    pcHelpsSub: 'membantu',
    homeSubPc: 'speaker dan komputer di jaringan Anda',
    captionPc: 'Pendengaran dan suara bekerja di rumah, di komputer. Hanya teks permintaan yang keluar, ke model dan layanan cloud.',
    homeSubStation: 'hanya speaker, tanpa komputer',
    captionStation: 'Hub berjalan di speaker itu sendiri. Speaker atau cloud yang mendengar dan berbicara, sesuai pilihan Anda, dan model cloud yang berpikir.',
    homeSubTogether: 'speaker dan komputer bersama',
    captionTogether: 'Saat komputer menyala, ia mengenali ucapan dan mengucapkan jawabannya. Saat mati, cloud atau speaker yang melakukannya, jadi speaker tidak pernah diam.',
    capEar: 'Pendengaran',
    capVoice: 'Suara',
    capConn: 'Koneksi',
    silent: 'Suara tidak bisa ke mana pun: hub berjalan di komputer, dan komputer sedang tidur.',
    mapLabel: (text: string) => `Diagram: ke mana suara pergi. ${text}`,
    zoneHome: 'Rumah',
    zoneCloud: 'Cloud',
    zoneCloudSub: 'lewat internet',
    legendHome: 'tetap di rumah',
    legendNet: 'lewat internet',
    legendGateway: 'hub',
    legendSettings: 'pengaturan',
    hears: 'Mendengar',
    thinks: 'Berpikir',
    speaks: 'Berbicara',
};

export default id;
