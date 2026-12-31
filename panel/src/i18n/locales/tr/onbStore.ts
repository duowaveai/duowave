// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/onbStore.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbStore';

const tr: PartialTranslation<typeof ru> = {
    title1: 'DuoWave’e ekleyebileceğiniz',
    title2: 'her şey',
    about: 'DuoWave’in içindeki mağaza: karakterler, sesler, kişilikler ve Uygulamalar. Hepsi tek dokunuşla kurulur ve kaldırılır.',
    checkSigned: 'Katalogda yalnızca denetlenmiş öğeler var. Her Uygulama neye erişebildiğini ve nerede çalıştığını gösterir.',
    checkUpdates: 'Güncellemeler kendiliğinden gelir; sayıları “Uygulamalar”da görünür.',
    checkSources: 'Kendi kaynaklarınız: başka yazarların akışları bir bağlantıyla eklenir.',
    ownLine: 'Katalogda yok mu? İhtiyacınızı söyleyin, DuoWave Uygulamayı kendisi yapar; tıpkı önceki adımdaki yılan oyunu gibi.',
    open: 'Kataloğu aç',
    tabsLabel: 'Ne gösterilsin',
    tabs: {
        apps: 'Uygulamalar',
        chars: 'Karakterler',
        voices: 'Sesler',
        manners: 'Kişilikler',
    },
    abouts: {
        apps: 'Uygulamalar Ana ekrandaki Widget’ler, ses Becerileri ve pencerelerdir. Her biri nerede çalıştığını gösterir: Hoparlörde, bilgisayarda veya çevrimiçi.',
        chars: 'Karakter, bir kişilik ve bir sestin bir araya gelmesidir. Değiştirmek kimin cevap verdiğini hemen değiştirir; Ev Hafızası ortak kalır.',
        voices: 'Sesler tek başına kurulabilir ve herhangi bir karaktere verilebilir. Dinlemek için dokunun.',
        manners: 'Kişilik, karakterin nasıl konuştuğunu belirler: tarzını, cevap uzunluğunu, neyi hatırladığını. Fikir edinmeniz için aşağıda örnekler var.',
    },
    install: 'Kur',
    installing: 'Kuruluyor…',
    installed: 'Kuruldu ✓',
    update: 'Güncelle',
    switchOn: 'Aç',
    make: 'Yap',
    chipRecommended: 'önerilen',
    wordLine: (word: string) => `Kelime: “${word}”`,
    chipSoon: 'yakında',
    chipHave: 'mevcut',
    chipExample: 'örnek',
    chipUpdate: 'güncelleme',
    chipBoth: 'Hoparlörde ve bilgisayarda',
    reading: 'Katalog okunuyor…',
    noApps: 'Katalogda bu Ev için henüz Uygulama yok — kendiniz yapabilirsiniz: “Kendi Uygulamanızı yapın”.',
    noChars: 'Katalogda henüz karakter yok — davetle ekleyebilir veya “Karakter” bölümünde kendinizinkini yapabilirsiniz.',
    more: (count: number) => `Katalogda ${count} tane daha var.`,
    examples: {
        own: { t: 'Kendi Uygulamanızı yapın', s: 'İhtiyacınızı anlatın: bir Widget, bir Beceri veya bir pencere. Atölye yapıp gösterir.' },
        vEn: { t: 'İngilizce sesler', s: 'İngilizce için sesler: karakter, sorduğunuz dilde cevap verir.' },
        vOwn: { t: 'Kendi sesiniz', s: 'Bir örnek kayıttan yapılan ses. Bu bilgisayardaki ses laboratuvarında hazırlanır.',
        s__mac: 'Bir örnek kayıttan yapılan ses. Bu Mac’teki ses laboratuvarında hazırlanır.' },
        mShort: { t: 'Kısa ve net', s: 'Bir-iki cümle, giriş yok. “İşe varmak ne kadar sürer?” — “22 dakika.”' },
        mNanny: { t: 'Bakıcı', s: 'Çocuklar için yumuşak, basit ve şefkatli: masallar, “gökyüzü neden mavi”.' },
        mTeacher: { t: 'İngilizce öğretmeni', s: 'Cevap verir ve yol boyunca düzeltir: “it is I went, not I goed”.' },
        mCook: { t: 'Aşçı', s: 'Evde olanlardan tarifler; kimin ne yemediğini de hatırlar.' },
        mCoach: { t: 'Antrenör', s: 'Sizi teşvik eder, setleri ve dinlenmeyi sayar, hak ettiğinizde övgü verir.' },
        mOwn: { t: 'Kendi kişiliğiniz', s: 'Karakterin nasıl olması gerektiğini kelimelerle anlatın — herhangi bir sesle.' },
    },
};

export default tr;
