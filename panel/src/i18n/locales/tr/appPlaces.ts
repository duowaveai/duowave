// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/appPlaces.ts (a person who checked it writes «// checked» here).
// «More», the setup of the places. How many are in sight is decided in shell/app-places.ts (SIDE_ROWS, DOCK_WIDE,
// DOCK_NARROW): the numbers in words are the same.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/appPlaces';

const words: PartialTranslation<typeof ru> = {
    more: 'Diğer',
    moreCount: (n: number) => `${n} tane daha`,
    moreApps: 'Diğer uygulamalar',
    fold: 'Daha az göster',
    pageComes: 'Uygulama yükleniyor',
    pageAway: 'Hub yanıt vermiyor. Geri geldiğinde sayfa açılacak.',
    title: 'Menüdeki uygulamalar',
    setup: 'Solda ve altta ne gösterilsin',
    tune: 'Özelleştir',
    side: 'Solda',
    dock: 'Altta',
    inSide: (app: string) => `${app}, solda`,
    inDock: (app: string) => `${app}, altta`,
    drag: 'Sıralamak için sürükleyin',
    move: (app: string) => `${app}: yukarı ve aşağı oklarla taşıyın`,
    moved: (app: string, at: number, of: number) => `${app}: ${of} içinde ${at}. sıra`,
    under: '«Diğer» altında',
    sideNote: 'Altıdan fazla uygulama olunca ilk beşi görünür, kalanlar dokununca açılır.',
    dockNote: (n: number) => `Bu ekranın altına ${n} uygulama sığar. Daha fazlasını seçerseniz son düğme «Diğer» olur.`,
    dockEverywhere: 'Bilgisayara dört, telefona iki uygulama sığar. Kalanlar «Diğer» altına gider.',
    appsCome: 'Uygulamalar yükleniyor',
    away: 'Hub yanıt vermiyor. Geri geldiğinde menüyü ayarlayabilirsiniz.',
    none: 'Kendi sayfası olan uygulamalar burada görünür.',
    newApps: 'Yeni uygulamalar',
    after: 'Yükledikten sonra uygulamayı koy',
    afterAbout: 'Yalnızca kendi sayfası olan uygulamalar',
    afterAsks: 'Uygulamanın istediği yere',
    afterSide: 'Sola',
    afterNone: 'Hiçbir yere',
    where: 'Nerede gösterilsin',
    whereSide: 'Soldaki listede',
    whereDock: 'Altta',
    whole: 'Menüdeki tüm uygulamalar',
    news: (n: number) => `${n} yeni`,
    hasNews: 'Yeni bir şey var',
    showNews: 'Sayıyı göster',
    showNewsAbout: 'Uygulamada kaç yeni şey olduğu',
    newsOf: (app: string) => `${app}, yeni öğe sayısı`,
};

export default words;
