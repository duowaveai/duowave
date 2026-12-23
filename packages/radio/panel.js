// «Радио»: the app's window (docs/plugins/AUTHORING.md, «Пульт»). A section with nav: "link": no place in the main
// menu, it opens from the app («Открыть»). It shows the default station, the popular list of the home's language and
// the own list with a switch and an order for each station, and the stations the speaker was silent on, with «try
// again». Everything is read and changed through backend.js (contributes.panel.calls); the desk card stays read-only.
import { h } from "preact";
import { useEffect, useState } from "preact/hooks";
import { Card, Note, Rows, Switch, definePlugin, icons, t as translate, useApi, useLocale, usePanelState, useT } from "@duowave/panel-sdk";

const ID = "p-a2fd1d7eb8a4";

const T = {
  ru: {
    title: "Радио",
    loading: "Загружаю станции…",
    failed: "Не получилось открыть радио: {error}",
    defaultTitle: "Станция по умолчанию",
    defaultAbout: "«Включи радио» без названия играет последнюю станцию. Если её нет, играет станция по умолчанию.",
    popularChoice: "Популярное",
    popularTitle: "Популярные станции",
    popularWait: "Станции на этом языке ещё загружаются. Пока играет международный список.",
    ownTitle: "Свой список",
    ownAbout: "Международные станции приложения: они играют после популярных.",
    listAbout: "Выключенная станция не играет ни по названию, ни по «дальше». Стрелки меняют порядок.",
    catalogOff: "Каталог выключен в настройках, поэтому играет только свой список.",
    silentTitle: "Молчавшие станции",
    silentAbout: "На этих станциях колонка молчала за последние сутки, поэтому они играют последними.",
    silentNone: "Молчавших станций нет.",
    silentMark: "молчала",
    retry: "Попробовать снова",
    up: "Выше",
    down: "Ниже",
  },
  en: {
    title: "Radio",
    loading: "Loading stations…",
    failed: "Could not open the radio: {error}",
    defaultTitle: "Default station",
    defaultAbout: "“Play radio” with no name plays the last station. If there is none, the default station plays.",
    popularChoice: "Popular",
    popularTitle: "Popular stations",
    popularWait: "Stations in this language are still loading. Until then, the international list plays.",
    ownTitle: "Own list",
    ownAbout: "The app’s international stations: they play after the popular ones.",
    listAbout: "A switched-off station never plays, not by name and not on “next”. The arrows change the order.",
    catalogOff: "The catalog is off in the settings, so only the own list plays.",
    silentTitle: "Silent stations",
    silentAbout: "The speaker stayed silent on these stations in the last 24 hours, so they play last.",
    silentNone: "No silent stations.",
    silentMark: "silent",
    retry: "Try again",
    up: "Move up",
    down: "Move down",
  },
  de: {
    title: "Radio",
    loading: "Sender werden geladen…",
    failed: "Radio ließ sich nicht öffnen: {error}",
    defaultTitle: "Standardsender",
    defaultAbout: "„Spiel Radio“ ohne Namen spielt den letzten Sender. Gibt es keinen, läuft der Standardsender.",
    popularChoice: "Beliebt",
    popularTitle: "Beliebte Sender",
    popularWait: "Sender in dieser Sprache werden noch geladen. Bis dahin läuft die internationale Liste.",
    ownTitle: "Eigene Liste",
    ownAbout: "Die internationalen Sender der App: Sie laufen nach den beliebten.",
    listAbout: "Ein ausgeschalteter Sender läuft nie, weder per Name noch mit „weiter“. Die Pfeile ändern die Reihenfolge.",
    catalogOff: "Der Katalog ist in den Einstellungen aus, daher läuft nur die eigene Liste.",
    silentTitle: "Stumme Sender",
    silentAbout: "Bei diesen Sendern blieb der Lautsprecher diese Woche stumm, deshalb laufen sie zuletzt.",
    silentNone: "Keine stummen Sender.",
    silentMark: "stumm",
    retry: "Erneut versuchen",
    up: "Nach oben",
    down: "Nach unten",
  },
  es: {
    title: "Radio",
    loading: "Cargando emisoras…",
    failed: "No se pudo abrir la radio: {error}",
    defaultTitle: "Emisora predeterminada",
    defaultAbout: "«Pon la radio» sin nombre pone la última emisora. Si no hay ninguna, suena la predeterminada.",
    popularChoice: "Populares",
    popularTitle: "Emisoras populares",
    popularWait: "Las emisoras en este idioma todavía se están cargando. Mientras tanto suena la lista internacional.",
    ownTitle: "Lista propia",
    ownAbout: "Las emisoras internacionales de la app: suenan después de las populares.",
    listAbout: "Una emisora desactivada nunca suena, ni por su nombre ni con «siguiente». Las flechas cambian el orden.",
    catalogOff: "El catálogo está desactivado en los ajustes, así que solo suena la lista propia.",
    silentTitle: "Emisoras en silencio",
    silentAbout: "El altavoz se quedó en silencio con estas emisoras esta semana, por eso suenan al final.",
    silentNone: "No hay emisoras en silencio.",
    silentMark: "en silencio",
    retry: "Reintentar",
    up: "Subir",
    down: "Bajar",
  },
  fr: {
    title: "Radio",
    loading: "Chargement des stations…",
    failed: "Impossible d’ouvrir la radio : {error}",
    defaultTitle: "Station par défaut",
    defaultAbout: "« Mets la radio » sans nom joue la dernière station. S’il n’y en a pas, la station par défaut joue.",
    popularChoice: "Populaires",
    popularTitle: "Stations populaires",
    popularWait: "Les stations dans cette langue sont encore en chargement. En attendant, la liste internationale joue.",
    ownTitle: "Liste de l’app",
    ownAbout: "Les stations internationales de l’app : elles passent après les populaires.",
    listAbout: "Une station désactivée ne joue jamais, ni par son nom ni avec « suivante ». Les flèches changent l’ordre.",
    catalogOff: "Le catalogue est désactivé dans les réglages : seule la liste de l’app joue.",
    silentTitle: "Stations muettes",
    silentAbout: "L’enceinte est restée muette sur ces stations cette semaine, elles passent donc en dernier.",
    silentNone: "Aucune station muette.",
    silentMark: "muette",
    retry: "Réessayer",
    up: "Monter",
    down: "Descendre",
  },
  pt: {
    title: "Rádio",
    loading: "Carregando estações…",
    failed: "Não foi possível abrir o rádio: {error}",
    defaultTitle: "Estação padrão",
    defaultAbout: "“Liga o rádio” sem nome toca a última estação. Se não houver, toca a estação padrão.",
    popularChoice: "Populares",
    popularTitle: "Estações populares",
    popularWait: "As estações neste idioma ainda estão carregando. Enquanto isso, toca a lista internacional.",
    ownTitle: "Lista própria",
    ownAbout: "As estações internacionais do app: tocam depois das populares.",
    listAbout: "Uma estação desligada nunca toca, nem pelo nome nem com “próxima”. As setas mudam a ordem.",
    catalogOff: "O catálogo está desligado nas configurações, então só toca a lista própria.",
    silentTitle: "Estações em silêncio",
    silentAbout: "A caixa de som ficou em silêncio nestas estações esta semana, por isso elas tocam por último.",
    silentNone: "Nenhuma estação em silêncio.",
    silentMark: "em silêncio",
    retry: "Tentar de novo",
    up: "Subir",
    down: "Descer",
  },
  uk: {
    title: "Радіо",
    loading: "Завантажую станції…",
    failed: "Не вдалося відкрити радіо: {error}",
    defaultTitle: "Станція за замовчуванням",
    defaultAbout: "«Увімкни радіо» без назви грає останню станцію. Якщо її немає, грає станція за замовчуванням.",
    popularChoice: "Популярне",
    popularTitle: "Популярні станції",
    popularWait: "Станції цією мовою ще завантажуються. Поки що грає міжнародний список.",
    ownTitle: "Свій список",
    ownAbout: "Міжнародні станції застосунку: вони грають після популярних.",
    listAbout: "Вимкнена станція не грає ні за назвою, ні за «далі». Стрілки змінюють порядок.",
    catalogOff: "Каталог вимкнено в налаштуваннях, тому грає лише свій список.",
    silentTitle: "Станції, що мовчали",
    silentAbout: "На цих станціях колонка мовчала цього тижня, тому вони грають останніми.",
    silentNone: "Станцій, що мовчали, немає.",
    silentMark: "мовчала",
    retry: "Спробувати знову",
    up: "Вище",
    down: "Нижче",
  },
  tr: {
    title: "Radyo",
    loading: "İstasyonlar yükleniyor…",
    failed: "Radyo açılamadı: {error}",
    defaultTitle: "Varsayılan istasyon",
    defaultAbout: "İsim söylemeden “radyo aç” son istasyonu çalar. Son istasyon yoksa varsayılan istasyon çalar.",
    popularChoice: "Popüler",
    popularTitle: "Popüler istasyonlar",
    popularWait: "Bu dildeki istasyonlar hâlâ yükleniyor. O zamana kadar uluslararası liste çalar.",
    ownTitle: "Kendi liste",
    ownAbout: "Uygulamanın uluslararası istasyonları: popülerlerden sonra çalar.",
    listAbout: "Kapalı bir istasyon ne adıyla ne de “sonraki” ile çalar. Oklar sırayı değiştirir.",
    catalogOff: "Katalog ayarlarda kapalı, bu yüzden yalnızca kendi liste çalar.",
    silentTitle: "Sessiz kalan istasyonlar",
    silentAbout: "Hoparlör bu hafta bu istasyonlarda sessiz kaldı, bu yüzden en son çalarlar.",
    silentNone: "Sessiz kalan istasyon yok.",
    silentMark: "sessiz",
    retry: "Tekrar dene",
    up: "Yukarı",
    down: "Aşağı",
  },
  bn: {
    title: "রেডিও",
    loading: "স্টেশন লোড হচ্ছে…",
    failed: "রেডিও খোলা গেল না: {error}",
    defaultTitle: "ডিফল্ট স্টেশন",
    defaultAbout: "নাম ছাড়া “রেডিও চালাও” বললে শেষ স্টেশন চলে। সেটা না থাকলে ডিফল্ট স্টেশন চলে।",
    popularChoice: "জনপ্রিয়",
    popularTitle: "জনপ্রিয় স্টেশন",
    popularWait: "এই ভাষার স্টেশন এখনও লোড হচ্ছে। ততক্ষণ আন্তর্জাতিক তালিকা চলবে।",
    ownTitle: "নিজের তালিকা",
    ownAbout: "অ্যাপের আন্তর্জাতিক স্টেশন: এগুলো জনপ্রিয়গুলোর পরে চলে।",
    listAbout: "বন্ধ করা স্টেশন নাম বললেও চলে না, “পরেরটা” বললেও না। তীর দিয়ে ক্রম বদলান।",
    catalogOff: "সেটিংসে ক্যাটালগ বন্ধ, তাই শুধু নিজের তালিকা চলে।",
    silentTitle: "চুপ থাকা স্টেশন",
    silentAbout: "এই সপ্তাহে এই স্টেশনগুলোতে স্পিকার চুপ ছিল, তাই এগুলো সবার শেষে চলে।",
    silentNone: "চুপ থাকা কোনো স্টেশন নেই।",
    silentMark: "চুপ ছিল",
    retry: "আবার চেষ্টা করুন",
    up: "উপরে",
    down: "নিচে",
  },
  hi: {
    title: "रेडियो",
    loading: "स्टेशन लोड हो रहे हैं…",
    failed: "रेडियो नहीं खुल सका: {error}",
    defaultTitle: "डिफ़ॉल्ट स्टेशन",
    defaultAbout: "बिना नाम के “रेडियो चलाओ” आख़िरी स्टेशन चलाता है। वह न हो तो डिफ़ॉल्ट स्टेशन चलता है।",
    popularChoice: "लोकप्रिय",
    popularTitle: "लोकप्रिय स्टेशन",
    popularWait: "इस भाषा के स्टेशन अभी लोड हो रहे हैं। तब तक अंतरराष्ट्रीय सूची चलेगी।",
    ownTitle: "अपनी सूची",
    ownAbout: "ऐप के अंतरराष्ट्रीय स्टेशन: ये लोकप्रिय स्टेशनों के बाद चलते हैं।",
    listAbout: "बंद स्टेशन न नाम से चलता है, न “अगला” कहने पर। तीर क्रम बदलते हैं।",
    catalogOff: "सेटिंग्स में कैटलॉग बंद है, इसलिए सिर्फ़ अपनी सूची चलती है।",
    silentTitle: "चुप रहे स्टेशन",
    silentAbout: "इस हफ़्ते इन स्टेशनों पर स्पीकर चुप रहा, इसलिए ये सबसे आख़िर में चलते हैं।",
    silentNone: "कोई चुप रहा स्टेशन नहीं है।",
    silentMark: "चुप रहा",
    retry: "फिर से कोशिश करें",
    up: "ऊपर",
    down: "नीचे",
  },
  id: {
    title: "Radio",
    loading: "Memuat stasiun…",
    failed: "Radio tidak bisa dibuka: {error}",
    defaultTitle: "Stasiun bawaan",
    defaultAbout: "“Putar radio” tanpa nama memutar stasiun terakhir. Kalau tidak ada, stasiun bawaan yang diputar.",
    popularChoice: "Populer",
    popularTitle: "Stasiun populer",
    popularWait: "Stasiun dalam bahasa ini masih dimuat. Sementara itu, daftar internasional yang diputar.",
    ownTitle: "Daftar sendiri",
    ownAbout: "Stasiun internasional aplikasi: diputar setelah yang populer.",
    listAbout: "Stasiun yang dimatikan tidak pernah diputar, baik lewat nama maupun “berikutnya”. Panah mengubah urutan.",
    catalogOff: "Katalog dimatikan di pengaturan, jadi hanya daftar sendiri yang diputar.",
    silentTitle: "Stasiun yang diam",
    silentAbout: "Speaker diam di stasiun ini minggu ini, jadi stasiun ini diputar paling akhir.",
    silentNone: "Tidak ada stasiun yang diam.",
    silentMark: "diam",
    retry: "Coba lagi",
    up: "Naikkan",
    down: "Turunkan",
  },
  tl: {
    title: "Radyo",
    loading: "Nilo-load ang mga istasyon…",
    failed: "Hindi mabuksan ang radyo: {error}",
    defaultTitle: "Default na istasyon",
    defaultAbout: "Ang “buksan ang radyo” na walang pangalan ay magpapatugtog ng huling istasyon. Kung wala, ang default na istasyon.",
    popularChoice: "Sikat",
    popularTitle: "Mga sikat na istasyon",
    popularWait: "Nilo-load pa ang mga istasyon sa wikang ito. Habang hinihintay, ang internasyonal na listahan ang tutugtog.",
    ownTitle: "Sariling listahan",
    ownAbout: "Mga internasyonal na istasyon ng app: tumutugtog ang mga ito pagkatapos ng mga sikat.",
    listAbout: "Hindi kailanman tutugtog ang naka-off na istasyon, sa pangalan man o sa “susunod”. Binabago ng mga arrow ang pagkakasunod-sunod.",
    catalogOff: "Naka-off ang katalogo sa settings, kaya sariling listahan lang ang tumutugtog.",
    silentTitle: "Mga tahimik na istasyon",
    silentAbout: "Tahimik ang speaker sa mga istasyong ito ngayong linggo, kaya huli silang tumutugtog.",
    silentNone: "Walang tahimik na istasyon.",
    silentMark: "tahimik",
    retry: "Subukan ulit",
    up: "Itaas",
    down: "Ibaba",
  },
  ur: {
    title: "ریڈیو",
    loading: "اسٹیشن لوڈ ہو رہے ہیں…",
    failed: "ریڈیو نہیں کھل سکا: {error}",
    defaultTitle: "ڈیفالٹ اسٹیشن",
    defaultAbout: "نام کے بغیر “ریڈیو چلاؤ” آخری اسٹیشن چلاتا ہے۔ وہ نہ ہو تو ڈیفالٹ اسٹیشن چلتا ہے۔",
    popularChoice: "مقبول",
    popularTitle: "مقبول اسٹیشن",
    popularWait: "اس زبان کے اسٹیشن ابھی لوڈ ہو رہے ہیں۔ تب تک بین الاقوامی فہرست چلے گی۔",
    ownTitle: "اپنی فہرست",
    ownAbout: "ایپ کے بین الاقوامی اسٹیشن: یہ مقبول اسٹیشنوں کے بعد چلتے ہیں۔",
    listAbout: "بند اسٹیشن نہ نام سے چلتا ہے، نہ “اگلا” کہنے پر۔ تیر ترتیب بدلتے ہیں۔",
    catalogOff: "ترتیبات میں کیٹلاگ بند ہے، اس لیے صرف اپنی فہرست چلتی ہے۔",
    silentTitle: "خاموش رہنے والے اسٹیشن",
    silentAbout: "اس ہفتے ان اسٹیشنوں پر اسپیکر خاموش رہا، اس لیے یہ سب سے آخر میں چلتے ہیں۔",
    silentNone: "کوئی خاموش اسٹیشن نہیں۔",
    silentMark: "خاموش رہا",
    retry: "دوبارہ کوشش کریں",
    up: "اوپر",
    down: "نیچے",
  },
  vi: {
    title: "Radio",
    loading: "Đang tải các đài…",
    failed: "Không mở được radio: {error}",
    defaultTitle: "Đài mặc định",
    defaultAbout: "Nói “mở radio” không kèm tên sẽ phát đài gần nhất. Nếu chưa có, đài mặc định sẽ phát.",
    popularChoice: "Phổ biến",
    popularTitle: "Đài phổ biến",
    popularWait: "Các đài bằng ngôn ngữ này vẫn đang tải. Trong lúc chờ, danh sách quốc tế sẽ phát.",
    ownTitle: "Danh sách riêng",
    ownAbout: "Các đài quốc tế của ứng dụng: phát sau các đài phổ biến.",
    listAbout: "Đài đã tắt không bao giờ phát, dù gọi tên hay nói “tiếp theo”. Mũi tên đổi thứ tự.",
    catalogOff: "Danh mục đang tắt trong cài đặt, nên chỉ phát danh sách riêng.",
    silentTitle: "Đài bị im lặng",
    silentAbout: "Tuần này loa im lặng ở các đài này, nên chúng phát sau cùng.",
    silentNone: "Không có đài nào bị im lặng.",
    silentMark: "im lặng",
    retry: "Thử lại",
    up: "Lên",
    down: "Xuống",
  },
};

