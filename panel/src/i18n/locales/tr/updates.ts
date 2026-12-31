// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/updates.ts (a person who checked it writes «// checked» here).
// A phrase about a device is whole for each case: `mac`, `computer`, `speaker` (device-word.ts).

const WILL: Record<number, string> = { 2: 'İki cihaz güncellenecek', 3: 'Üç cihaz güncellenecek', 4: 'Dört cihaz güncellenecek' };

export default {
    lead: 'Her cihazda hangi sürümün yüklü olduğu.',

    // A new version is out. `names`: “Mac in the study and speaker “Kitchen””
    out: (version: string) => `${version} sürümü çıktı`,
    urgent: (version: string) => `Acil güncelleme: ${version}`,
    will: (names: string, _several: boolean) => `Güncellenecek: ${names}`,
    willCount: (n: number) => WILL[n] ?? `${n} cihaz güncellenecek`,
    now: (version: string) => `Şu anda ${version} yüklü`,
    whatsNew: 'Yenilikler',
    whatsNewIn: (version: string) => `${version} sürümündeki yenilikler`,
    whatsNewHere: 'Bu sürümdeki yenilikler',
    all: 'Tümünü güncelle',
    one: 'Güncelle',
    onlyOwner: 'Yalnızca evin sahibi güncelleyebilir.',
    urgentAuto: 'Önemli bir sorunu düzeltir. DuoWave bunu bir saat içinde kendisi yükler, isterseniz şimdi de yükleyebilirsiniz.',
    urgentManual: 'Önemli bir sorunu düzeltir. En kısa sürede yükleyin.',

    // An update goes
    goes: (version: string) => `${version} yükleniyor`,
    doneOf: (done: number, total: number) => `${done}/${total}`,
    left: { mac: 'Geriye Mac kaldı', computer: 'Geriye bilgisayar kaldı', speaker: 'Geriye hoparlör kaldı' },
    inTurn: 'Cihazlar sırayla güncelleniyor',

    // Everything is fresh
    fresh: 'Her şey güncel',
    version: (version: string) => `Sürüm ${version}`,
    newest: (checked: string) => `Daha yenisi yok. ${checked}`,
    checkedToday: (time: string) => `Son kontrol: bugün ${time}`,
    checkedYesterday: (time: string) => `Son kontrol: dün ${time}`,
    checkedOn: (day: string, time: string) => `Son kontrol: ${day} ${time}`,
    checking: 'Yeni sürüm olup olmadığı kontrol ediliyor',
    check: 'Kontrol et',
    notRead: 'Yeni sürümler kontrol edilemedi',
    notReadYet: 'Yeni sürümler henüz kontrol edilmedi',
    noFeed: 'Yeni sürümler burada kontrol edilmiyor',
    noFeedSub: 'Nereden alınacakları belirtilmemiş.',

    // The computer sleeps
    asleep: (name: string) => `${name} uyuyor`,
    speakerWaits: 'Hoparlör güncellenmek için onu bekliyor.',
    later: 'Uyanınca güncelleme kendiliğinden başlayacak.',
    itself: 'Uyanınca güncellenecek.',
    wake: { mac: 'Mac’i uyandır', computer: 'Bilgisayarı uyandır' },
    waking: 'Uyandırılıyor…',
    notWoke: { mac: 'Mac uyanmadı. Çevrimiçi olunca güncelleme kendiliğinden başlayacak.', computer: 'Bilgisayar uyanmadı. Çevrimiçi olunca güncelleme kendiliğinden başlayacak.' },
    whenAwake: 'Uyanınca güncelle',
    callOff: 'İptal et',

    // It did not go in
    failed: 'Yeni sürüm yüklenemedi',
    retry: 'Yeniden dene',

    // Only by hand
    byHand: 'Buradan yüklenemez. Ne yapılacağı cihazın yanında yazıyor.',

    // The devices in their order. `first`, `next`: one of several, `only`: the only one
    inOrder: 'Sırasıyla cihazlar',
    devices: 'Cihazlar',
    fromTo: (from: string, to: string) => `${from} sürümünden ${to} sürümüne`,
    only: { itself: 'Yeni sürümü indirecek', mac: 'Yeni sürümü Mac’ten alacak', computer: 'Yeni sürümü bilgisayardan alacak' },
    first: { itself: 'İlk sırada, yeni sürümü indirecek', speaker: 'İlk sırada, yeni sürümü indirecek', mac: 'İlk sırada, yeni sürümü Mac’ten alacak', computer: 'İlk sırada, yeni sürümü bilgisayardan alacak' },
    next: { itself: 'Sonraki sırada, yeni sürümü indirecek', mac: 'Sonraki sırada, yeni sürümü Mac’ten alacak', computer: 'Sonraki sırada, yeni sürümü bilgisayardan alacak' },
    short: { first: 'İlk', firstSpeaker: 'İlk', next: 'Sonraki' },
    waits: 'Sırasını bekliyor',
    waitsFor: { mac: 'Mac’i bekliyor', computer: 'Bilgisayarı bekliyor' },
    downloads: 'Yeni sürümü indiriyor',
    sends: { mac: 'Mac ona yeni sürümü gönderiyor', computer: 'Bilgisayar ona yeni sürümü gönderiyor' },
    installs: 'Yeni sürümü yüklüyor',
    restarts: 'Yeniden başlıyor',
    tries: 'Yeni sürümü deniyor',
    done: 'Tamamlandı',
    sleeps: 'Uyuyor',
    sleepsLater: 'Uyuyor, uyanınca güncellenecek',
    unknown: 'Çevrimdışı',

    // Under the list
    willRestart: 'Güncelleme sırasında DuoWave yeniden başlayacak.',
    willRestartEach: 'Güncelleme sırasında DuoWave her cihazda yeniden başlayacak.',
    keepOn: { mac: 'Güncelleme sürerken Mac’i kapatmayın.', computer: 'Güncelleme sürerken bilgisayarı kapatmayın.' },
    goesBack: (version: string) => `Yeni sürüm hoparlörde başlamazsa hoparlör kendiliğinden ${version} sürümüne döner.`,
    whyFirst: { mac: 'Hoparlöre yeni sürümünü Mac verir, bu yüzden ilk o güncellenir.', computer: 'Hoparlöre yeni sürümünü bilgisayar verir, bu yüzden ilk o güncellenir.' },
    phoneApp: (store: string) => `Telefondaki uygulama ${store} üzerinden güncellenir.`,
    trialTrying: (version: string, until: string) => `Hoparlör ${until} saatine kadar ${version} sürümünü deniyor. Sürüm başlamazsa hoparlör kendiliğinden öncekine döner.`,
    trialWaiting: 'Yeni sürüm denemeyi geçti. Hoparlör sustuğunda DuoWave birkaç saniyeliğine yeniden başlayacak.',
    trialStuck: (version: string, why: string) => `${version} sürümü çalışıyor ama hoparlöre kaydedilmedi. ${why}`,
    trialAppsPaused: 'Deneme sırasında hoparlörün uygulamaları kapalı, sonra kendiliğinden açılacaklar.',

    // “More”: `inside` is what is in it, with commas between
    inside: { check: 'şimdi kontrol et', auto: 'hoparlörü otomatik güncelle', alone: { mac: 'onu Mac olmadan güncelle', computer: 'onu bilgisayar olmadan güncelle' }, notes: 'bu sürümdeki yenilikler' },
    checkNow: 'Şimdi kontrol et',
    auto: 'Hoparlörü otomatik güncelle',
    autoSub: { mac: 'Mac güncellenince yeni sürümü hoparlöre kendisi verir', computer: 'Bilgisayar güncellenince yeni sürümü hoparlöre kendisi verir' },
    alone: { mac: 'Hoparlörü Mac olmadan güncelle', computer: 'Hoparlörü bilgisayar olmadan güncelle' },
    aloneSub: 'Yeni sürümü kendisi indirecek',
    aloneTitle: { mac: 'Hoparlör Mac olmadan güncellensin mi?', computer: 'Hoparlör bilgisayar olmadan güncellensin mi?' },
    aloneText: {
        mac: 'Hoparlöre yeni sürümünü genellikle Mac verir. Mac olmadan hoparlör sürümü kendisi indirir, imzasını kontrol eder ve dener. Yeni sürüm başlamazsa hoparlör öncekine döner. Mac çevrimiçi olunca DuoWave’i onda da güncelleyin.',
        computer: 'Hoparlöre yeni sürümünü genellikle bilgisayar verir. Bilgisayar olmadan hoparlör sürümü kendisi indirir, imzasını kontrol eder ve dener. Yeni sürüm başlamazsa hoparlör öncekine döner. Bilgisayar çevrimiçi olunca DuoWave’i onda da güncelleyin.',
    },

    // The strip over a place
    strip: 'DuoWave’in yeni sürümü',
    about: (name: string, what: string) => `${name}. ${what}`,
    open: 'Ayrıntılar',
    hide: 'Sonraki sürüme kadar gizle',
};