// The home's language by name, in the window's language: «Deutsch», «немецкий».
function languageName(code, locale) {
  try {
    const name = new Intl.DisplayNames([locale], { type: "language" }).of(code);
    return name ? name.charAt(0).toLocaleUpperCase(locale) + name.slice(1) : code;
  } catch {
    return code;
  }
}

function StationList({ list, items, busy, act, tr }) {
  return h(
    "div",
    { class: "radio-list" },
    items.map((station, index) =>
      h(
        "div",
        { class: `radio-row${station.off ? " is-off" : ""}`, key: station.id },
        h(
          "div",
          { class: "radio-text" },
          h("span", { class: "radio-name" }, station.title),
          station.about || station.broken
            ? h("span", { class: "t-caption radio-about" }, [station.broken ? tr("silentMark") : "", station.about].filter(Boolean).join(", "))
            : null,
        ),
        h(
          "div",
          { class: "radio-tools" },
          h("button", {
            type: "button",
            class: "radio-move",
            title: tr("up"),
            "aria-label": `${tr("up")}: ${station.title}`,
            disabled: busy || index === 0,
            onClick: () => act("moveStation", { id: station.id, list, delta: -1 }),
          }, "↑"),
          h("button", {
            type: "button",
            class: "radio-move",
            title: tr("down"),
            "aria-label": `${tr("down")}: ${station.title}`,
            disabled: busy || index === items.length - 1,
            onClick: () => act("moveStation", { id: station.id, list, delta: 1 }),
          }, "↓"),
          h(Switch, { on: !station.off, label: station.title, disabled: busy, onChange: (on) => act("toggleStation", { id: station.id, on }) }),
        ),
      ),
    ),
  );
}

function RadioWindow() {
  const tr = useT(T);
  const locale = useLocale();
  const api = useApi(ID);
  const { version } = usePanelState();
  const [data, setData] = useState(null);
  const [error, setError] = useState(null);
  const [busy, setBusy] = useState(false);

  // Re-read when the app's data changes (a voice command, another panel): `version` grows.
  useEffect(() => {
    let live = true;
    api.call("radioWindow").then((answer) => live && (setData(answer), setError(null)), (failure) => live && setError(String(failure?.message ?? failure)));
    return () => { live = false; };
  }, [api, version]);

  const act = (fn, input) => {
    setBusy(true);
    api.call(fn, input)
      .then((answer) => { setData(answer); setError(null); })
      .catch((failure) => setError(String(failure?.message ?? failure)))
      .finally(() => setBusy(false));
  };

  if (!data) return h("div", { class: "radio-window" }, h(Note, { tone: error ? "error" : "meta" }, error ? tr("failed", { error }) : tr("loading")));

  const silentRows = data.silent.map((one) => ({
    text: one.title,
    time: new Date(one.at).toISOString(),
    mark: "warn",
    actions: [{ text: tr("retry"), tap: "clearBroken", with: { id: one.id } }],
  }));

  return h(
    "div",
    { class: "radio-window" },
    error ? h(Note, { tone: "error" }, tr("failed", { error })) : null,
    h(
      Card,
      { title: tr("defaultTitle") },
      h(Note, null, tr("defaultAbout")),
      h(
        "select",
        {
          class: "radio-select",
          value: data.default,
          disabled: busy,
          "aria-label": tr("defaultTitle"),
          onChange: (event) => act("setDefault", { id: event.currentTarget.value }),
        },
        h("option", { value: "popular" }, tr("popularChoice")),
        data.choices.map((one) => h("option", { value: one.id, key: one.id }, one.title)),
      ),
    ),
    h(
      Card,
      { title: tr("popularTitle"), meta: languageName(data.language, locale) },
      h(Note, null, tr("listAbout")),
      data.popular.ready ? null : h(Note, { tone: "warning" }, tr("popularWait")),
      data.catalog ? null : h(Note, { tone: "warning" }, tr("catalogOff")),
      h(StationList, { list: "popular", items: data.popular.items, busy, act, tr }),
    ),
    data.own
      ? h(
          Card,
          { title: tr("ownTitle") },
          h(Note, null, tr("ownAbout")),
          h(StationList, { list: "own", items: data.own.items, busy, act, tr }),
        )
      : null,
    h(
      Card,
      { title: tr("silentTitle") },
      h(Note, null, silentRows.length > 0 ? tr("silentAbout") : tr("silentNone")),
      silentRows.length > 0 ? h(Rows, { rows: silentRows, busy, onTap: (fn, input) => act(fn, input) }) : null,
    ),
  );
}

export default definePlugin({
  id: ID,
  sections: [{ id: ID, title: translate(T, "title"), icon: icons.music, Screen: RadioWindow, nav: "link" }],
});
