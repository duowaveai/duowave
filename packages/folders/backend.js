// «Папки» — голосом по домашней папке DuoWave (docs/plans/shared-folders.md). «Что в папке Фото», «открой папку
// Рецепты», «покажи фото из Отпуска», «прочитай файл борщ», «найди рецепт борща», «запиши в папку Рецепты блины…»,
// «что на флешке». Дальше разговор идёт без «Алиса» три минуты: «дальше», «предыдущая», «назад», «номер три»,
// «открой …», «прочитай», «найди …», «запиши …», «хватит».
//
// Фото и видео открываются и окном на экране компьютера (device/screen): «оставь», «закрой», «пауза», «продолжи»;
// агенту — folder_show и folder_play, окнами он правит инструментами screen_* шлюза.
//
// Где человек сейчас — в своём kv по колонке (`walk:<колонка>`), последняя колонка — `last`: большая карточка на столе
// показывает то же место, её кнопки ведут ту же прогулку. Код ничего не решает о том, что уходит из дома: шлюз говорит
// `speak` у папки (можно ли называть файлы вслух — свой голос или галочка), а облачной модели без галочки папка сама не
// даётся. Без `speak` «Папки» говорят только числа и «на экране».

const HOME = "files/home";
const ATTACHED = "files/home/Connected";
const PAGE = 200;
const SAID = 5;
const CHUNK = 900;
const WALK = { handler: "walk" };
const SCREEN = "device/screen";
const SHOWN = ["image", "video", "audio"];

// ——— Тексты на языке дома ———

const T = {
  ru: {
    folder: { one: "папка", few: "папки", many: "папок" },
    file: { one: "файл", few: "файла", many: "файлов" },
    things: { one: "вещь", few: "вещи", many: "вещей" },
    windows: { one: "окно", few: "окна", many: "окон" },
    recordings: { one: "запись", few: "записи", many: "записей" },
    and: " и ",
    nothing: "ничего",
    empty: "В «{title}» пусто.",
    onScreenCounts: "В «{title}» {counts}. Они на экране.",
    listFirst: "В «{title}» {counts}: {names}{more}. Что открыть?",
    listNext: "Дальше: {names}{more}. Что открыть?",
    more: ", и ещё {rest}",
    showing: "Показываю «{name}».",
    showingBare: "Показываю на экране.",
    videoNoScreen: "Видео показываю окном на компьютере с приложением DuoWave, а его здесь нет.",
    playingOnScreen: "Включаю «{name}» на экране.",
    playingOnScreenBare: "Включаю на экране.",
    playing: "Включаю «{name}».",
    playingBare: "Включаю.",
    cantRead: "Этот файл на экране: прочитать его вслух я не могу.",
    unreadable: "Не читается: {error}",
    thatsAll: "Это всё.",
    textOnScreen: "Текст на экране.",
    goOn: " … Дальше?",
    restOnScreen: "Остальное на экране.",
    nothingMore: "Больше ничего. Скажите название или «назад».",
    listStart: "Это начало списка.",
    last: "Это последняя.",
    first: "Это первая.",
    noFolders: "Папок пока нет.",
    folderList: "Папки: {names}. Какую открыть?",
    noFolder: "Папки «{name}» нет. Скажите «какие у меня папки».",
    folderNotFound: "Папки «{name}» не нашла.",
    noPhotos: "В «{title}» нет фотографий.",
    photo: "фото",
    photosFirst: "В «{title}» {count} {photos}. Показываю первое.",
    nothingFound: "Ничего не нашла по «{query}».",
    found: "Нашла «{name}». {rest}",
    whichFolder: "В какую папку? Скажите: «запиши в папку Рецепты …».",
    whatToWrite: "Что записать?",
    written: "Записала «{name}» в «{folder}».",
    driveNotOpen: "Флешка подключена, но ещё не открыта. Открыть?",
    noDrives: "Флешек не вижу.",
    aDrive: "флешка",
    driveFound: "Подключена {name}. Посмотреть, что на ней?",
    notOpening: "Хорошо, не открываю.",
    yesOrNo: "Открыть флешку? Скажите «да» или «нет».",
    opened: "Открыла. {rest}",
    notOpened: "Не открылась: {error}",
    noMedia: "Здесь нет фото, видео и звука.",
    openedWindows: "открыла {count} {windows}",
    windowsOnlyApp: "окнами показываю только на компьютере с приложением DuoWave",
    playingRecordings: "включаю {count} {recordings}",
    closed: "Закрыла.",
    noWindow: "Окна «{name}» нет.",
    ok: "Хорошо.",
    kept: "Оставила на экране.",
    nothingToKeep: "На экране нечего оставлять.",
    paused: "Пауза.",
    nothingPlays: "Ничего не играет.",
    resumed: "Продолжаю.",
    nothingPaused: "Ничего не на паузе.",
    whatToRead: "Что прочитать? Скажите название.",
    notFound: "Не нашла «{query}».",
    sayFolder: "Скажите название папки.",
    notUnderstood: "Не поняла. Скажите название, «дальше», «назад» или «хватит».",
    cardHint: "Скажите: «Алиса, что в папке Фото»",
    homeFolders: "Папки дома.",
    position: "{where} · {at} из {total}",
    back: "Назад",
    previous: "Предыдущая",
    next: "Следующая",
    onward: "Дальше",
    up: "Наверх",
    emptyCard: "Пусто.",
    note: "Заметка",
    saved: "Записано.",
    kind_folder: "папка",
    kind_image: "фото",
    kind_text: "текст",
    kind_pdf: "pdf",
    kind_doc: "документ",
    kind_audio: "звук",
    kind_video: "видео",
    kind_other: "файл",
  },
  en: {
    folder: { one: "folder", other: "folders" },
    file: { one: "file", other: "files" },
    things: { one: "item", other: "items" },
    windows: { one: "window", other: "windows" },
    recordings: { one: "recording", other: "recordings" },
    and: " and ",
    nothing: "nothing",
    empty: "“{title}” is empty.",
    onScreenCounts: "“{title}” has {counts}. They’re on the screen.",
    listFirst: "“{title}” has {counts}: {names}{more}. Which one should I open?",
    listNext: "Next: {names}{more}. Which one should I open?",
    more: ", and {rest} more",
    showing: "Showing “{name}”.",
    showingBare: "Showing it on the screen.",
    videoNoScreen: "I show videos in a window on a computer with the DuoWave app, and there isn’t one here.",
    playingOnScreen: "Playing “{name}” on the screen.",
    playingOnScreenBare: "Playing it on the screen.",
    playing: "Playing “{name}”.",
    playingBare: "Playing.",
    cantRead: "This file is on the screen: I can’t read it aloud.",
    unreadable: "I can’t read it: {error}",
    thatsAll: "That’s all.",
    textOnScreen: "The text is on the screen.",
    goOn: " … Shall I go on?",
    restOnScreen: "The rest is on the screen.",
    nothingMore: "That’s everything. Say a name or “back”.",
    listStart: "This is the start of the list.",
    last: "That’s the last one.",
    first: "That’s the first one.",
    noFolders: "There are no folders yet.",
    folderList: "Folders: {names}. Which one should I open?",
    noFolder: "There’s no folder “{name}”. Say “what folders do I have”.",
    folderNotFound: "I couldn’t find the folder “{name}”.",
    noPhotos: "There are no photos in “{title}”.",
    photo: { one: "photo", other: "photos" },
    photosFirst: "“{title}” has {count} {photos}. Showing the first one.",
    nothingFound: "I found nothing for “{query}”.",
    found: "Found “{name}”. {rest}",
    whichFolder: "Which folder? Say: “write to the folder Recipes …”.",
    whatToWrite: "What should I write?",
    written: "Wrote “{name}” to “{folder}”.",
    driveNotOpen: "A USB drive is connected but not open yet. Open it?",
    noDrives: "I don’t see any USB drives.",
    aDrive: "A USB drive",
    driveFound: "{name} is connected. Shall I see what’s on it?",
    notOpening: "OK, I won’t open it.",
    yesOrNo: "Open the USB drive? Say “yes” or “no”.",
    opened: "Opened it. {rest}",
    notOpened: "It didn’t open: {error}",
    noMedia: "There are no photos, videos or sounds here.",
    openedWindows: "opened {count} {windows}",
    windowsOnlyApp: "I can only show windows on a computer with the DuoWave app",
    playingRecordings: "playing {count} {recordings}",
    closed: "Closed.",
    noWindow: "There’s no window “{name}”.",
    ok: "OK.",
    kept: "Kept it on the screen.",
    nothingToKeep: "There’s nothing on the screen to keep.",
    paused: "Paused.",
    nothingPlays: "Nothing is playing.",
    resumed: "Resuming.",
    nothingPaused: "Nothing is paused.",
    whatToRead: "What should I read? Say its name.",
    notFound: "I couldn’t find “{query}”.",
    sayFolder: "Say the folder’s name.",
    notUnderstood: "I didn’t get that. Say a name, “next”, “back” or “stop”.",
    cardHint: "Say: “Alice, what’s in the folder Photos”",
    homeFolders: "Home folders.",
    position: "{where} · {at} of {total}",
    back: "Back",
    previous: "Previous",
    next: "Next",
    onward: "Next",
    up: "Up",
    emptyCard: "Empty.",
    note: "Note",
    saved: "Saved.",
    kind_folder: "folder",
    kind_image: "photo",
    kind_text: "text",
    kind_pdf: "pdf",
    kind_doc: "document",
    kind_audio: "sound",
    kind_video: "video",
    kind_other: "file",
  },
  de: {
    folder: { one: "Ordner", other: "Ordner" },
    file: { one: "Datei", other: "Dateien" },
    things: { one: "Eintrag", other: "Einträge" },
    windows: { one: "Fenster", other: "Fenster" },
    recordings: { one: "Aufnahme", other: "Aufnahmen" },
    and: " und ",
    nothing: "nichts",
    empty: "„{title}“ ist leer.",
    onScreenCounts: "In „{title}“: {counts}. Sie sind auf dem Bildschirm.",
    listFirst: "In „{title}“: {counts}: {names}{more}. Was soll ich öffnen?",
    listNext: "Weiter: {names}{more}. Was soll ich öffnen?",
    more: ", und noch {rest}",
    showing: "Ich zeige „{name}“.",
    showingBare: "Ich zeige es auf dem Bildschirm.",
    videoNoScreen: "Videos zeige ich in einem Fenster auf einem Computer mit der DuoWave-App, und hier gibt es keinen.",
    playingOnScreen: "Ich spiele „{name}“ auf dem Bildschirm.",
    playingOnScreenBare: "Ich spiele es auf dem Bildschirm.",
    playing: "Ich spiele „{name}“.",
    playingBare: "Ich spiele.",
    cantRead: "Diese Datei ist auf dem Bildschirm: vorlesen kann ich sie nicht.",
    unreadable: "Lässt sich nicht lesen: {error}",
    thatsAll: "Das ist alles.",
    textOnScreen: "Der Text ist auf dem Bildschirm.",
    goOn: " … Weiter?",
    restOnScreen: "Der Rest ist auf dem Bildschirm.",
    nothingMore: "Mehr gibt es nicht. Sag einen Namen oder „zurück“.",
    listStart: "Das ist der Anfang der Liste.",
    last: "Das ist der letzte.",
    first: "Das ist der erste.",
    noFolders: "Noch gibt es keine Ordner.",
    folderList: "Ordner: {names}. Welchen soll ich öffnen?",
    noFolder: "Den Ordner „{name}“ gibt es nicht. Sag „welche Ordner habe ich“.",
    folderNotFound: "Den Ordner „{name}“ habe ich nicht gefunden.",
    noPhotos: "In „{title}“ sind keine Fotos.",
    photo: { one: "Foto", other: "Fotos" },
    photosFirst: "In „{title}“ sind {count} {photos}. Ich zeige das erste.",
    nothingFound: "Zu „{query}“ habe ich nichts gefunden.",
    found: "Gefunden: „{name}“. {rest}",
    whichFolder: "In welchen Ordner? Sag: „schreib in den Ordner Rezepte …“.",
    whatToWrite: "Was soll ich schreiben?",
    written: "„{name}“ ist in „{folder}“ gespeichert.",
    driveNotOpen: "Ein USB-Stick ist angeschlossen, aber noch nicht geöffnet. Öffnen?",
    noDrives: "Ich sehe keinen USB-Stick.",
    aDrive: "Ein USB-Stick",
    driveFound: "{name} ist angeschlossen. Soll ich nachsehen, was darauf ist?",
    notOpening: "Gut, ich öffne ihn nicht.",
    yesOrNo: "Den USB-Stick öffnen? Sag „ja“ oder „nein“.",
    opened: "Geöffnet. {rest}",
    notOpened: "Ließ sich nicht öffnen: {error}",
    noMedia: "Hier gibt es keine Fotos, Videos oder Töne.",
    openedWindows: "{count} {windows} geöffnet",
    windowsOnlyApp: "Fenster zeige ich nur auf einem Computer mit der DuoWave-App",
    playingRecordings: "ich spiele {count} {recordings}",
    closed: "Geschlossen.",
    noWindow: "Ein Fenster „{name}“ gibt es nicht.",
    ok: "Gut.",
    kept: "Bleibt auf dem Bildschirm.",
    nothingToKeep: "Auf dem Bildschirm ist nichts zum Behalten.",
    paused: "Pause.",
    nothingPlays: "Es läuft nichts.",
    resumed: "Weiter geht’s.",
    nothingPaused: "Nichts ist pausiert.",
    whatToRead: "Was soll ich vorlesen? Sag den Namen.",
    notFound: "„{query}“ habe ich nicht gefunden.",
    sayFolder: "Sag den Namen des Ordners.",
    notUnderstood: "Nicht verstanden. Sag einen Namen, „weiter“, „zurück“ oder „stopp“.",
    cardHint: "Sag: „Alice, was ist im Ordner Fotos“",
    homeFolders: "Ordner zu Hause.",
    position: "{where} · {at} von {total}",
    back: "Zurück",
    previous: "Vorherige",
    next: "Nächste",
    onward: "Weiter",
    up: "Nach oben",
    emptyCard: "Leer.",
    note: "Notiz",
    saved: "Gespeichert.",
    kind_folder: "Ordner",
    kind_image: "Foto",
    kind_text: "Text",
    kind_pdf: "pdf",
    kind_doc: "Dokument",
    kind_audio: "Ton",
    kind_video: "Video",
    kind_other: "Datei",
  },
  es: {
    folder: { one: "carpeta", other: "carpetas" },
    file: { one: "archivo", other: "archivos" },
    things: { one: "elemento", other: "elementos" },
    windows: { one: "ventana", other: "ventanas" },
    recordings: { one: "grabación", other: "grabaciones" },
    and: " y ",
    nothing: "nada",
    empty: "«{title}» está vacía.",
    onScreenCounts: "En «{title}» hay {counts}. Están en la pantalla.",
    listFirst: "En «{title}» hay {counts}: {names}{more}. ¿Qué abro?",
    listNext: "Siguen: {names}{more}. ¿Qué abro?",
    more: ", y {rest} más",
    showing: "Muestro «{name}».",
    showingBare: "Lo muestro en la pantalla.",
    videoNoScreen: "Los vídeos los muestro en una ventana de un ordenador con la app DuoWave, y aquí no hay ninguno.",
    playingOnScreen: "Pongo «{name}» en la pantalla.",
    playingOnScreenBare: "Lo pongo en la pantalla.",
    playing: "Pongo «{name}».",
    playingBare: "Lo pongo.",
    cantRead: "Este archivo está en la pantalla: no puedo leerlo en voz alta.",
    unreadable: "No se puede leer: {error}",
    thatsAll: "Eso es todo.",
    textOnScreen: "El texto está en la pantalla.",
    goOn: " … ¿Sigo?",
    restOnScreen: "El resto está en la pantalla.",
    nothingMore: "No hay nada más. Di un nombre o «atrás».",
    listStart: "Este es el principio de la lista.",
    last: "Es la última.",
    first: "Es la primera.",
    noFolders: "Todavía no hay carpetas.",
    folderList: "Carpetas: {names}. ¿Cuál abro?",
    noFolder: "No hay ninguna carpeta «{name}». Di «qué carpetas tengo».",
    folderNotFound: "No encontré la carpeta «{name}».",
    noPhotos: "No hay fotos en «{title}».",
    photo: { one: "foto", other: "fotos" },
    photosFirst: "En «{title}» hay {count} {photos}. Muestro la primera.",
    nothingFound: "No encontré nada sobre «{query}».",
    found: "Encontré «{name}». {rest}",
    whichFolder: "¿En qué carpeta? Di: «escribe en la carpeta Recetas …».",
    whatToWrite: "¿Qué escribo?",
    written: "Guardé «{name}» en «{folder}».",
    driveNotOpen: "Hay un USB conectado, pero aún no está abierto. ¿Lo abro?",
    noDrives: "No veo ningún USB.",
    aDrive: "Un USB",
    driveFound: "{name} está conectado. ¿Miro qué tiene?",
    notOpening: "Vale, no lo abro.",
    yesOrNo: "¿Abro el USB? Di «sí» o «no».",
    opened: "Abierto. {rest}",
    notOpened: "No se abrió: {error}",
    noMedia: "Aquí no hay fotos, vídeos ni sonidos.",
    openedWindows: "abrí {count} {windows}",
    windowsOnlyApp: "solo muestro ventanas en un ordenador con la app DuoWave",
    playingRecordings: "pongo {count} {recordings}",
    closed: "Cerrado.",
    noWindow: "No hay ninguna ventana «{name}».",
    ok: "Vale.",
    kept: "Lo dejo en la pantalla.",
    nothingToKeep: "No hay nada en la pantalla que dejar.",
    paused: "Pausa.",
    nothingPlays: "No suena nada.",
    resumed: "Sigo.",
    nothingPaused: "Nada está en pausa.",
    whatToRead: "¿Qué leo? Di el nombre.",
    notFound: "No encontré «{query}».",
    sayFolder: "Di el nombre de la carpeta.",
    notUnderstood: "No entendí. Di un nombre, «siguiente», «atrás» o «basta».",
    cardHint: "Di: «Alice, qué hay en la carpeta Fotos»",
    homeFolders: "Carpetas de casa.",
    position: "{where} · {at} de {total}",
    back: "Atrás",
    previous: "Anterior",
    next: "Siguiente",
    onward: "Más",
    up: "Subir",
    emptyCard: "Vacío.",
    note: "Nota",
    saved: "Guardado.",
    kind_folder: "carpeta",
    kind_image: "foto",
    kind_text: "texto",
    kind_pdf: "pdf",
    kind_doc: "documento",
    kind_audio: "sonido",
    kind_video: "vídeo",
    kind_other: "archivo",
  },
  fr: {
    folder: { one: "dossier", other: "dossiers" },
    file: { one: "fichier", other: "fichiers" },
    things: { one: "élément", other: "éléments" },
    windows: { one: "fenêtre", other: "fenêtres" },
    recordings: { one: "enregistrement", other: "enregistrements" },
    and: " et ",
    nothing: "rien",
    empty: "« {title} » est vide.",
    onScreenCounts: "Dans « {title} » : {counts}. Ils sont à l’écran.",
    listFirst: "Dans « {title} » : {counts} : {names}{more}. Qu’est-ce que j’ouvre ?",
    listNext: "Ensuite : {names}{more}. Qu’est-ce que j’ouvre ?",
    more: ", et encore {rest}",
    showing: "J’affiche « {name} ».",
    showingBare: "Je l’affiche à l’écran.",
    videoNoScreen: "J’affiche les vidéos dans une fenêtre sur un ordinateur avec l’app DuoWave, et il n’y en a pas ici.",
    playingOnScreen: "Je lance « {name} » à l’écran.",
    playingOnScreenBare: "Je le lance à l’écran.",
    playing: "Je lance « {name} ».",
    playingBare: "Je lance.",
    cantRead: "Ce fichier est à l’écran : je ne peux pas le lire à voix haute.",
    unreadable: "Illisible : {error}",
    thatsAll: "C’est tout.",
    textOnScreen: "Le texte est à l’écran.",
    goOn: " … Je continue ?",
    restOnScreen: "La suite est à l’écran.",
    nothingMore: "Il n’y a rien d’autre. Dis un nom ou « retour ».",
    listStart: "C’est le début de la liste.",
    last: "C’est le dernier.",
    first: "C’est le premier.",
    noFolders: "Il n’y a pas encore de dossiers.",
    folderList: "Dossiers : {names}. Lequel j’ouvre ?",
    noFolder: "Il n’y a pas de dossier « {name} ». Dis « quels dossiers j’ai ».",
    folderNotFound: "Je n’ai pas trouvé le dossier « {name} ».",
    noPhotos: "Il n’y a pas de photos dans « {title} ».",
    photo: { one: "photo", other: "photos" },
    photosFirst: "Dans « {title} », il y a {count} {photos}. J’affiche la première.",
    nothingFound: "Je n’ai rien trouvé pour « {query} ».",
    found: "J’ai trouvé « {name} ». {rest}",
    whichFolder: "Dans quel dossier ? Dis : « écris dans le dossier Recettes … ».",
    whatToWrite: "Qu’est-ce que j’écris ?",
    written: "J’ai enregistré « {name} » dans « {folder} ».",
    driveNotOpen: "Une clé USB est branchée, mais pas encore ouverte. Je l’ouvre ?",
    noDrives: "Je ne vois aucune clé USB.",
    aDrive: "Une clé USB",
    driveFound: "{name} est branchée. Je regarde ce qu’il y a dessus ?",
    notOpening: "D’accord, je ne l’ouvre pas.",
    yesOrNo: "J’ouvre la clé USB ? Dis « oui » ou « non ».",
    opened: "C’est ouvert. {rest}",
    notOpened: "Ça ne s’est pas ouvert : {error}",
    noMedia: "Il n’y a ni photos, ni vidéos, ni sons ici.",
    openedWindows: "j’ai ouvert {count} {windows}",
    windowsOnlyApp: "je n’affiche des fenêtres que sur un ordinateur avec l’app DuoWave",
    playingRecordings: "je lance {count} {recordings}",
    closed: "Fermé.",
    noWindow: "Il n’y a pas de fenêtre « {name} ».",
    ok: "D’accord.",
    kept: "Je le garde à l’écran.",
    nothingToKeep: "Il n’y a rien à garder à l’écran.",
    paused: "Pause.",
    nothingPlays: "Rien ne joue.",
    resumed: "Je reprends.",
    nothingPaused: "Rien n’est en pause.",
    whatToRead: "Qu’est-ce que je lis ? Dis le nom.",
    notFound: "Je n’ai pas trouvé « {query} ».",
    sayFolder: "Dis le nom du dossier.",
    notUnderstood: "Je n’ai pas compris. Dis un nom, « suivant », « retour » ou « stop ».",
    cardHint: "Dis : « Alice, qu’y a-t-il dans le dossier Photos »",
    homeFolders: "Dossiers de la maison.",
    position: "{where} · {at} sur {total}",
    back: "Retour",
    previous: "Précédent",
    next: "Suivant",
    onward: "Suite",
    up: "Monter",
    emptyCard: "Vide.",
    note: "Note",
    saved: "Enregistré.",
    kind_folder: "dossier",
    kind_image: "photo",
    kind_text: "texte",
    kind_pdf: "pdf",
    kind_doc: "document",
    kind_audio: "son",
    kind_video: "vidéo",
    kind_other: "fichier",
  },
  pt: {
    folder: { one: "pasta", other: "pastas" },
    file: { one: "arquivo", other: "arquivos" },
    things: { one: "item", other: "itens" },
    windows: { one: "janela", other: "janelas" },
    recordings: { one: "gravação", other: "gravações" },
    and: " e ",
    nothing: "nada",
    empty: "«{title}» está vazia.",
    onScreenCounts: "Em «{title}» há {counts}. Estão na tela.",
    listFirst: "Em «{title}» há {counts}: {names}{more}. O que abro?",
    listNext: "A seguir: {names}{more}. O que abro?",
    more: ", e mais {rest}",
    showing: "Mostrando «{name}».",
    showingBare: "Mostrando na tela.",
    videoNoScreen: "Mostro vídeos numa janela de um computador com o app DuoWave, e aqui não há nenhum.",
    playingOnScreen: "Tocando «{name}» na tela.",
    playingOnScreenBare: "Tocando na tela.",
    playing: "Tocando «{name}».",
    playingBare: "Tocando.",
    cantRead: "Este arquivo está na tela: não consigo lê-lo em voz alta.",
    unreadable: "Não dá para ler: {error}",
    thatsAll: "É tudo.",
    textOnScreen: "O texto está na tela.",
    goOn: " … Continuo?",
    restOnScreen: "O resto está na tela.",
    nothingMore: "Não há mais nada. Diga um nome ou «voltar».",
    listStart: "Este é o começo da lista.",
    last: "É a última.",
    first: "É a primeira.",
    noFolders: "Ainda não há pastas.",
    folderList: "Pastas: {names}. Qual abro?",
    noFolder: "Não há pasta «{name}». Diga «que pastas eu tenho».",
    folderNotFound: "Não encontrei a pasta «{name}».",
    noPhotos: "Não há fotos em «{title}».",
    photo: { one: "foto", other: "fotos" },
    photosFirst: "Em «{title}» há {count} {photos}. Mostrando a primeira.",
    nothingFound: "Não encontrei nada sobre «{query}».",
    found: "Encontrei «{name}». {rest}",
    whichFolder: "Em que pasta? Diga: «escreve na pasta Receitas …».",
    whatToWrite: "O que escrevo?",
    written: "Salvei «{name}» em «{folder}».",
    driveNotOpen: "Um pen drive está conectado, mas ainda não foi aberto. Abro?",
    noDrives: "Não vejo nenhum pen drive.",
    aDrive: "Um pen drive",
    driveFound: "{name} está conectado. Vejo o que tem nele?",
    notOpening: "Tudo bem, não abro.",
    yesOrNo: "Abro o pen drive? Diga «sim» ou «não».",
    opened: "Abri. {rest}",
    notOpened: "Não abriu: {error}",
    noMedia: "Aqui não há fotos, vídeos nem sons.",
    openedWindows: "abri {count} {windows}",
    windowsOnlyApp: "só mostro janelas num computador com o app DuoWave",
    playingRecordings: "tocando {count} {recordings}",
    closed: "Fechei.",
    noWindow: "Não há janela «{name}».",
    ok: "Tudo bem.",
    kept: "Deixei na tela.",
    nothingToKeep: "Não há nada na tela para deixar.",
    paused: "Pausa.",
    nothingPlays: "Nada está tocando.",
    resumed: "Continuando.",
    nothingPaused: "Nada está em pausa.",
    whatToRead: "O que leio? Diga o nome.",
    notFound: "Não encontrei «{query}».",
    sayFolder: "Diga o nome da pasta.",
    notUnderstood: "Não entendi. Diga um nome, «próximo», «voltar» ou «chega».",
    cardHint: "Diga: «Alice, o que tem na pasta Fotos»",
    homeFolders: "Pastas da casa.",
    position: "{where} · {at} de {total}",
    back: "Voltar",
    previous: "Anterior",
    next: "Próxima",
    onward: "Mais",
    up: "Subir",
    emptyCard: "Vazio.",
    note: "Nota",
    saved: "Salvo.",
    kind_folder: "pasta",
    kind_image: "foto",
    kind_text: "texto",
    kind_pdf: "pdf",
    kind_doc: "documento",
    kind_audio: "som",
    kind_video: "vídeo",
    kind_other: "arquivo",
  },
  uk: {
    folder: { one: "папка", few: "папки", many: "папок" },
    file: { one: "файл", few: "файли", many: "файлів" },
    things: { one: "річ", few: "речі", many: "речей" },
    windows: { one: "вікно", few: "вікна", many: "вікон" },
    recordings: { one: "запис", few: "записи", many: "записів" },
    and: " і ",
    nothing: "нічого",
    empty: "У «{title}» порожньо.",
    onScreenCounts: "У «{title}» {counts}. Вони на екрані.",
    listFirst: "У «{title}» {counts}: {names}{more}. Що відкрити?",
    listNext: "Далі: {names}{more}. Що відкрити?",
    more: ", і ще {rest}",
    showing: "Показую «{name}».",
    showingBare: "Показую на екрані.",
    videoNoScreen: "Відео показую вікном на комп’ютері із застосунком DuoWave, а його тут немає.",
    playingOnScreen: "Вмикаю «{name}» на екрані.",
    playingOnScreenBare: "Вмикаю на екрані.",
    playing: "Вмикаю «{name}».",
    playingBare: "Вмикаю.",
    cantRead: "Цей файл на екрані: прочитати його вголос я не можу.",
    unreadable: "Не читається: {error}",
    thatsAll: "Це все.",
    textOnScreen: "Текст на екрані.",
    goOn: " … Далі?",
    restOnScreen: "Решта на екрані.",
    nothingMore: "Більше нічого. Скажіть назву або «назад».",
    listStart: "Це початок списку.",
    last: "Це остання.",
    first: "Це перша.",
    noFolders: "Папок поки немає.",
    folderList: "Папки: {names}. Яку відкрити?",
    noFolder: "Папки «{name}» немає. Скажіть «які в мене папки».",
    folderNotFound: "Папки «{name}» не знайшла.",
    noPhotos: "У «{title}» немає фотографій.",
    photo: "фото",
    photosFirst: "У «{title}» {count} {photos}. Показую перше.",
    nothingFound: "Нічого не знайшла за «{query}».",
    found: "Знайшла «{name}». {rest}",
    whichFolder: "У яку папку? Скажіть: «запиши в папку Рецепти …».",
    whatToWrite: "Що записати?",
    written: "Записала «{name}» у «{folder}».",
    driveNotOpen: "Флешку підключено, але ще не відкрито. Відкрити?",
    noDrives: "Флешок не бачу.",
    aDrive: "Флешка",
    driveFound: "Підключено: {name}. Подивитися, що на ній?",
    notOpening: "Добре, не відкриваю.",
    yesOrNo: "Відкрити флешку? Скажіть «так» або «ні».",
    opened: "Відкрила. {rest}",
    notOpened: "Не відкрилася: {error}",
    noMedia: "Тут немає фото, відео і звуку.",
    openedWindows: "відкрила {count} {windows}",
    windowsOnlyApp: "вікнами показую лише на комп’ютері із застосунком DuoWave",
    playingRecordings: "вмикаю {count} {recordings}",
    closed: "Закрила.",
    noWindow: "Вікна «{name}» немає.",
    ok: "Добре.",
    kept: "Залишила на екрані.",
    nothingToKeep: "На екрані нічого залишати.",
    paused: "Пауза.",
    nothingPlays: "Нічого не грає.",
    resumed: "Продовжую.",
    nothingPaused: "Нічого не на паузі.",
    whatToRead: "Що прочитати? Скажіть назву.",
    notFound: "Не знайшла «{query}».",
    sayFolder: "Скажіть назву папки.",
    notUnderstood: "Не зрозуміла. Скажіть назву, «далі», «назад» або «досить».",
    cardHint: "Скажіть: «Аліса, що в папці Фото»",
    homeFolders: "Папки дому.",
    position: "{where} · {at} з {total}",
    back: "Назад",
    previous: "Попередня",
    next: "Наступна",
    onward: "Далі",
    up: "Нагору",
    emptyCard: "Порожньо.",
    note: "Нотатка",
    saved: "Записано.",
    kind_folder: "папка",
    kind_image: "фото",
    kind_text: "текст",
    kind_pdf: "pdf",
    kind_doc: "документ",
    kind_audio: "звук",
    kind_video: "відео",
    kind_other: "файл",
  },
  tr: {
    folder: { one: "klasör", other: "klasör" },
    file: { one: "dosya", other: "dosya" },
    things: { one: "öğe", other: "öğe" },
    windows: { one: "pencere", other: "pencere" },
    recordings: { one: "kayıt", other: "kayıt" },
    and: " ve ",
    nothing: "hiçbir şey",
    empty: "“{title}” boş.",
    onScreenCounts: "“{title}” içinde {counts} var. Ekrandalar.",
    listFirst: "“{title}” içinde {counts} var: {names}{more}. Hangisini açayım?",
    listNext: "Sonra: {names}{more}. Hangisini açayım?",
    more: " ve {rest} tane daha",
    showing: "“{name}” gösteriliyor.",
    showingBare: "Ekranda gösteriyorum.",
    videoNoScreen: "Videoları DuoWave uygulaması olan bir bilgisayarda pencerede gösteririm, burada öyle bir bilgisayar yok.",
    playingOnScreen: "“{name}” ekranda oynatılıyor.",
    playingOnScreenBare: "Ekranda oynatıyorum.",
    playing: "“{name}” oynatılıyor.",
    playingBare: "Oynatıyorum.",
    cantRead: "Bu dosya ekranda: yüksek sesle okuyamam.",
    unreadable: "Okunamıyor: {error}",
    thatsAll: "Hepsi bu.",
    textOnScreen: "Metin ekranda.",
    goOn: " … Devam edeyim mi?",
    restOnScreen: "Gerisi ekranda.",
    nothingMore: "Başka bir şey yok. Bir ad ya da “geri” de.",
    listStart: "Listenin başı burası.",
    last: "Bu sonuncusu.",
    first: "Bu ilki.",
    noFolders: "Henüz klasör yok.",
    folderList: "Klasörler: {names}. Hangisini açayım?",
    noFolder: "“{name}” adında bir klasör yok. “Hangi klasörlerim var” de.",
    folderNotFound: "“{name}” klasörünü bulamadım.",
    noPhotos: "“{title}” içinde fotoğraf yok.",
    photo: { one: "fotoğraf", other: "fotoğraf" },
    photosFirst: "“{title}” içinde {count} {photos} var. İlkini gösteriyorum.",
    nothingFound: "“{query}” için hiçbir şey bulamadım.",
    found: "“{name}” bulundu. {rest}",
    whichFolder: "Hangi klasöre? “Tarifler klasörüne yaz …” de.",
    whatToWrite: "Ne yazayım?",
    written: "“{name}”, “{folder}” klasörüne yazıldı.",
    driveNotOpen: "Bir USB bellek takılı ama henüz açılmadı. Açayım mı?",
    noDrives: "USB bellek görmüyorum.",
    aDrive: "Bir USB bellek",
    driveFound: "{name} takılı. Üzerinde ne olduğuna bakayım mı?",
    notOpening: "Tamam, açmıyorum.",
    yesOrNo: "USB belleği açayım mı? “Evet” ya da “hayır” de.",
    opened: "Açtım. {rest}",
    notOpened: "Açılmadı: {error}",
    noMedia: "Burada fotoğraf, video ya da ses yok.",
    openedWindows: "{count} {windows} açtım",
    windowsOnlyApp: "pencereleri yalnızca DuoWave uygulaması olan bir bilgisayarda gösteririm",
    playingRecordings: "{count} {recordings} oynatıyorum",
    closed: "Kapattım.",
    noWindow: "“{name}” penceresi yok.",
    ok: "Tamam.",
    kept: "Ekranda bıraktım.",
    nothingToKeep: "Ekranda bırakılacak bir şey yok.",
    paused: "Duraklatıldı.",
    nothingPlays: "Hiçbir şey çalmıyor.",
    resumed: "Devam ediyorum.",
    nothingPaused: "Duraklatılmış bir şey yok.",
    whatToRead: "Neyi okuyayım? Adını söyle.",
    notFound: "“{query}” bulunamadı.",
    sayFolder: "Klasörün adını söyle.",
    notUnderstood: "Anlamadım. Bir ad, “sonraki”, “geri” ya da “dur” de.",
    cardHint: "De ki: “Alice, Fotoğraflar klasöründe ne var”",
    homeFolders: "Evin klasörleri.",
    position: "{where} · {at} / {total}",
    back: "Geri",
    previous: "Önceki",
    next: "Sonraki",
    onward: "Devam",
    up: "Yukarı",
    emptyCard: "Boş.",
    note: "Not",
    saved: "Kaydedildi.",
    kind_folder: "klasör",
    kind_image: "fotoğraf",
    kind_text: "metin",
    kind_pdf: "pdf",
    kind_doc: "belge",
    kind_audio: "ses",
    kind_video: "video",
    kind_other: "dosya",
  },
  bn: {
    folder: { one: "ফোল্ডার", other: "ফোল্ডার" },
    file: { one: "ফাইল", other: "ফাইল" },
    things: { one: "জিনিস", other: "জিনিস" },
    windows: { one: "জানালা", other: "জানালা" },
    recordings: { one: "রেকর্ডিং", other: "রেকর্ডিং" },
    and: " আর ",
    nothing: "কিছু নেই",
    empty: "“{title}” খালি।",
    onScreenCounts: "“{title}”-এ {counts}। সেগুলো পর্দায় আছে।",
    listFirst: "“{title}”-এ {counts}: {names}{more}। কোনটা খুলব?",
    listNext: "এরপর: {names}{more}। কোনটা খুলব?",
    more: ", আরও {rest}টি",
    showing: "“{name}” দেখাচ্ছি।",
    showingBare: "পর্দায় দেখাচ্ছি।",
    videoNoScreen: "ভিডিও দেখাই DuoWave অ্যাপসহ কম্পিউটারের জানালায়, আর এখানে তেমন কিছু নেই।",
    playingOnScreen: "পর্দায় “{name}” চালাচ্ছি।",
    playingOnScreenBare: "পর্দায় চালাচ্ছি।",
    playing: "“{name}” চালাচ্ছি।",
    playingBare: "চালাচ্ছি।",
    cantRead: "এই ফাইলটা পর্দায় আছে: জোরে পড়ে শোনাতে পারব না।",
    unreadable: "পড়া যাচ্ছে না: {error}",
    thatsAll: "এটুকুই।",
    textOnScreen: "লেখাটা পর্দায় আছে।",
    goOn: " … আরও পড়ব?",
    restOnScreen: "বাকিটা পর্দায় আছে।",
    nothingMore: "আর কিছু নেই। একটা নাম বা “পিছনে” বলুন।",
    listStart: "এটা তালিকার শুরু।",
    last: "এটাই শেষটা।",
    first: "এটাই প্রথমটা।",
    noFolders: "এখনো কোনো ফোল্ডার নেই।",
    folderList: "ফোল্ডার: {names}। কোনটা খুলব?",
    noFolder: "“{name}” নামে কোনো ফোল্ডার নেই। বলুন “আমার কী কী ফোল্ডার আছে”।",
    folderNotFound: "“{name}” ফোল্ডারটা খুঁজে পাইনি।",
    noPhotos: "“{title}”-এ কোনো ছবি নেই।",
    photo: { one: "ছবি", other: "ছবি" },
    photosFirst: "“{title}”-এ {count}টি {photos} আছে। প্রথমটা দেখাচ্ছি।",
    nothingFound: "“{query}” দিয়ে কিছু পাইনি।",
    found: "“{name}” পেয়েছি। {rest}",
    whichFolder: "কোন ফোল্ডারে? বলুন: “রেসিপি ফোল্ডারে লেখো …”।",
    whatToWrite: "কী লিখব?",
    written: "“{name}” লিখে রেখেছি “{folder}”-এ।",
    driveNotOpen: "একটা পেনড্রাইভ লাগানো আছে, কিন্তু এখনো খোলা হয়নি। খুলব?",
    noDrives: "কোনো পেনড্রাইভ দেখছি না।",
    aDrive: "একটা পেনড্রাইভ",
    driveFound: "{name} লাগানো আছে। ওতে কী আছে দেখব?",
    notOpening: "ঠিক আছে, খুলছি না।",
    yesOrNo: "পেনড্রাইভ খুলব? “হ্যাঁ” বা “না” বলুন।",
    opened: "খুলেছি। {rest}",
    notOpened: "খোলা গেল না: {error}",
    noMedia: "এখানে কোনো ছবি, ভিডিও বা শব্দ নেই।",
    openedWindows: "{count}টি {windows} খুলেছি",
    windowsOnlyApp: "জানালা দেখাই শুধু DuoWave অ্যাপসহ কম্পিউটারে",
    playingRecordings: "{count}টি {recordings} চালাচ্ছি",
    closed: "বন্ধ করেছি।",
    noWindow: "“{name}” নামে কোনো জানালা নেই।",
    ok: "ঠিক আছে।",
    kept: "পর্দায় রেখে দিয়েছি।",
    nothingToKeep: "পর্দায় রাখার মতো কিছু নেই।",
    paused: "বিরতি।",
    nothingPlays: "কিছুই চলছে না।",
    resumed: "আবার চালাচ্ছি।",
    nothingPaused: "কিছুই বিরতিতে নেই।",
    whatToRead: "কী পড়ব? নামটা বলুন।",
    notFound: "“{query}” পাইনি।",
    sayFolder: "ফোল্ডারের নাম বলুন।",
    notUnderstood: "বুঝিনি। একটা নাম, “পরেরটা”, “পিছনে” বা “থামো” বলুন।",
    cardHint: "বলুন: “Alice, ছবি ফোল্ডারে কী আছে”",
    homeFolders: "বাড়ির ফোল্ডার।",
    position: "{where} · {total}টির মধ্যে {at}",
    back: "পিছনে",
    previous: "আগেরটা",
    next: "পরেরটা",
    onward: "আরও",
    up: "উপরে",
    emptyCard: "খালি।",
    note: "নোট",
    saved: "লেখা হয়েছে।",
    kind_folder: "ফোল্ডার",
    kind_image: "ছবি",
    kind_text: "লেখা",
    kind_pdf: "pdf",
    kind_doc: "ডকুমেন্ট",
    kind_audio: "শব্দ",
    kind_video: "ভিডিও",
    kind_other: "ফাইল",
  },
  hi: {
    folder: { one: "फ़ोल्डर", other: "फ़ोल्डर" },
    file: { one: "फ़ाइल", other: "फ़ाइलें" },
    things: { one: "चीज़", other: "चीज़ें" },
    windows: { one: "खिड़की", other: "खिड़कियाँ" },
    recordings: { one: "रिकॉर्डिंग", other: "रिकॉर्डिंग" },
    and: " और ",
    nothing: "कुछ नहीं",
    empty: "“{title}” खाली है।",
    onScreenCounts: "“{title}” में {counts} हैं। वे स्क्रीन पर हैं।",
    listFirst: "“{title}” में {counts} हैं: {names}{more}। क्या खोलूँ?",
    listNext: "आगे: {names}{more}। क्या खोलूँ?",
    more: ", और {rest} और",
    showing: "“{name}” दिखा रही हूँ।",
    showingBare: "स्क्रीन पर दिखा रही हूँ।",
    videoNoScreen: "वीडियो मैं DuoWave ऐप वाले कंप्यूटर की खिड़की में दिखाती हूँ, और यहाँ ऐसा कोई नहीं है।",
    playingOnScreen: "स्क्रीन पर “{name}” चला रही हूँ।",
    playingOnScreenBare: "स्क्रीन पर चला रही हूँ।",
    playing: "“{name}” चला रही हूँ।",
    playingBare: "चला रही हूँ।",
    cantRead: "यह फ़ाइल स्क्रीन पर है: इसे ज़ोर से नहीं पढ़ सकती।",
    unreadable: "पढ़ी नहीं जा रही: {error}",
    thatsAll: "बस इतना ही।",
    textOnScreen: "पाठ स्क्रीन पर है।",
    goOn: " … आगे पढ़ूँ?",
    restOnScreen: "बाकी स्क्रीन पर है।",
    nothingMore: "और कुछ नहीं है। कोई नाम या “वापस” कहिए।",
    listStart: "यह सूची की शुरुआत है।",
    last: "यह आख़िरी है।",
    first: "यह पहला है।",
    noFolders: "अभी कोई फ़ोल्डर नहीं है।",
    folderList: "फ़ोल्डर: {names}। कौन-सा खोलूँ?",
    noFolder: "“{name}” नाम का कोई फ़ोल्डर नहीं है। कहिए “मेरे कौन से फ़ोल्डर हैं”।",
    folderNotFound: "“{name}” फ़ोल्डर नहीं मिला।",
    noPhotos: "“{title}” में कोई फ़ोटो नहीं है।",
    photo: { one: "फ़ोटो", other: "फ़ोटो" },
    photosFirst: "“{title}” में {count} {photos} हैं। पहली दिखा रही हूँ।",
    nothingFound: "“{query}” पर कुछ नहीं मिला।",
    found: "“{name}” मिल गई। {rest}",
    whichFolder: "किस फ़ोल्डर में? कहिए: “रेसिपी फ़ोल्डर में लिखो …”।",
    whatToWrite: "क्या लिखूँ?",
    written: "“{name}” को “{folder}” में लिख दिया।",
    driveNotOpen: "एक पेन ड्राइव लगी है, पर अभी खुली नहीं है। खोलूँ?",
    noDrives: "कोई पेन ड्राइव नहीं दिख रही।",
    aDrive: "एक पेन ड्राइव",
    driveFound: "{name} लगी है। देखूँ उसमें क्या है?",
    notOpening: "ठीक है, नहीं खोल रही।",
    yesOrNo: "पेन ड्राइव खोलूँ? “हाँ” या “नहीं” कहिए।",
    opened: "खोल दी। {rest}",
    notOpened: "नहीं खुली: {error}",
    noMedia: "यहाँ कोई फ़ोटो, वीडियो या आवाज़ नहीं है।",
    openedWindows: "{count} {windows} खोलीं",
    windowsOnlyApp: "खिड़कियाँ सिर्फ़ DuoWave ऐप वाले कंप्यूटर पर दिखाती हूँ",
    playingRecordings: "{count} {recordings} चला रही हूँ",
    closed: "बंद कर दिया।",
    noWindow: "“{name}” नाम की कोई खिड़की नहीं है।",
    ok: "ठीक है।",
    kept: "स्क्रीन पर रहने दिया।",
    nothingToKeep: "स्क्रीन पर रखने को कुछ नहीं है।",
    paused: "रोक दिया।",
    nothingPlays: "कुछ नहीं चल रहा।",
    resumed: "फिर से चला रही हूँ।",
    nothingPaused: "कुछ भी रुका हुआ नहीं है।",
    whatToRead: "क्या पढ़ूँ? नाम बताइए।",
    notFound: "“{query}” नहीं मिला।",
    sayFolder: "फ़ोल्डर का नाम बताइए।",
    notUnderstood: "समझ नहीं आया। कोई नाम, “अगला”, “वापस” या “बस” कहिए।",
    cardHint: "कहिए: “Alice, फ़ोटो फ़ोल्डर में क्या है”",
    homeFolders: "घर के फ़ोल्डर।",
    position: "{where} · {total} में से {at}",
    back: "वापस",
    previous: "पिछला",
    next: "अगला",
    onward: "आगे",
    up: "ऊपर",
    emptyCard: "खाली।",
    note: "नोट",
    saved: "लिख दिया।",
    kind_folder: "फ़ोल्डर",
    kind_image: "फ़ोटो",
    kind_text: "पाठ",
    kind_pdf: "pdf",
    kind_doc: "दस्तावेज़",
    kind_audio: "आवाज़",
    kind_video: "वीडियो",
    kind_other: "फ़ाइल",
  },
  id: {
    folder: { other: "folder" },
    file: { other: "file" },
    things: { other: "item" },
    windows: { other: "jendela" },
    recordings: { other: "rekaman" },
    and: " dan ",
    nothing: "tidak ada apa-apa",
    empty: "“{title}” kosong.",
    onScreenCounts: "Di “{title}” ada {counts}. Semuanya ada di layar.",
    listFirst: "Di “{title}” ada {counts}: {names}{more}. Mana yang dibuka?",
    listNext: "Berikutnya: {names}{more}. Mana yang dibuka?",
    more: ", dan {rest} lagi",
    showing: "Menampilkan “{name}”.",
    showingBare: "Menampilkan di layar.",
    videoNoScreen: "Video kutampilkan di jendela komputer yang punya aplikasi DuoWave, dan di sini tidak ada.",
    playingOnScreen: "Memutar “{name}” di layar.",
    playingOnScreenBare: "Memutar di layar.",
    playing: "Memutar “{name}”.",
    playingBare: "Memutar.",
    cantRead: "File ini ada di layar: aku tidak bisa membacakannya.",
    unreadable: "Tidak bisa dibaca: {error}",
    thatsAll: "Sudah semua.",
    textOnScreen: "Teksnya ada di layar.",
    goOn: " … Lanjut?",
    restOnScreen: "Sisanya ada di layar.",
    nothingMore: "Tidak ada lagi. Sebutkan nama atau “kembali”.",
    listStart: "Ini awal daftar.",
    last: "Ini yang terakhir.",
    first: "Ini yang pertama.",
    noFolders: "Belum ada folder.",
    folderList: "Folder: {names}. Yang mana dibuka?",
    noFolder: "Tidak ada folder “{name}”. Bilang “folder apa saja yang aku punya”.",
    folderNotFound: "Folder “{name}” tidak ketemu.",
    noPhotos: "Tidak ada foto di “{title}”.",
    photo: { other: "foto" },
    photosFirst: "Di “{title}” ada {count} {photos}. Menampilkan yang pertama.",
    nothingFound: "Tidak ketemu apa pun untuk “{query}”.",
    found: "Ketemu “{name}”. {rest}",
    whichFolder: "Ke folder mana? Bilang: “tulis ke folder Resep …”.",
    whatToWrite: "Apa yang ditulis?",
    written: "“{name}” sudah ditulis ke “{folder}”.",
    driveNotOpen: "Ada flashdisk terpasang, tapi belum dibuka. Buka?",
    noDrives: "Aku tidak melihat flashdisk.",
    aDrive: "Sebuah flashdisk",
    driveFound: "{name} terpasang. Lihat isinya?",
    notOpening: "Oke, tidak kubuka.",
    yesOrNo: "Buka flashdisk? Bilang “ya” atau “tidak”.",
    opened: "Sudah dibuka. {rest}",
    notOpened: "Tidak bisa dibuka: {error}",
    noMedia: "Di sini tidak ada foto, video, atau suara.",
    openedWindows: "membuka {count} {windows}",
    windowsOnlyApp: "jendela hanya kutampilkan di komputer yang punya aplikasi DuoWave",
    playingRecordings: "memutar {count} {recordings}",
    closed: "Sudah ditutup.",
    noWindow: "Tidak ada jendela “{name}”.",
    ok: "Oke.",
    kept: "Tetap di layar.",
    nothingToKeep: "Tidak ada yang bisa dibiarkan di layar.",
    paused: "Dijeda.",
    nothingPlays: "Tidak ada yang diputar.",
    resumed: "Melanjutkan.",
    nothingPaused: "Tidak ada yang dijeda.",
    whatToRead: "Apa yang dibacakan? Sebutkan namanya.",
    notFound: "“{query}” tidak ketemu.",
    sayFolder: "Sebutkan nama foldernya.",
    notUnderstood: "Aku tidak paham. Sebutkan nama, “berikutnya”, “kembali”, atau “berhenti”.",
    cardHint: "Bilang: “Alice, apa isi folder Foto”",
    homeFolders: "Folder rumah.",
    position: "{where} · {at} dari {total}",
    back: "Kembali",
    previous: "Sebelumnya",
    next: "Berikutnya",
    onward: "Lanjut",
    up: "Ke atas",
    emptyCard: "Kosong.",
    note: "Catatan",
    saved: "Tersimpan.",
    kind_folder: "folder",
    kind_image: "foto",
    kind_text: "teks",
    kind_pdf: "pdf",
    kind_doc: "dokumen",
    kind_audio: "suara",
    kind_video: "video",
    kind_other: "file",
  },
  tl: {
    folder: { one: "folder", other: "folder" },
    file: { one: "file", other: "file" },
    things: { one: "item", other: "item" },
    windows: { one: "window", other: "window" },
    recordings: { one: "recording", other: "recording" },
    and: " at ",
    nothing: "wala",
    empty: "Walang laman ang “{title}”.",
    onScreenCounts: "Sa “{title}” ay may {counts}. Nasa screen sila.",
    listFirst: "Sa “{title}” ay may {counts}: {names}{more}. Alin ang bubuksan ko?",
    listNext: "Susunod: {names}{more}. Alin ang bubuksan ko?",
    more: ", at {rest} pa",
    showing: "Ipinapakita ang “{name}”.",
    showingBare: "Ipinapakita sa screen.",
    videoNoScreen: "Ipinapakita ko ang mga video sa window ng computer na may DuoWave app, at walang ganoon dito.",
    playingOnScreen: "Pinapatugtog ang “{name}” sa screen.",
    playingOnScreenBare: "Pinapatugtog sa screen.",
    playing: "Pinapatugtog ang “{name}”.",
    playingBare: "Pinapatugtog.",
    cantRead: "Nasa screen ang file na ito: hindi ko ito mababasa nang malakas.",
    unreadable: "Hindi mabasa: {error}",
    thatsAll: "Iyon na lahat.",
    textOnScreen: "Nasa screen ang teksto.",
    goOn: " … Ituloy ko?",
    restOnScreen: "Nasa screen ang iba pa.",
    nothingMore: "Wala nang iba. Magsabi ng pangalan o “bumalik”.",
    listStart: "Ito ang simula ng listahan.",
    last: "Ito na ang huli.",
    first: "Ito ang una.",
    noFolders: "Wala pang mga folder.",
    folderList: "Mga folder: {names}. Alin ang bubuksan ko?",
    noFolder: "Walang folder na “{name}”. Sabihin ang “anong mga folder ang mayroon ako”.",
    folderNotFound: "Hindi ko nahanap ang folder na “{name}”.",
    noPhotos: "Walang mga larawan sa “{title}”.",
    photo: { one: "larawan", other: "larawan" },
    photosFirst: "May {count} {photos} sa “{title}”. Ipinapakita ang una.",
    nothingFound: "Wala akong nahanap para sa “{query}”.",
    found: "Nahanap ang “{name}”. {rest}",
    whichFolder: "Sa aling folder? Sabihin: “isulat sa folder Mga Recipe …”.",
    whatToWrite: "Ano ang isusulat ko?",
    written: "Naisulat ang “{name}” sa “{folder}”.",
    driveNotOpen: "May nakakabit na USB drive, pero hindi pa bukas. Buksan ko?",
    noDrives: "Wala akong nakikitang USB drive.",
    aDrive: "Isang USB drive",
    driveFound: "Nakakabit ang {name}. Titingnan ko ba ang laman nito?",
    notOpening: "Sige, hindi ko bubuksan.",
    yesOrNo: "Buksan ang USB drive? Sabihin ang “oo” o “hindi”.",
    opened: "Binuksan ko. {rest}",
    notOpened: "Hindi bumukas: {error}",
    noMedia: "Walang mga larawan, video o tunog dito.",
    openedWindows: "nagbukas ng {count} {windows}",
    windowsOnlyApp: "nagpapakita lang ako ng mga window sa computer na may DuoWave app",
    playingRecordings: "pinapatugtog ang {count} {recordings}",
    closed: "Isinara ko.",
    noWindow: "Walang window na “{name}”.",
    ok: "Sige.",
    kept: "Iniwan ko sa screen.",
    nothingToKeep: "Walang maiiwan sa screen.",
    paused: "Naka-pause.",
    nothingPlays: "Walang tumutugtog.",
    resumed: "Itinutuloy.",
    nothingPaused: "Walang naka-pause.",
    whatToRead: "Ano ang babasahin ko? Sabihin ang pangalan.",
    notFound: "Hindi ko nahanap ang “{query}”.",
    sayFolder: "Sabihin ang pangalan ng folder.",
    notUnderstood: "Hindi ko naintindihan. Magsabi ng pangalan, “susunod”, “bumalik” o “tama na”.",
    cardHint: "Sabihin: “Alice, ano ang laman ng folder na Photos”",
    homeFolders: "Mga folder ng bahay.",
    position: "{where} · {at} sa {total}",
    back: "Bumalik",
    previous: "Nakaraan",
    next: "Susunod",
    onward: "Ituloy",
    up: "Pataas",
    emptyCard: "Walang laman.",
    note: "Tala",
    saved: "Naisulat na.",
    kind_folder: "folder",
    kind_image: "larawan",
    kind_text: "teksto",
    kind_pdf: "pdf",
    kind_doc: "dokumento",
    kind_audio: "tunog",
    kind_video: "video",
    kind_other: "file",
  },
  ur: {
    folder: { one: "فولڈر", other: "فولڈر" },
    file: { one: "فائل", other: "فائلیں" },
    things: { one: "چیز", other: "چیزیں" },
    windows: { one: "کھڑکی", other: "کھڑکیاں" },
    recordings: { one: "ریکارڈنگ", other: "ریکارڈنگز" },
    and: " اور ",
    nothing: "کچھ نہیں",
    empty: "“{title}” خالی ہے۔",
    onScreenCounts: "“{title}” میں {counts} ہیں۔ وہ اسکرین پر ہیں۔",
    listFirst: "“{title}” میں {counts} ہیں: {names}{more}۔ کیا کھولوں؟",
    listNext: "آگے: {names}{more}۔ کیا کھولوں؟",
    more: "، اور {rest} مزید",
    showing: "“{name}” دکھا رہی ہوں۔",
    showingBare: "اسکرین پر دکھا رہی ہوں۔",
    videoNoScreen: "ویڈیو میں DuoWave ایپ والے کمپیوٹر کی کھڑکی میں دکھاتی ہوں، اور یہاں ایسا کوئی نہیں۔",
    playingOnScreen: "اسکرین پر “{name}” چلا رہی ہوں۔",
    playingOnScreenBare: "اسکرین پر چلا رہی ہوں۔",
    playing: "“{name}” چلا رہی ہوں۔",
    playingBare: "چلا رہی ہوں۔",
    cantRead: "یہ فائل اسکرین پر ہے: اسے بلند آواز سے نہیں پڑھ سکتی۔",
    unreadable: "پڑھی نہیں جا رہی: {error}",
    thatsAll: "بس اتنا ہی۔",
    textOnScreen: "متن اسکرین پر ہے۔",
    goOn: " … آگے پڑھوں؟",
    restOnScreen: "باقی اسکرین پر ہے۔",
    nothingMore: "اور کچھ نہیں۔ کوئی نام یا “واپس” کہیے۔",
    listStart: "یہ فہرست کا آغاز ہے۔",
    last: "یہ آخری ہے۔",
    first: "یہ پہلا ہے۔",
    noFolders: "ابھی کوئی فولڈر نہیں۔",
    folderList: "فولڈر: {names}۔ کون سا کھولوں؟",
    noFolder: "“{name}” نام کا کوئی فولڈر نہیں۔ کہیے “میرے کون سے فولڈر ہیں”۔",
    folderNotFound: "“{name}” فولڈر نہیں ملا۔",
    noPhotos: "“{title}” میں کوئی تصویر نہیں۔",
    photo: { one: "تصویر", other: "تصویریں" },
    photosFirst: "“{title}” میں {count} {photos} ہیں۔ پہلی دکھا رہی ہوں۔",
    nothingFound: "“{query}” پر کچھ نہیں ملا۔",
    found: "“{name}” مل گئی۔ {rest}",
    whichFolder: "کس فولڈر میں؟ کہیے: “ترکیبیں فولڈر میں لکھو …”۔",
    whatToWrite: "کیا لکھوں؟",
    written: "“{name}” کو “{folder}” میں لکھ دیا۔",
    driveNotOpen: "ایک یو ایس بی لگی ہے، مگر ابھی کھلی نہیں۔ کھولوں؟",
    noDrives: "کوئی یو ایس بی نظر نہیں آ رہی۔",
    aDrive: "ایک یو ایس بی",
    driveFound: "{name} لگی ہے۔ دیکھوں اس میں کیا ہے؟",
    notOpening: "ٹھیک ہے، نہیں کھول رہی۔",
    yesOrNo: "یو ایس بی کھولوں؟ “ہاں” یا “نہیں” کہیے۔",
    opened: "کھول دی۔ {rest}",
    notOpened: "نہیں کھلی: {error}",
    noMedia: "یہاں کوئی تصویر، ویڈیو یا آواز نہیں۔",
    openedWindows: "{count} {windows} کھولیں",
    windowsOnlyApp: "کھڑکیاں صرف DuoWave ایپ والے کمپیوٹر پر دکھاتی ہوں",
    playingRecordings: "{count} {recordings} چلا رہی ہوں",
    closed: "بند کر دیا۔",
    noWindow: "“{name}” نام کی کوئی کھڑکی نہیں۔",
    ok: "ٹھیک ہے۔",
    kept: "اسکرین پر رہنے دیا۔",
    nothingToKeep: "اسکرین پر رکھنے کو کچھ نہیں۔",
    paused: "روک دیا۔",
    nothingPlays: "کچھ نہیں چل رہا۔",
    resumed: "پھر سے چلا رہی ہوں۔",
    nothingPaused: "کچھ بھی رکا ہوا نہیں۔",
    whatToRead: "کیا پڑھوں؟ نام بتائیے۔",
    notFound: "“{query}” نہیں ملا۔",
    sayFolder: "فولڈر کا نام بتائیے۔",
    notUnderstood: "سمجھ نہیں آیا۔ کوئی نام، “اگلا”، “واپس” یا “بس” کہیے۔",
    cardHint: "کہیے: “Alice، تصویریں فولڈر میں کیا ہے”",
    homeFolders: "گھر کے فولڈر۔",
    position: "{where} · {total} میں سے {at}",
    back: "واپس",
    previous: "پچھلا",
    next: "اگلا",
    onward: "آگے",
    up: "اوپر",
    emptyCard: "خالی۔",
    note: "نوٹ",
    saved: "لکھ دیا۔",
    kind_folder: "فولڈر",
    kind_image: "تصویر",
    kind_text: "متن",
    kind_pdf: "pdf",
    kind_doc: "دستاویز",
    kind_audio: "آواز",
    kind_video: "ویڈیو",
    kind_other: "فائل",
  },
  vi: {
    folder: { other: "thư mục" },
    file: { other: "tệp" },
    things: { other: "mục" },
    windows: { other: "cửa sổ" },
    recordings: { other: "bản ghi" },
    and: " và ",
    nothing: "không có gì",
    empty: "“{title}” trống.",
    onScreenCounts: "Trong “{title}” có {counts}. Chúng đang ở trên màn hình.",
    listFirst: "Trong “{title}” có {counts}: {names}{more}. Mở cái nào?",
    listNext: "Tiếp theo: {names}{more}. Mở cái nào?",
    more: ", và {rest} mục nữa",
    showing: "Đang hiển thị “{name}”.",
    showingBare: "Đang hiển thị trên màn hình.",
    videoNoScreen: "Video được mở trong cửa sổ trên máy tính có ứng dụng DuoWave, mà ở đây không có.",
    playingOnScreen: "Đang phát “{name}” trên màn hình.",
    playingOnScreenBare: "Đang phát trên màn hình.",
    playing: "Đang phát “{name}”.",
    playingBare: "Đang phát.",
    cantRead: "Tệp này đang ở trên màn hình: mình không đọc to được.",
    unreadable: "Không đọc được: {error}",
    thatsAll: "Hết rồi.",
    textOnScreen: "Văn bản ở trên màn hình.",
    goOn: " … Đọc tiếp nhé?",
    restOnScreen: "Phần còn lại ở trên màn hình.",
    nothingMore: "Không còn gì nữa. Hãy nói một cái tên hoặc “quay lại”.",
    listStart: "Đây là đầu danh sách.",
    last: "Đây là mục cuối.",
    first: "Đây là mục đầu tiên.",
    noFolders: "Chưa có thư mục nào.",
    folderList: "Thư mục: {names}. Mở thư mục nào?",
    noFolder: "Không có thư mục “{name}”. Hãy nói “tôi có những thư mục nào”.",
    folderNotFound: "Không tìm thấy thư mục “{name}”.",
    noPhotos: "Trong “{title}” không có ảnh.",
    photo: { other: "ảnh" },
    photosFirst: "Trong “{title}” có {count} {photos}. Đang mở ảnh đầu tiên.",
    nothingFound: "Không tìm thấy gì cho “{query}”.",
    found: "Đã tìm thấy “{name}”. {rest}",
    whichFolder: "Vào thư mục nào? Hãy nói: “ghi vào thư mục Công thức …”.",
    whatToWrite: "Ghi gì?",
    written: "Đã ghi “{name}” vào “{folder}”.",
    driveNotOpen: "Có một USB đang cắm nhưng chưa mở. Mở nhé?",
    noDrives: "Mình không thấy USB nào.",
    aDrive: "Một USB",
    driveFound: "{name} đang được cắm. Xem trong đó có gì nhé?",
    notOpening: "Được, không mở.",
    yesOrNo: "Mở USB nhé? Hãy nói “có” hoặc “không”.",
    opened: "Đã mở. {rest}",
    notOpened: "Không mở được: {error}",
    noMedia: "Ở đây không có ảnh, video hay âm thanh.",
    openedWindows: "đã mở {count} {windows}",
    windowsOnlyApp: "mình chỉ mở cửa sổ trên máy tính có ứng dụng DuoWave",
    playingRecordings: "đang phát {count} {recordings}",
    closed: "Đã đóng.",
    noWindow: "Không có cửa sổ “{name}”.",
    ok: "Được.",
    kept: "Đã giữ lại trên màn hình.",
    nothingToKeep: "Trên màn hình không có gì để giữ.",
    paused: "Tạm dừng.",
    nothingPlays: "Không có gì đang phát.",
    resumed: "Tiếp tục.",
    nothingPaused: "Không có gì đang tạm dừng.",
    whatToRead: "Đọc gì? Hãy nói tên.",
    notFound: "Không tìm thấy “{query}”.",
    sayFolder: "Hãy nói tên thư mục.",
    notUnderstood: "Mình chưa hiểu. Hãy nói một cái tên, “tiếp”, “quay lại” hoặc “dừng”.",
    cardHint: "Hãy nói: “Alice, trong thư mục Ảnh có gì”",
    homeFolders: "Thư mục của nhà.",
    position: "{where} · {at} / {total}",
    back: "Quay lại",
    previous: "Trước",
    next: "Tiếp",
    onward: "Tiếp",
    up: "Lên trên",
    emptyCard: "Trống.",
    note: "Ghi chú",
    saved: "Đã ghi.",
    kind_folder: "thư mục",
    kind_image: "ảnh",
    kind_text: "văn bản",
    kind_pdf: "pdf",
    kind_doc: "tài liệu",
    kind_audio: "âm thanh",
    kind_video: "video",
    kind_other: "tệp",
  },
};
const t = (key, params) => host.i18n.t(T, key, params);

// ——— Слова ———

function norm(text) {
  return String(text ?? "")
    .toLowerCase()
    .replace(/ё/g, "е")
    .replace(/[«»"'’“”„.,!?¡¿:;()_،۔।]/g, " ")
    .replace(/[-–—]/g, " ")
    .replace(/\s+/g, " ")
    .trim();
}

// Имя без расширения: «Борщ.txt» → «Борщ».
function stem(name) {
  const text = String(name ?? "");
  const dot = text.lastIndexOf(".");
  return dot > 0 && text.length - dot <= 6 ? text.slice(0, dot) : text;
}

function distance(a, b) {
  const row = Array.from({ length: b.length + 1 }, (_, index) => index);
  for (let i = 1; i <= a.length; i += 1) {
    let previous = row[0];
    row[0] = i;
    for (let j = 1; j <= b.length; j += 1) {
      const kept = row[j];
      row[j] = Math.min(row[j] + 1, row[j - 1] + 1, previous + (a[i - 1] === b[j - 1] ? 0 : 1));
      previous = kept;
    }
  }
  return row[b.length];
}

// Кириллица латиницей: «скриншот» — «skrinshot», рядом с «Screenshot» в имени файла.
const LATIN = {
  а: "a", б: "b", в: "v", г: "g", д: "d", е: "e", ж: "zh", з: "z", и: "i", й: "y", к: "k", л: "l", м: "m", н: "n",
  о: "o", п: "p", р: "r", с: "s", т: "t", у: "u", ф: "f", х: "h", ц: "ts", ч: "ch", ш: "sh", щ: "sch", ъ: "", ы: "y",
  ь: "", э: "e", ю: "yu", я: "ya", і: "i", ї: "yi", є: "ye", ґ: "g",
};

function latin(text) {
  return [...text].map((letter) => LATIN[letter] ?? letter).join("");
}

function likenessOf(a, b) {
  if (!a || !b) return 0;
  if (a === b) return 1;
  if (b.startsWith(`${a} `) || a.startsWith(`${b} `)) return 0.9;
  const shortest = Math.min(a.length, b.length);
  if (shortest >= 4 && a.slice(0, shortest - 2) === b.slice(0, shortest - 2)) return 0.85;
  const words = b.split(" ");
  if (a.length >= 4 && words.some((word) => word.length >= 4 && (word.startsWith(a.slice(0, -1)) || a.startsWith(word.slice(0, -1))))) {
    return 0.75;
  }
  let score = 1 - distance(a, b) / Math.max(a.length, b.length);
  // Одно слово — на похожее слово имени: «скриншот» на «Screenshot 2026-11-13 at 16.01.11».
  if (a.length >= 5 && !a.includes(" ")) {
    for (const word of words) {
      if (word.length >= 5) score = Math.max(score, 1 - distance(a, word) / Math.max(a.length, word.length));
    }
  }
  return score;
}

// Насколько сказанное похоже на имя: «отпуска» — на «Отпуск», «борщ» — на «Борщ украинский», «скриншот» — на
// «Screenshot…» (сказанное по-русски сравнивается и латиницей).
function likeness(said, name) {
  const a = norm(said);
  const b = norm(stem(name));
  const direct = likenessOf(a, b);
  const crossed = /[а-я]/.test(a + b) && /[a-z]/.test(a + b) ? likenessOf(latin(a), latin(b)) : 0;
  return Math.max(direct, crossed);
}

function scored(said, entries) {
  let top = null;
  for (const entry of entries) {
    const score = likeness(said, entry.name);
    if (score > 0 && (!top || score > top.score)) top = { entry, score };
  }
  return top;
}

function best(said, entries, at = 0.6) {
  const top = scored(said, entries);
  return top && top.score >= at ? top.entry : null;
}

// ——— Words of the other languages (docs/plans/radio-and-package-languages.md, B) ———
//
// Russian and English are heard by the patterns below, always. A home in another language also hears its own words
// from this table: in a conversation («weiter», «zurück», «Nummer drei», «lies vor»…) and the app's own phrases
// (`ASKS`, the same as the manifest's). `lead` words start what was said («öffne Urlaub»), `tail` words end it in
// languages that put the verb last («tatil klasörünü aç», «छुट्टी फ़ोल्डर खोलो»). Yes, no, stop and numbers come from
// host.i18n (the command packs); here are only the folder's own words.
const WORDS = {
  de: {
    lead: {
      close: ["schließ", "schließe", "mach zu"], end: ["danke", "tschüss", "fertig", "das wars", "abbrechen", "genug", "schluss"],
      all: ["öffne alle", "zeig alle", "alle öffnen", "alle zeigen", "spiel alle"], keep: ["behalte", "lass es offen", "nicht schließen"],
      pause: ["pause", "anhalten", "halt"], resume: ["fortsetzen", "spiel weiter", "weiterspielen", "weiter abspielen"],
      next: ["weiter", "nächste", "nächster", "nächstes", "mehr", "vor"], previous: ["vorherige", "vorheriger", "vorheriges", "davor"],
      back: ["zurück", "nach oben", "hoch", "raus"], read: ["lies vor", "lies", "vorlesen"], find: ["such nach", "suche", "such", "finde"],
      write: ["schreib auf", "schreib", "schreibe", "notiere", "speichere"], here: ["was ist hier", "liste", "wiederhole", "nochmal"],
      number: ["nummer", "nr"], open: ["öffne", "zeig mir", "zeige", "zeig", "geh in", "geh zu", "spiel"],
    },
    kinds: ["den ordner", "ordner", "die datei", "datei", "das dokument", "dokument", "das foto", "foto", "das video", "video"],
    yes: ["öffne", "zeig", "mach", "gerne", "klar", "na klar"], no: ["später", "nicht jetzt", "abbrechen", "lass es", "lieber nicht"],
    ordinals: ["erst", "zweit", "dritt", "viert", "fünft", "sechst", "siebt", "achte", "neunt", "zehnt"],
  },
  es: {
    lead: {
      close: ["cierra", "cerrar", "quita"], end: ["gracias", "adiós", "listo", "eso es todo", "cancelar", "basta", "ya está"],
      all: ["abre todo", "abre todas", "abre todos", "muestra todo", "muestra todas", "ábrelas todas"], keep: ["déjalo", "deja", "no cierres"],
      pause: ["pausa", "pon en pausa", "detén"], resume: ["continúa", "reanuda", "sigue sonando"],
      next: ["siguiente", "sigue", "más", "adelante"], previous: ["anterior", "la anterior", "el anterior"],
      back: ["atrás", "vuelve", "volver", "arriba", "sal"], read: ["léeme", "lee"], find: ["busca", "encuentra"],
      write: ["escribe", "anota", "guarda"], here: ["qué hay aquí", "lista", "repite"],
      number: ["número", "el número"], open: ["abre", "muéstrame", "muestra", "enséñame", "ve a", "entra en", "pon"],
    },
    kinds: ["la carpeta", "carpeta", "el archivo", "archivo", "el documento", "documento", "la foto", "foto", "el vídeo", "vídeo"],
    yes: ["abre", "muestra", "vale", "venga", "dale"], no: ["luego", "después", "ahora no", "cancela", "déjalo"],
    ordinals: ["primer", "segund", "tercer", "cuart", "quint", "sext", "séptim", "octav", "noven", "décim"],
  },
  fr: {
    lead: {
      close: ["ferme", "fermer", "enlève"], end: ["merci", "au revoir", "c est tout", "terminé", "annuler", "ça suffit", "stop"],
      all: ["ouvre tout", "montre tout", "ouvre les tous", "ouvre les toutes", "montre les tous"], keep: ["garde", "laisse", "ne ferme pas"],
      pause: ["pause", "mets en pause"], resume: ["reprends", "continue", "reprendre"],
      next: ["suivant", "suivante", "encore", "après", "la suite"], previous: ["précédent", "précédente", "d avant"],
      back: ["retour", "reviens", "remonte", "en haut"], read: ["lis moi", "lis"], find: ["cherche", "trouve"],
      write: ["écris", "note", "enregistre"], here: ["qu est ce qu il y a ici", "liste", "répète"],
      number: ["numéro", "le numéro"], open: ["ouvre", "montre moi", "montre", "va dans", "joue", "lance"],
    },
    kinds: ["le dossier", "dossier", "le fichier", "fichier", "le document", "document", "la photo", "photo", "la vidéo", "vidéo"],
    yes: ["ouvre", "montre", "vas y", "d accord"], no: ["plus tard", "pas maintenant", "annule", "laisse tomber"],
    ordinals: ["premi", "deuxième", "troisième", "quatrième", "cinquième", "sixième", "septième", "huitième", "neuvième", "dixième"],
  },
  pt: {
    lead: {
      close: ["fecha", "fechar", "tira"], end: ["obrigado", "obrigada", "tchau", "é tudo", "pronto", "cancelar", "chega"],
      all: ["abre tudo", "mostra tudo", "abre todas", "abre todos", "mostra todas"], keep: ["mantém", "deixa", "não fecha", "não feches"],
      pause: ["pausa", "pausar"], resume: ["continua", "retoma", "continuar"],
      next: ["próximo", "próxima", "seguinte", "mais", "avança"], previous: ["anterior"],
      back: ["voltar", "volta", "atrás", "sobe", "sai"], read: ["lê", "ler", "leia"], find: ["procura", "encontra", "busca"],
      write: ["escreve", "anota", "salva", "guarda"], here: ["o que tem aqui", "lista", "repete"],
      number: ["número", "o número"], open: ["abre", "mostra", "me mostra", "vai para", "entra na", "entra no", "toca"],
    },
    kinds: ["a pasta", "pasta", "o arquivo", "arquivo", "o documento", "documento", "a foto", "foto", "o vídeo", "vídeo"],
    yes: ["abre", "mostra", "pode", "bora", "claro"], no: ["depois", "agora não", "cancela", "deixa"],
    ordinals: ["primeir", "segund", "terceir", "quart", "quint", "sext", "sétim", "oitav", "nono|nona", "décim"],
  },
  uk: {
    lead: {
      close: ["закрий", "закрити", "прибери"], end: ["досить", "дякую", "бувай", "скасувати", "вихід", "стоп"],
      all: ["відкрий усе", "відкрий все", "відкрий усі", "покажи усе", "покажи все", "покажи усі"], keep: ["залиш", "не закривай"],
      pause: ["пауза", "на паузу", "зупини"], resume: ["продовжуй", "продовж", "грай"],
      next: ["далі", "наступна", "наступний", "наступне", "ще", "вперед"], previous: ["попередня", "попередній", "попереднє"],
      back: ["назад", "нагору", "вище", "вгору", "вийди"], read: ["прочитай", "читай"], find: ["знайди", "пошукай", "шукай"],
      write: ["запиши", "збережи"], here: ["що тут", "список", "повтори"],
      number: ["номер"], open: ["відкрий", "покажи", "зайди в", "увімкни", "давай"],
    },
    kinds: ["папку", "файл", "документ", "фото"],
    yes: ["давай", "подивитися", "покажи", "відкрий", "хочу", "можна"], no: ["потім", "скасувати", "не зараз", "не треба"],
    ordinals: ["перш", "друг", "трет", "четверт", "пят", "шост", "сьом", "восьм", "девят", "десят"],
  },
  tr: {
    lead: {
      end: ["teşekkürler", "teşekkür ederim", "sağ ol", "tamam bu kadar", "bitti", "iptal", "yeter", "dur"],
      all: ["hepsini aç", "hepsini göster", "tümünü aç"], next: ["sonraki", "ileri", "devam"], previous: ["önceki"],
      back: ["geri", "yukarı", "çık"], here: ["burada ne var", "liste", "tekrarla"],
    },
    tail: {
      close: ["kapat"], keep: ["kalsın", "bırak", "kapatma"], pause: ["duraklat", "durdur"], resume: ["devam et", "tekrar oynat"],
      read: ["oku"], find: ["bul", "ara"], write: ["yaz", "kaydet"], number: ["numara", "numarayı aç"], open: ["aç", "göster", "oynat"],
    },
    kinds: ["klasörünü", "klasörüne", "klasörü", "dosyasını", "dosyası", "belgesini", "fotoğrafını", "videosunu"],
    yes: ["aç", "göster", "olur", "tamam"], no: ["sonra", "şimdi değil", "iptal", "gerek yok"],
    ordinals: ["birinci", "ikinci", "üçüncü", "dördüncü", "beşinci", "altıncı", "yedinci", "sekizinci", "dokuzuncu", "onuncu"],
  },
  bn: {
    lead: {
      end: ["ধন্যবাদ", "থামো", "শেষ", "বাতিল"], all: ["সব খোলো", "সব দেখাও"], next: ["পরেরটা", "পরের", "আরও", "এরপর"],
      previous: ["আগেরটা", "আগের"], back: ["পিছনে", "ফিরে যাও", "উপরে"], here: ["এখানে কী আছে", "তালিকা", "আবার বলো"],
    },
    tail: {
      close: ["বন্ধ করো"], keep: ["রাখো", "রেখে দাও", "বন্ধ কোরো না"], pause: ["বিরতি দাও", "থামাও", "পজ করো"],
      resume: ["চালিয়ে যাও", "আবার চালাও"], read: ["পড়ো", "পড়ে শোনাও"], find: ["খোঁজো", "খুঁজে দাও"], write: ["লেখো", "লিখে রাখো"],
      number: ["নম্বর", "নম্বর খোলো"], open: ["খোলো", "দেখাও", "চালাও"],
    },
    kinds: ["ফোল্ডার", "ফাইল", "ডকুমেন্ট", "ছবি", "ভিডিও"],
    yes: ["খোলো", "দেখাও", "ঠিক আছে"], no: ["পরে", "এখন না", "বাতিল"],
    ordinals: ["প্রথম", "দ্বিতীয়", "তৃতীয়", "চতুর্থ", "পঞ্চম", "ষষ্ঠ", "সপ্তম", "অষ্টম", "নবম", "দশম"],
  },
  hi: {
    lead: {
      end: ["धन्यवाद", "शुक्रिया", "बस", "ख़त्म", "रद्द करो"], all: ["सब खोलो", "सब दिखाओ", "सभी खोलो"],
      next: ["अगला", "अगली", "आगे"], previous: ["पिछला", "पिछली"], back: ["वापस", "पीछे", "ऊपर"],
      here: ["यहाँ क्या है", "सूची", "दोहराओ"],
    },
    tail: {
      close: ["बंद करो"], keep: ["रहने दो", "रखो", "बंद मत करो"], pause: ["रोको", "रोक दो", "पॉज़ करो"],
      resume: ["जारी रखो", "फिर से चलाओ"], read: ["पढ़ो", "पढ़कर सुनाओ"], find: ["ढूँढो", "खोजो"], write: ["लिखो", "लिख लो"],
      number: ["नंबर", "नंबर खोलो"], open: ["खोलो", "दिखाओ", "चलाओ"],
    },
    kinds: ["फ़ोल्डर", "फ़ाइल", "दस्तावेज़", "फ़ोटो", "वीडियो"],
    yes: ["खोलो", "दिखाओ", "ठीक है"], no: ["बाद में", "अभी नहीं", "रद्द करो"],
    ordinals: ["पहल", "दूसर", "तीसर", "चौथ", "पाँचव", "छठा|छठी|छठे", "सातव", "आठव", "नौव", "दसव"],
  },
  id: {
    lead: {
      close: ["tutup"], end: ["terima kasih", "makasih", "sudah", "selesai", "batal", "cukup", "berhenti"],
      all: ["buka semua", "tampilkan semua", "putar semua"], keep: ["biarkan", "jangan tutup"],
      pause: ["jeda", "pause"], resume: ["lanjutkan", "putar lagi"], next: ["berikutnya", "selanjutnya", "lagi", "lanjut"],
      previous: ["sebelumnya"], back: ["kembali", "balik", "naik", "keluar"], read: ["bacakan", "baca"], find: ["cari", "temukan"],
      write: ["tulis", "catat", "simpan"], here: ["ada apa di sini", "daftar", "ulangi"],
      number: ["nomor"], open: ["buka", "tampilkan", "tunjukkan", "putar", "masuk ke"],
    },
    kinds: ["folder", "file", "dokumen", "foto", "video"],
    yes: ["buka", "tampilkan", "boleh", "oke"], no: ["nanti", "jangan sekarang", "batal", "tidak usah"],
    ordinals: ["pertama", "kedua", "ketiga", "keempat", "kelima", "keenam", "ketujuh", "kedelapan", "kesembilan", "kesepuluh"],
  },
  tl: {
    lead: {
      close: ["isara"], end: ["salamat", "tama na", "tapos na", "kanselahin", "paalam"],
      all: ["buksan lahat", "buksan ang lahat", "ipakita lahat", "ipakita ang lahat"], keep: ["iwan", "huwag isara"],
      pause: ["i pause", "pause", "ihinto"], resume: ["ituloy", "ipagpatuloy"], next: ["susunod", "sunod"],
      previous: ["nakaraan", "bago nito"], back: ["bumalik", "balik", "pataas"], read: ["basahin"], find: ["hanapin", "maghanap ng"],
      write: ["isulat", "i save"], here: ["ano ang nandito", "listahan", "ulitin"],
      number: ["numero"], open: ["buksan", "ipakita", "i play", "pumunta sa"],
    },
    kinds: ["ang folder na", "ang file na", "ang dokumentong", "folder", "file", "ang"],
    yes: ["buksan", "ipakita", "sige"], no: ["mamaya", "huwag muna", "kanselahin"],
    ordinals: ["una", "ikalawa", "ikatlo", "ikaapat", "ikalima", "ikaanim", "ikapito", "ikawalo", "ikasiyam", "ikasampu"],
  },
  ur: {
    lead: {
      end: ["شکریہ", "بس", "ختم", "منسوخ"], all: ["سب کھولو", "سب دکھاؤ"], next: ["اگلا", "اگلی", "آگے"],
      previous: ["پچھلا", "پچھلی"], back: ["واپس", "پیچھے", "اوپر"], here: ["یہاں کیا ہے", "فہرست", "دہراؤ"],
    },
    tail: {
      close: ["بند کرو"], keep: ["رہنے دو", "رکھو", "بند نہ کرو"], pause: ["روکو", "روک دو"], resume: ["جاری رکھو", "پھر سے چلاؤ"],
      read: ["پڑھو", "پڑھ کر سناؤ"], find: ["ڈھونڈو", "تلاش کرو"], write: ["لکھو", "محفوظ کرو"], number: ["نمبر", "نمبر کھولو"],
      open: ["کھولو", "دکھاؤ", "چلاؤ"],
    },
    kinds: ["فولڈر", "فائل", "دستاویز", "تصویر", "ویڈیو"],
    yes: ["کھولو", "دکھاؤ", "ٹھیک ہے"], no: ["بعد میں", "ابھی نہیں", "منسوخ"],
    ordinals: ["پہل", "دوسر", "تیسر", "چوتھ", "پانچو", "چھٹ", "ساتو", "آٹھو", "نواں", "دسو"],
  },
  vi: {
    lead: {
      close: ["đóng", "tắt"], end: ["cảm ơn", "thôi", "xong rồi", "hủy", "đủ rồi", "tạm biệt"],
      all: ["mở tất cả", "mở hết", "xem tất cả"], keep: ["giữ lại", "để đó", "đừng đóng"],
      pause: ["tạm dừng", "dừng lại"], resume: ["tiếp tục", "phát tiếp"], next: ["tiếp theo", "kế tiếp", "tiếp"],
      previous: ["cái trước", "trước đó", "trước"], back: ["quay lại", "lùi lại", "lên trên", "ra ngoài"], read: ["đọc"],
      find: ["tìm kiếm", "tìm"], write: ["ghi lại", "ghi", "lưu"], here: ["ở đây có gì", "danh sách", "nhắc lại"],
      number: ["số"], open: ["mở", "cho xem", "xem", "vào", "phát"],
    },
    kinds: ["thư mục", "tệp", "tài liệu", "ảnh", "video"],
    yes: ["mở", "xem", "được", "ok"], no: ["để sau", "không phải bây giờ", "hủy", "thôi"],
    ordinals: ["nhất"],
  },
};

// The app's own phrases in those languages (the manifest's `locales.<code>.intents`): a list of folders, the drive,
// a folder by name (`[before, after]` the name), photos from a folder.
const ASKS = {
  de: {"list": ["welche ordner habe ich", "welche ordner gibt es", "was ist in meinem ordner zu hause", "meine ordner", "zeig meine ordner"], "drive": ["was ist auf dem usb stick", "öffne den usb stick", "zeig den usb stick", "was ist auf dem stick", "was ist auf dem laufwerk"], "folder": [["was ist im ordner ", ""], ["öffne den ordner ", ""], ["öffne ordner ", ""], ["zeig den ordner ", ""], ["geh in den ordner ", ""]], "photos": [["zeig fotos aus ", ""], ["zeig mir fotos aus ", ""], ["zeig bilder aus ", ""], ["zeig mir bilder aus ", ""]]},
  es: {"list": ["qué carpetas tengo", "qué carpetas hay", "qué hay en mi carpeta de casa", "mis carpetas", "muestra mis carpetas"], "drive": ["qué hay en el usb", "qué hay en el pendrive", "abre el usb", "muestra el usb", "qué hay en el disco"], "folder": [["qué hay en la carpeta ", ""], ["abre la carpeta ", ""], ["muestra la carpeta ", ""], ["entra en la carpeta ", ""], ["ve a la carpeta ", ""]], "photos": [["muestra fotos de ", ""], ["enséñame fotos de ", ""], ["muestra imágenes de ", ""], ["enséñame las fotos de ", ""]]},
  fr: {"list": ["quels dossiers j'ai", "quels sont mes dossiers", "qu'est-ce qu'il y a dans mon dossier maison", "mes dossiers", "montre mes dossiers"], "drive": ["qu'est-ce qu'il y a sur la clé usb", "ouvre la clé usb", "montre la clé usb", "qu'est-ce qu'il y a sur le disque"], "folder": [["qu'est-ce qu'il y a dans le dossier ", ""], ["ouvre le dossier ", ""], ["montre le dossier ", ""], ["va dans le dossier ", ""]], "photos": [["montre les photos de ", ""], ["montre-moi les photos de ", ""], ["montre les images de ", ""], ["montre des photos de ", ""]]},
  pt: {"list": ["que pastas eu tenho", "quais pastas existem", "o que tem na minha pasta de casa", "minhas pastas", "mostra minhas pastas"], "drive": ["o que tem no pen drive", "abre o pen drive", "mostra o pen drive", "o que tem no disco"], "folder": [["o que tem na pasta ", ""], ["abre a pasta ", ""], ["mostra a pasta ", ""], ["entra na pasta ", ""], ["vai para a pasta ", ""]], "photos": [["mostra fotos de ", ""], ["mostra as fotos de ", ""], ["mostra imagens de ", ""], ["me mostra fotos de ", ""]]},
  uk: {"list": ["які в мене папки", "які є папки", "що в домашній папці", "мої папки"], "drive": ["що на флешці", "відкрий флешку", "покажи флешку", "що на диску"], "folder": [["що в папці ", ""], ["що лежить у папці ", ""], ["відкрий папку ", ""], ["покажи папку ", ""], ["зайди в папку ", ""]], "photos": [["покажи фото з ", ""], ["покажи фотографії з ", ""], ["покажи картинки з ", ""], ["покажи знімки з ", ""]]},
  tr: {"list": ["hangi klasörlerim var", "hangi klasörler var", "ev klasörümde ne var", "klasörlerim", "klasörlerimi göster"], "drive": ["usb bellekte ne var", "usb belleği aç", "usb belleği göster", "diskte ne var"], "folder": [["", " klasöründe ne var"], ["", " klasörünü aç"], ["", " klasörünü göster"], ["", " klasörüne gir"]], "photos": [["", " fotoğraflarını göster"], ["", " içinden fotoğraf göster"], ["", " resimlerini göster"], ["bana ", " fotoğraflarını göster"]]},
  bn: {"list": ["আমার কী কী ফোল্ডার আছে", "কী কী ফোল্ডার আছে", "বাড়ির ফোল্ডারে কী আছে", "আমার ফোল্ডারগুলো"], "drive": ["পেনড্রাইভে কী আছে", "পেনড্রাইভ খোলো", "পেনড্রাইভ দেখাও", "ডিস্কে কী আছে"], "folder": [["", " ফোল্ডারে কী আছে"], ["", " ফোল্ডার খোলো"], ["", " ফোল্ডার দেখাও"], ["", " ফোল্ডারে যাও"]], "photos": [["", " থেকে ছবি দেখাও"], ["", " এর ছবি দেখাও"], ["", " থেকে ফটো দেখাও"]]},
  hi: {"list": ["मेरे कौन से फ़ोल्डर हैं", "कौन से फ़ोल्डर हैं", "घर के फ़ोल्डर में क्या है", "मेरे फ़ोल्डर", "मेरे फ़ोल्डर दिखाओ"], "drive": ["पेन ड्राइव में क्या है", "पेन ड्राइव खोलो", "पेन ड्राइव दिखाओ", "ड्राइव में क्या है"], "folder": [["", " फ़ोल्डर में क्या है"], ["", " फ़ोल्डर खोलो"], ["", " फ़ोल्डर दिखाओ"], ["", " फ़ोल्डर में जाओ"]], "photos": [["", " से फ़ोटो दिखाओ"], ["", " की फ़ोटो दिखाओ"], ["", " की तस्वीरें दिखाओ"]]},
  id: {"list": ["folder apa saja yang aku punya", "ada folder apa saja", "apa isi folder rumah", "folder saya", "tampilkan folder saya"], "drive": ["apa isi flashdisk", "buka flashdisk", "tampilkan flashdisk", "apa isi disk"], "folder": [["apa isi folder ", ""], ["buka folder ", ""], ["tampilkan folder ", ""], ["masuk ke folder ", ""]], "photos": [["tampilkan foto dari ", ""], ["tunjukkan foto dari ", ""], ["tampilkan gambar dari ", ""], ["tunjukkan gambar dari ", ""]]},
  tl: {"list": ["anong mga folder ang mayroon ako", "anong mga folder ang mayroon", "ano ang laman ng home folder ko", "mga folder ko", "ipakita ang mga folder ko"], "drive": ["ano ang laman ng usb drive", "buksan ang usb drive", "ipakita ang usb drive", "ano ang laman ng drive"], "folder": [["ano ang laman ng folder na ", ""], ["buksan ang folder na ", ""], ["ipakita ang folder na ", ""], ["pumunta sa folder na ", ""]], "photos": [["ipakita ang mga larawan mula sa ", ""], ["ipakita ang mga litrato mula sa ", ""], ["ipakita sa akin ang mga larawan mula sa ", ""]]},
  ur: {"list": ["میرے کون سے فولڈر ہیں", "کون سے فولڈر ہیں", "گھر کے فولڈر میں کیا ہے", "میرے فولڈر", "میرے فولڈر دکھاؤ"], "drive": ["یو ایس بی میں کیا ہے", "یو ایس بی کھولو", "یو ایس بی دکھاؤ", "ڈرائیو میں کیا ہے"], "folder": [["", " فولڈر میں کیا ہے"], ["", " فولڈر کھولو"], ["", " فولڈر دکھاؤ"], ["", " فولڈر میں جاؤ"]], "photos": [["", " سے تصویریں دکھاؤ"], ["", " کی تصویریں دکھاؤ"], ["", " کی فوٹو دکھاؤ"]]},
  vi: {"list": ["tôi có những thư mục nào", "có những thư mục nào", "thư mục nhà có gì", "thư mục của tôi", "cho xem thư mục của tôi"], "drive": ["trong usb có gì", "mở usb", "cho xem usb", "trong ổ đĩa có gì"], "folder": [["trong thư mục ", " có gì"], ["mở thư mục ", ""], ["cho xem thư mục ", ""], ["vào thư mục ", ""]], "photos": [["cho xem ảnh trong ", ""], ["cho tôi xem ảnh trong ", ""], ["cho xem hình trong ", ""], ["mở ảnh trong ", ""]]},
};

// The words of the home's language, normalized once; none for Russian and English homes.
const wordsCache = new Map();
function wordsNow() {
  const code = host.i18n.locale;
  if (!WORDS[code]) return null;
  if (!wordsCache.has(code)) {
    const table = WORDS[code];
    const fix = (list) => (list ?? []).map(norm).sort((a, b) => b.length - a.length);
    const sides = (side) => Object.fromEntries(Object.entries(table[side] ?? {}).map(([key, list]) => [key, fix(list)]));
    const asks = ASKS[code] ?? {};
    wordsCache.set(code, {
      lead: sides("lead"),
      tail: sides("tail"),
      kinds: fix(table.kinds),
      yes: fix(table.yes),
      no: fix(table.no),
      ordinals: table.ordinals,
      asks: {
        list: fix(asks.list),
        drive: fix(asks.drive),
        folder: (asks.folder ?? []).map(([a, b]) => [norm(a), norm(b)]),
        photos: (asks.photos ?? []).map(([a, b]) => [norm(a), norm(b)]),
      },
    });
  }
  return wordsCache.get(code);
}

// What is left of `said` once a word of the list starts it (a whole word) — null when none does.
function afterLead(said, list) {
  for (const word of list ?? []) {
    if (said === word) return "";
    if (said.startsWith(`${word} `)) return said.slice(word.length + 1).trim();
  }
  return null;
}

// What is left of `said` once a word of the list ends it — null when none does.
function beforeTail(said, list) {
  for (const word of list ?? []) {
    if (said === word) return "";
    if (said.endsWith(` ${word}`)) return said.slice(0, -word.length - 1).trim();
  }
  return null;
}

// A command of the home's language in what was said: the rest of the words (maybe ""), or null.
function command(said, name) {
  const words = wordsNow();
  if (!words) return null;
  return afterLead(said, words.lead[name]) ?? beforeTail(said, words.tail[name]);
}

// A name without the word for its kind: «Ordner Urlaub» → «Urlaub», «tatil klasörünü» → «tatil».
function bareName(text) {
  const words = wordsNow();
  if (!words) return text;
  return afterLead(text, words.kinds) || beforeTail(text, words.kinds) || text;
}

// The app's phrase with a name in the home's language: «öffne den ordner urlaub» → «urlaub».
function asked(said, pairs) {
  for (const [before, after] of pairs) {
    if (said.startsWith(before) && said.endsWith(after) && said.length > before.length + after.length) {
      return said.slice(before.length, said.length - after.length).trim();
    }
  }
  return null;
}

const ORDINALS = {
  первый: 1, первая: 1, первую: 1, первое: 1, второй: 2, вторая: 2, вторую: 2, второе: 2, третий: 3, третья: 3,
  третью: 3, третье: 3, четвертый: 4, четвертая: 4, четвертую: 4, пятый: 5, пятая: 5, пятую: 5, шестой: 6, шестую: 6,
  седьмой: 7, седьмую: 7, восьмой: 8, восьмую: 8, девятый: 9, девятую: 9, десятый: 10, десятую: 10,
};
// По-английски: «number three», «the third».
const ORDINALS_EN = {
  first: 1, second: 2, third: 3, fourth: 4, fifth: 5, sixth: 6, seventh: 7, eighth: 8, ninth: 9, tenth: 10,
};

// An ordinal of the home's language: its stem starts the word («dritte», «tercera», «तीसरी»); a stem of one or two
// letters is a whole word. «|» parts a stem's other forms.
function ordinalOf(word) {
  const stems = wordsNow()?.ordinals ?? [];
  const at = stems.findIndex((stems) => stems.split("|").some((stem) => (stem.length >= 3 ? word.startsWith(stem) : word === stem)));
  return at >= 0 ? at + 1 : null;
}

// «Номер три», «the third», «Nummer drei», «dritte»: ordinals are the folder's own words, numbers come from the
// command packs (host.i18n.number), in digits or words.
function numberIn(text) {
  const words = norm(text).split(" ");
  for (const word of words) {
    if (/^\d+$/.test(word)) return Number(word);
    if (ORDINALS[word]) return ORDINALS[word];
    if (ORDINALS_EN[word]) return ORDINALS_EN[word];
    const ordinal = ordinalOf(word);
    if (ordinal) return ordinal;
  }
  const number = host.i18n.number(String(text ?? ""));
  return Number.isInteger(number) && number > 0 ? number : null;
}

function counted(folders, files) {
  const parts = [];
  if (folders) parts.push(`${folders} ${t("folder", { count: folders })}`);
  if (files) parts.push(`${files} ${t("file", { count: files })}`);
  return parts.join(t("and")) || t("nothing");
}

const nameOf = (address) => String(address ?? "").split("/").pop();

// Папка-участник, в которой лежит адрес: files/home/Photos или files/home/Connected/Флешка.
function folderOf(address) {
  const parts = String(address ?? "").split("/");
  if (parts[0] !== "files") return address;
  if (parts[1] === "home" && parts[2] === "Connected" && parts.length > 3) return parts.slice(0, 4).join("/");
  return parts.slice(0, 3).join("/");
}

function capital(text) {
  const value = String(text ?? "").trim();
  return value ? value[0].toUpperCase() + value.slice(1) : value;
}

// ——— Где человек ———

function deviceOf(request) {
  return String(request?.device ?? "panel");
}

function walkOf(device) {
  return host.kv.get(`walk:${device}`) ?? null;
}

function keep(device, walk) {
  host.kv.set(`walk:${device}`, walk);
  host.kv.set("last", device);
}

// ——— Экран ———

// Окна на экране компьютера (device/screen, gateway/src/screen): фото, видео, звук — каждое своим окном поверх всех.
// Ссылку на файл даёт шлюз (`media` папки), экран показывает только её. Без `add` новые окна встают на место временных;
// оставленные («оставь») стоят, пока их не закроют. Экрана нет (шлюз на колонке, нет приложения DuoWave) — бросает.
async function onScreen(addresses, add = false) {
  const items = [];
  for (const address of addresses) {
    const media = await host.bus.call(address, "media", {});
    items.push({ kind: media.kind, title: media.title, file: media.file, from: address });
  }
  const answer = await host.bus.call(SCREEN, "open", { items, add });
  return answer.opened ?? [];
}

// То же без экрана — null: тогда показывает только карточка на столе.
async function screenTry(addresses, add = false) {
  try {
    return await onScreen(addresses, add);
  } catch {
    return null;
  }
}

// Окнам: оставить, закрыть, пауза, продолжить; не вышло (окна уже нет, экрана нет) — null.
async function toScreen(handle, input = {}) {
  try {
    return await host.bus.call(SCREEN, handle, input);
  } catch {
    return null;
  }
}

// ——— Папка ———

// Папки дома, которые приложению видны (его связи на шине): имя для голоса — заголовок участника.
async function known() {
  const seen = await host.bus.list();
  return seen
    .filter((participant) => participant.address.startsWith(`${HOME}/`) && participant.address !== ATTACHED)
    .map((participant) => ({ address: participant.address, name: participant.title, folder: true, kind: "folder" }));
}

// Подписи папок дома, как их даёт шлюз на языке дома: на диске Photos, вслух — «Фото». Своя папка человека — своё имя.
async function titles() {
  const seen = await host.bus.list();
  return new Map(seen.filter((participant) => participant.address.startsWith(`${HOME}/`)).map((participant) => [participant.address, participant.title]));
}

// Имя для голоса и карточки: у папки дома — её подпись, у остального — имя на диске.
function titleOf(address, names) {
  return names?.get(address) ?? nameOf(address);
}

// Можно ли называть файлы этой папки вслух (шлюз считает: свой голос или галочка «Голос может называть файлы»).
async function speakable(address) {
  try {
    const stat = await host.files.stat(folderOf(address));
    return stat.speak === true;
  } catch {
    return false;
  }
}

async function listing(path) {
  return host.files.list(path, { limit: PAGE });
}

// «Фото › Отпуск 2025 › 1.png»: папка дома — подписью, «Подключено» перед флешкой не говорится.
function crumbs(path, names) {
  const text = String(path ?? "");
  const parts = text.split("/").slice(2);
  if (!text.startsWith(`${HOME}/`)) return parts.join(" › ");
  if (parts[0] === "Connected" && parts.length > 1) return parts.slice(1).join(" › ");
  return [titleOf(`${HOME}/${parts[0]}`, names), ...parts.slice(1)].join(" › ");
}

// Список вслух: до пяти имён и «и ещё», или — без `speak` — только числа.
async function sayList(path, page, speak, from = 0) {
  const title = titleOf(path, await titles());
  if (page.total === 0) return t("empty", { title });
  const folders = page.items.filter((item) => item.folder).length;
  const counts = counted(folders, page.total - folders);
  if (!speak) return t("onScreenCounts", { title, counts });
  const said = page.items.slice(from, from + SAID).map((item) => stem(item.name));
  const rest = page.total - from - said.length;
  const more = rest > 0 ? t("more", { rest }) : "";
  return t(from === 0 ? "listFirst" : "listNext", { title, counts, names: said.join(", "), more });
}

async function goTo(device, path) {
  const page = await listing(path);
  const speak = await speakable(path);
  keep(device, { path, items: page.items, total: page.total, said: SAID, open: null, kind: null, part: 0, offset: 0 });
  return { say: await sayList(path, page, speak), continue: WALK };
}

// Открыть строку списка: папку — зайти, картинку — показать, документ — прочитать, звук — сыграть.
async function openItem(device, walk, item) {
  if (item.folder) return goTo(device, item.address);
  const speak = await speakable(item.address);
  const index = walk.items.findIndex((entry) => entry.address === item.address);
  const shown = { ...walk, open: item.address, kind: item.kind, index, part: 0, offset: 0 };
  if (item.kind === "image") {
    keep(device, shown);
    await screenTry([item.address]);
    return { say: speak ? t("showing", { name: stem(item.name) }) : t("showingBare"), continue: WALK };
  }
  if (item.kind === "video") {
    keep(device, shown);
    const opened = await screenTry([item.address]);
    if (!opened) return { say: t("videoNoScreen"), continue: WALK };
    return { say: speak ? t("playingOnScreen", { name: stem(item.name) }) : t("playingOnScreenBare"), continue: WALK };
  }
  if (item.kind === "audio") {
    const element = await host.files.play(item.address);
    keep(device, shown);
    return { say: speak ? t("playing", { name: stem(item.name) }) : t("playingBare"), play: [element] };
  }
  if (["text", "pdf", "doc"].includes(item.kind)) {
    keep(device, shown);
    return readOn(device, shown, speak);
  }
  keep(device, shown);
  return { say: t("cantRead"), continue: WALK };
}

// Следующий кусок текста: по ~900 знаков, на границе предложения.
async function readOn(device, walk, speak) {
  let { part = 0, offset = 0 } = walk;
  let text;
  try {
    text = await host.files.text(walk.open, { part });
  } catch (error) {
    return { say: t("unreadable", { error: String(error?.message ?? error).slice(0, 200) }), continue: WALK };
  }
  let rest = text.text.slice(offset);
  if (!rest.trim()) {
    if (part + 1 >= text.parts) return { say: t("thatsAll"), continue: WALK };
    part += 1;
    offset = 0;
    text = await host.files.text(walk.open, { part });
    rest = text.text;
  }
  let piece = rest.slice(0, CHUNK);
  if (rest.length > CHUNK) {
    const cut = Math.max(piece.lastIndexOf(". "), piece.lastIndexOf("\n"));
    if (cut > CHUNK / 2) piece = piece.slice(0, cut + 1);
  }
  keep(device, { ...walk, part, offset: offset + piece.length, reading: piece });
  if (!speak) return { say: t("textOnScreen"), continue: WALK };
  const more = offset + piece.length < text.text.length || part + 1 < text.parts;
  return { say: `${piece.trim()}${more ? t("goOn") : ""}`.slice(0, 1000), continue: WALK };
}

// Соседняя вещь того же рода: «следующая» фотография, «предыдущий» документ.
async function step(device, walk, by) {
  if (!walk.open) {
    if (by > 0 && walk.said < walk.total) {
      const page = { items: walk.items, total: walk.total };
      const speak = await speakable(walk.path);
      keep(device, { ...walk, said: walk.said + SAID });
      return { say: speak ? await sayList(walk.path, page, true, walk.said) : t("restOnScreen"), continue: WALK };
    }
    return { say: by > 0 ? t("nothingMore") : t("listStart"), continue: WALK };
  }
  const same = walk.items.filter((item) => !item.folder && (item.kind === walk.kind || walk.kind === null));
  const at = same.findIndex((item) => item.address === walk.open);
  const next = same[at + by];
  if (!next) return { say: by > 0 ? t("last") : t("first"), continue: WALK };
  return openItem(device, walk, next);
}

// ——— Голос ———

export async function folders({ request }) {
  const list = await known();
  const device = deviceOf(request);
  keep(device, { path: null, items: list, total: list.length, said: list.length, open: null, kind: null });
  if (list.length === 0) return t("noFolders");
  return { say: t("folderList", { names: list.map((folder) => folder.name).join(", ") }), continue: WALK };
}

async function folderNamed(name) {
  const list = await known();
  // «Photos from the Holiday»: артикль — не часть имени (and «den Urlaub», «la playa», «les vacances», «o verão»).
  const bare = String(name ?? "").replace(/^(?:the|my|der|die|das|den|dem|meine|meinem|el|la|los|las|mi|mis|le|les|l'|mon|ma|mes|o|a|os|as|meu|minha|ang|mga)\s+/i, "");
  return best(bareName(norm(bare)) || bare, list);
}

export async function openFolder({ name, request }) {
  const folder = await folderNamed(name);
  if (!folder) return t("noFolder", { name });
  return goTo(deviceOf(request), folder.address);
}

// «Покажи фото из отпуска»: папка — среди папок дома, а не нашлась — среди вложенных; первая картинка на экране.
export async function photos({ name, request }) {
  const device = deviceOf(request);
  let folder = await folderNamed(name);
  if (!folder) {
    for (const home of await known()) {
      const found = await host.files.find(home.address, name, { limit: 5 }).catch(() => ({ items: [] }));
      folder = found.items.find((item) => item.folder) ?? null;
      if (folder) break;
    }
  }
  if (!folder) return t("folderNotFound", { name });
  const page = await listing(folder.address);
  keep(device, { path: folder.address, items: page.items, total: page.total, said: SAID, open: null, kind: "image" });
  const first = page.items.find((item) => item.kind === "image");
  const title = titleOf(folder.address, await titles());
  if (!first) return { say: t("noPhotos", { title }), continue: WALK };
  const pictures = page.items.filter((item) => item.kind === "image").length;
  const answer = await openItem(device, walkOf(device), first);
  return { ...answer, say: t("photosFirst", { title, count: pictures, photos: t("photo", { count: pictures }) }) };
}

// Ищет по всем папкам дома (и по укороченному слову: «борща» — «борщ»).
async function findEverywhere(query, within) {
  const roots = within ? [{ address: within }] : await known();
  const hits = [];
  const words = [query];
  const short = norm(query).replace(/[аеиоуыэюяйь]+$/u, "");
  if (short.length >= 3 && short !== norm(query)) words.push(short);
  for (const root of roots) {
    for (const word of words) {
      const found = await host.files.find(root.address, word, { limit: 10 }).catch(() => ({ items: [] }));
      for (const item of found.items) if (!hits.some((hit) => hit.address === item.address)) hits.push(item);
    }
  }
  hits.sort((a, b) => b.score - a.score);
  return hits;
}

export async function find({ query, request }) {
  const device = deviceOf(request);
  const hits = await findEverywhere(query);
  if (hits.length === 0) return t("nothingFound", { query });
  const top = hits[0];
  const path = top.address.split("/").slice(0, -1).join("/");
  const page = await listing(path);
  const walk = { path, items: page.items, total: page.total, said: SAID, open: null, kind: null };
  keep(device, walk);
  const answer = await openItem(device, walk, page.items.find((item) => item.address === top.address) ?? top);
  if (hits.length > 1 && answer.say && (await speakable(top.address))) {
    return { ...answer, say: t("found", { name: stem(top.name), rest: answer.say }).slice(0, 1000) };
  }
  return answer;
}

export async function readFile({ name, request }) {
  const device = deviceOf(request);
  const walk = walkOf(device);
  const here = walk?.items ? best(name, walk.items.filter((item) => !item.folder)) : null;
  if (here) return openItem(device, walk, here);
  return find({ query: name, request });
}

// «Запиши в папку Рецепты блины два яйца стакан муки»: папка — первые слова, имя файла — следующее слово.
export async function write({ rest, request }) {
  const words = String(rest ?? "").trim().split(/\s+/);
  const list = await known();
  // The folder's name is the first one to three words: the take that is most like a folder wins («мои рецепты»).
  let chosen = null;
  for (let take = 1; take <= Math.min(3, words.length - 1); take += 1) {
    const said = words.slice(0, take).join(" ");
    for (const folder of list) {
      const score = likeness(said, folder.name);
      if (score >= 0.75 && (!chosen || score > chosen.score)) chosen = { folder, take, score };
    }
  }
  if (chosen) return writeInto(deviceOf(request), chosen.folder.address, words.slice(chosen.take).join(" "));
  return t("whichFolder");
}

async function writeInto(device, folder, said) {
  const text = String(said ?? "").trim();
  if (!text) return { say: t("whatToWrite"), continue: WALK };
  const parts = text.match(/^(.+?)\s*[:—–-]\s+(.+)$/s);
  const name = capital(parts ? parts[1] : text.split(/\s+/)[0]).slice(0, 60);
  const body = parts ? capital(parts[2]) : capital(text);
  let address = `${folder}/${name}.txt`;
  for (let n = 2; n < 50; n += 1) {
    const there = await host.files.stat(address).then(() => true).catch(() => false);
    if (!there) break;
    address = `${folder}/${name} ${n}.txt`;
  }
  await host.files.write(address, `${body}\n`);
  const page = await listing(folder);
  keep(device, { path: folder, items: page.items, total: page.total, said: SAID, open: address, kind: "text", part: 0, offset: 0 });
  return { say: t("written", { name: nameOf(address).replace(/\.txt$/, ""), folder: titleOf(folder, await titles()) }), continue: WALK };
}

export async function drive({ request }) {
  const attached = await host.files.list(ATTACHED).catch(() => ({ items: [] }));
  const here = attached.items.filter((item) => item.here !== false);
  if (here.length === 0) {
    const offers = await host.bus.call(ATTACHED, "offers", {}).catch(() => ({ offers: [] }));
    if ((offers.offers ?? []).some((offer) => offer.kind === "drive")) {
      return { say: t("driveNotOpen"), continue: { handler: "driveAnswer" } };
    }
    return t("noDrives");
  }
  return goTo(deviceOf(request), here[here.length - 1].address);
}

// Флешку воткнули, колонка свободна: шлюз зовёт это сам (плитка на столе спрашивает тоже).
export function driveFound({ name, offer, request }) {
  host.kv.set(`offer:${deviceOf(request)}`, offer);
  // По-русски имя внутри фразы — со строчной («Подключена флешка»), по-английски оно начинает фразу.
  const label = String(name ?? t("aDrive"));
  const said = host.i18n.locale === "ru" ? label.toLowerCase() : label;
  return { say: t("driveFound", { name: said }), continue: { handler: "driveAnswer" } };
}

// «Да», «yes», «ja» come from the command packs (host.i18n.yes and no, the whole answer or its first word); these are the
// folder's own words for it: «посмотреть», «open», «zeig», «потом», «later», «später».
const YES_MORE = /^(давай|посмотреть|покажи|открой|хочу|можно|please|go ahead|open|show|let s see|do it)(\s|$)/;
const NO_MORE = /^(потом|отмена|не сейчас|не надо|не нужно|later|not now|not yet|cancel|never mind|skip|don t|do not)(\s|$)/;

function firstWord(said) {
  return said.split(" ")[0] ?? "";
}

function saysYes(said) {
  return (
    host.i18n.yes(said) || host.i18n.yes(firstWord(said)) || YES_MORE.test(said) || afterLead(said, wordsNow()?.yes) !== null
  );
}

function saysNo(said) {
  return host.i18n.no(said) || host.i18n.no(firstWord(said)) || NO_MORE.test(said) || afterLead(said, wordsNow()?.no) !== null;
}

export async function driveAnswer({ text, request }) {
  const device = deviceOf(request);
  const said = norm(text);
  const offer = host.kv.get(`offer:${device}`) ?? undefined;
  if (saysNo(said)) {
    await host.bus.call(ATTACHED, "skip", offer ? { offer } : {}).catch(() => null);
    host.kv.delete(`offer:${device}`);
    return t("notOpening");
  }
  if (!saysYes(said)) return { say: t("yesOrNo"), continue: { handler: "driveAnswer" } };
  host.kv.delete(`offer:${device}`);
  try {
    const opened = await host.bus.call(ATTACHED, "look", offer ? { offer } : {});
    const answer = await goTo(device, opened.address);
    return { ...answer, say: t("opened", { rest: answer.say }).slice(0, 1000) };
  } catch (error) {
    return t("notOpened", { error: String(error?.message ?? error).slice(0, 200) });
  }
}

// «Открой все»: фото и видео папки — окнами (до восьми, на месте временных), звук — на колонку очередью.
async function openAll(state, request) {
  const media = (state.items ?? []).filter((item) => SHOWN.includes(item.kind));
  if (media.length === 0) return { say: t("noMedia"), continue: WALK };
  const pictures = media.filter((item) => item.kind !== "audio").slice(0, 8);
  const sounds = media.filter((item) => item.kind === "audio").slice(0, 20);
  const opened = pictures.length ? await screenTry(pictures.map((item) => item.address)) : [];
  const play = [];
  for (const sound of sounds) play.push(await host.files.play(sound.address));
  const parts = [];
  if (opened?.length) parts.push(t("openedWindows", { count: opened.length, windows: t("windows", { count: opened.length }) }));
  if (pictures.length && !opened) parts.push(t("windowsOnlyApp"));
  if (play.length) parts.push(t("playingRecordings", { count: play.length, recordings: t("recordings", { count: play.length }) }));
  const say = capital(`${parts.join(", ")}.`);
  keep(deviceOf(request), { ...state, open: null, kind: null });
  if (play.length) return { say, play };
  return { say, continue: WALK };
}

// Что человек назвал: в открытой папке или среди папок дома («открой документы», стоя в «Фото»); поровну — здешнее.
async function namedThing(state, said, foldersOnly = false) {
  const here = scored(said, state.items.filter((item) => !foldersOnly || item.folder));
  const home = scored(said, await known());
  const top = home && (!here || home.score > here.score) ? home : here;
  return top && top.score >= 0.6 ? top.entry : null;
}

// Фразы самого приложения: пока идёт разговор, всё сказанное приходит в walk, а не в них (живое 14.11: «что в папке
// фото» в разговоре было «Не поняла»).
const LIST_ASK = /^(какие (у меня |есть )?папки|мои папки|что в домашней папке)/;
const FOLDER_ASK = /^(?:что (?:лежит )?в папке|открой папку|покажи папку|зайди в папку|перейди в папку)\s+(.+)$/;
const PHOTOS_ASK = /^покажи (?:фото|фотографии|картинки|снимки) из\s+(.+)$/;
const DRIVE_ASK = /^(что на флешке|открой флешку|покажи флешку|что на диске)/;
// Те же фразы по-английски (norm делает из «what's» — «what s»).
const LIST_ASK_EN = /^(what folders (do i have|are there|have i got)|(show )?my folders|what s in (my|the) home folder)/;
const FOLDER_ASK_EN = /^(?:what s in(?: the)? folder|what is in(?: the)? folder|open(?: the)? folder|show(?: me)?(?: the)? folder|go to(?: the)? folder|go into(?: the)? folder)\s+(.+)$/;
const FOLDER_ASK_EN_AFTER = /^(?:what s in|what is in|open|show(?: me)?|go to|go into)(?: the| my)? (.+) folder$/;
const PHOTOS_ASK_EN = /^show (?:me )?(?:the )?(?:photos|pictures|images|snaps) from\s+(?:the |my )?(.+)$/;
const DRIVE_ASK_EN = /^(what s on the (usb |flash )?(drive|stick)|(open|show) the (usb |flash )?(drive|stick))/;

// Слова в разговоре: «дальше», «назад», «номер три», «открой отпуск», «прочитай», «найди…», «запиши…», «хватит»,
// и фразы приложения: «что в папке документы», «покажи фото из отпуска», «какие у меня папки», «что на флешке».
// Английские слова понимаются всегда, рядом с русскими: «next», «back», «number three», «the third», «read», «stop».
export async function walk({ text, request }) {
  const device = deviceOf(request);
  const state = walkOf(device);
  const said = norm(text);
  if (!state) return folders({ request });
  const words = wordsNow();
  // «Закрой видео», «закрой отпуск» — те окна; просто «закрой», «хватит» — временные окна, и разговор кончен. «Stop»
  // латиницей — так его иногда слышит распознавание.
  const closingOther = command(said, "close");
  const closing =
    said.match(/^(?:закрой|закрыть|убери)(?:\s+(?:окно|окна))?\s*(.*)$/) ??
    said.match(/^(?:close|hide)(?:\s+(?:it|them|the window|the windows|window|windows))?(?:\s+(?:the\s+)?(.*))?$/) ??
    (closingOther !== null ? [said, closingOther] : null);
  if (closing && closing[1]) {
    const closed = await toScreen("close", { window: closing[1] });
    return { say: closed?.closed?.length ? t("closed") : t("noWindow", { name: closing[1] }), continue: WALK };
  }
  // «Всё» — конец, только само по себе: «все три открой» — открыть все (живое 14.11).
  if (
    closing ||
    /^(хватит|стоп|stop|спасибо|пока|отмена|выход)(\s|$)/.test(said) ||
    /^(все|всё)( спасибо)?$/.test(said) ||
    /^(enough|thanks|thank you|bye|goodbye|cancel|exit|quit|that s all|that s it|done|all done|i m done)(\s|$)/.test(said) ||
    command(said, "end") !== null
  ) {
    await toScreen("close", { window: "temporary" });
    return t("ok");
  }
  if (
    /^((открой|покажи|включи) (все|всё)|(все|всё)( \S+)? (открой|покажи|включи))/.test(said) ||
    /^(open|show|play) (them )?(all|everything)(\s|$)/.test(said) ||
    command(said, "all") !== null
  ) {
    return openAll(state, request);
  }
  // «Оставь» — окно того, что открыто сейчас, остаётся, пока его не закроют.
  if (/^(оставь|не закрывай|пусть останется)/.test(said) || /^(keep|leave it|don t close)(\s|$)/.test(said) || command(said, "keep") !== null) {
    const kept = await toScreen("keep", { window: state.open ?? "temporary" });
    return { say: kept?.kept?.length ? t("kept") : t("nothingToKeep"), continue: WALK };
  }
  if (/^(пауза|на паузу|поставь на паузу|останови)/.test(said) || /^(pause|hold on)(\s|$)/.test(said) || command(said, "pause") !== null) {
    const paused = await toScreen("pause", {});
    return { say: paused ? t("paused") : t("nothingPlays"), continue: WALK };
  }
  if (
    /^(продолжи|продолжай|играй|включи снова)/.test(said) ||
    /^(resume|unpause|continue|keep playing|play again)(\s|$)/.test(said) ||
    command(said, "resume") !== null
  ) {
    const resumed = await toScreen("resume", {});
    return { say: resumed ? t("resumed") : t("nothingPaused"), continue: WALK };
  }
  // The packs' stop command («stopp», «basta», «dừng lại») ends the walk too; it comes after the pause, which the packs
  // count as a stop as well.
  if (host.i18n.stop(String(text ?? ""))) {
    await toScreen("close", { window: "temporary" });
    return t("ok");
  }
  if (LIST_ASK.test(said) || LIST_ASK_EN.test(said) || (words && afterLead(said, words.asks.list) === "")) return folders({ request });
  if (DRIVE_ASK.test(said) || DRIVE_ASK_EN.test(said) || (words && afterLead(said, words.asks.drive) === "")) return drive({ request });
  const photosAsked = said.match(PHOTOS_ASK) ?? said.match(PHOTOS_ASK_EN) ?? (words ? [said, asked(said, words.asks.photos)] : null);
  if (photosAsked?.[1]) return photos({ name: photosAsked[1], request });
  const folderAsked =
    said.match(FOLDER_ASK) ?? said.match(FOLDER_ASK_EN) ?? said.match(FOLDER_ASK_EN_AFTER) ?? (words ? [said, asked(said, words.asks.folder)] : null);
  if (folderAsked?.[1]) {
    const folder = await namedThing(state, folderAsked[1], true);
    if (folder) return goTo(device, folder.address);
    return { say: t("noFolder", { name: folderAsked[1] }), continue: WALK };
  }
  if (/^(дальше|следующ|еще|ещё|вперед)/.test(said) || /^(next|more|go on|keep going|forward|carry on|continue reading)(\s|$)/.test(said) || command(said, "next") !== null) {
    if (state.open && ["text", "pdf", "doc"].includes(state.kind)) return readOn(device, state, await speakable(state.open));
    return step(device, state, 1);
  }
  // «Shall I go on?» после куска текста: «yes» («ja», «sí»…) читает дальше.
  if (state.open && ["text", "pdf", "doc"].includes(state.kind) && (/^(yes|yeah|yep|sure|ok|okay|please)(\s|$)/.test(said) || saysYes(said))) {
    return readOn(device, state, await speakable(state.open));
  }
  if (/^(предыдущ|обратно|прошл)/.test(said) || /^(the )?(previous|prev|last one|one before)(\s|$)/.test(said) || command(said, "previous") !== null) {
    return step(device, state, -1);
  }
  if (/^(назад|наверх|выше|вверх|выйди)/.test(said) || /^(back|go back|up|go up|level up|leave|exit folder)(\s|$)/.test(said) || command(said, "back") !== null) {
    if (state.open) {
      keep(device, { ...state, open: null, kind: null });
      const speak = await speakable(state.path);
      return { say: await sayList(state.path, { items: state.items, total: state.total }, speak), continue: WALK };
    }
    if (!state.path) return folders({ request });
    const parts = state.path.split("/");
    const top = state.path === folderOf(state.path);
    if (top) return folders({ request });
    return goTo(device, parts.slice(0, -1).join("/"));
  }
  const readOther = command(said, "read");
  if (/^(прочитай|читай|прочти)/.test(said) || /^read(\s|$)/.test(said) || readOther !== null) {
    const what =
      readOther !== null
        ? bareName(readOther)
        : /^read(\s|$)/.test(said)
          ? said.replace(/^read(?: me| it| out| aloud)?(?:\s+|$)/, "").replace(/^(?:the )?(?:(?:file|document)(?:\s+|$))?/, "")
          : said.replace(/^(прочитай|читай|прочти)\s*/, "").replace(/^(файл|документ)\s*/, "");
    if (!what && state.open) return readOn(device, { ...state, part: 0, offset: 0 }, await speakable(state.open));
    const item = best(what, state.items.filter((entry) => !entry.folder));
    if (item) return openItem(device, state, item);
    return { say: t("whatToRead"), continue: WALK };
  }
  const findOther = command(said, "find");
  if (/^(найди|поищи|ищи)/.test(said) || /^(find|search|look for)(\s|$)/.test(said) || findOther) {
    const query = findOther
      ? bareName(findOther)
      : /^(find|search|look for)(\s|$)/.test(said)
        ? said.replace(/^(?:find|search(?: for)?|look for)(?:\s+|$)(?:the )?/, "")
        : said.replace(/^(найди|поищи|ищи)\s*/, "");
    const hits = await findEverywhere(query, state.path ?? undefined);
    if (hits.length === 0) return { say: t("notFound", { query }), continue: WALK };
    const top = hits[0];
    return find({ query: stem(top.name), request });
  }
  const writeOther = command(said, "write");
  if ((/^(запиши|сохрани)/.test(said) || /^(write|save|note)(\s|$)/.test(said) || writeOther !== null) && state.path) {
    const note =
      writeOther !== null
        ? writeOther
        : /^(write|save|note)(\s|$)/.test(said)
          ? said.replace(/^(?:write(?: down)?|save|note(?: down)?)(?:\s+|$)/, "")
          : said.replace(/^(запиши|сохрани)\s*/, "");
    return writeInto(device, state.path, note);
  }
  if (
    /^(что тут|что здесь|список|повтори)/.test(said) ||
    /^(what s here|what s in here|what is here|list|repeat|say again)(\s|$)/.test(said) ||
    command(said, "here") !== null
  ) {
    const speak = state.path ? await speakable(state.path) : true;
    return { say: state.path ? await sayList(state.path, { items: state.items, total: state.total }, speak) : t("sayFolder"), continue: WALK };
  }
  const number =
    /^(номер|открой|покажи)?\s*\d/.test(said) ||
    /^(номер|первую|вторую|третью|четвертую|пятую|первый|второй|третий)/.test(said) ||
    /^((open|show|play|read) )?(number|no) ?\d/.test(said) ||
    /^((open|show|play|read) )?number /.test(said) ||
    /^((open|show|play|read) )?(the )?(first|second|third|fourth|fifth|sixth|seventh|eighth|ninth|tenth)( one)?$/.test(said)
      ? numberIn(said)
      : numberOther(said);
  if (number && state.items[number - 1]) return openItem(device, state, state.items[number - 1]);
  // «Открой фото» — это папка «Фото»: слово рода снимается, только если за ним есть имя («открой фото 3»).
  const openOther = command(said, "open");
  const english = /^(open|show|go to|go into|play)(\s|$)/.test(said);
  const named =
    openOther !== null && openOther !== ""
      ? openOther
      : english
        ? said.replace(/^(?:open|show me|show|go to|go into|play)(?:\s+|$)(?:the )?/, "")
        : said.replace(/^(открой|покажи|зайди в|включи|давай)\s*/, "");
  const bare =
    openOther !== null && openOther !== ""
      ? bareName(named)
      : english
        ? named.replace(/^(?:folder|file|photo|picture|video|document)\s+/, "")
        : named.replace(/^(папку|файл|фото)\s+/, "");
  const item = (await namedThing(state, bare)) ?? (bare !== named ? await namedThing(state, named) : null);
  if (item) return openItem(device, state, item);
  return { say: t("notUnderstood"), continue: WALK };
}

// A number in the home's language when Russian and English patterns found none: «Nummer drei», «número tres»,
// «üç numara», «öffne die dritte»; a Russian or English home is left as it was.
function numberOther(said) {
  const words = wordsNow();
  if (!words) return null;
  const rest = command(said, "number") ?? command(said, "open") ?? said;
  if (rest.split(" ").length > 3) return null;
  const counted = numberIn(rest);
  if (counted === null) return null;
  // Not a name that holds a number word («Urlaub 2019»): only the number, maybe with «the» or a kind word.
  return /^\d+$/.test(rest) || rest.split(" ").length <= 2 || command(said, "number") !== null ? counted : null;
}

// ——— Карточка на столе ———

function rowsOf(text) {
  const rows = [];
  for (const paragraph of String(text ?? "").split("\n")) {
    let rest = paragraph.trim();
    while (rest && rows.length < 50) {
      rows.push({ text: rest.slice(0, 200) });
      rest = rest.slice(200);
    }
  }
  return rows;
}

const KINDS = ["folder", "image", "text", "pdf", "doc", "audio", "video", "other"];

export async function card() {
  const device = host.kv.get("last");
  const state = device ? walkOf(device) : null;
  if (!state || !state.path) {
    const list = await known();
    return {
      cap: t("cardHint"),
      rows: list.map((folder) => ({ text: folder.name, value: t("kind_folder"), tap: "cardOpen", with: { address: folder.address } })),
      empty: t("noFolders"),
      say: t("homeFolders"),
    };
  }
  const where = crumbs(state.open ? state.open : state.path, await titles());
  if (state.open && state.kind === "image") {
    const pictures = state.items.filter((item) => item.kind === "image");
    const at = pictures.findIndex((item) => item.address === state.open);
    return {
      cap: t("position", { where, at: at + 1, total: pictures.length }),
      picture: { address: state.open, caption: stem(nameOf(state.open)) },
      buttons: [
        { text: t("back"), tap: "cardUp" },
        { text: t("previous"), tap: "cardPrev" },
        { text: t("next"), tap: "cardNext" },
      ],
    };
  }
  if (state.open && ["text", "pdf", "doc"].includes(state.kind)) {
    let shown = state.reading;
    if (!shown) {
      shown = await host.files.text(state.open, { part: 0 }).then((text) => text.text).catch((error) => String(error?.message ?? error));
    }
    return {
      cap: where,
      rows: rowsOf(shown),
      buttons: [
        { text: t("back"), tap: "cardUp" },
        { text: t("onward"), tap: "cardNext" },
      ],
    };
  }
  return {
    cap: `${where} · ${state.total} ${t("things", { count: state.total })}`,
    rows: state.items.slice(0, 50).map((item) => ({
      text: item.name.slice(0, 200),
      value: KINDS.includes(item.kind) ? t(`kind_${item.kind}`) : "",
      tap: "cardOpen",
      with: { address: item.address },
    })),
    buttons: [{ text: t("up"), tap: "cardUp" }],
    empty: t("emptyCard"),
  };
}

function panelDevice() {
  return host.kv.get("last") ?? "panel";
}

export async function cardOpen({ address }) {
  const device = panelDevice();
  const state = walkOf(device) ?? { items: [], path: null };
  const item = state.items.find((entry) => entry.address === address) ?? (await known()).find((entry) => entry.address === address);
  if (!item) return card();
  if (item.folder) await goTo(device, item.address);
  else await openItem(device, state, item);
  return card();
}

export async function cardUp() {
  await walk({ text: "назад", request: { device: panelDevice() } });
  return card();
}

export async function cardNext() {
  await walk({ text: "дальше", request: { device: panelDevice() } });
  return card();
}

export async function cardPrev() {
  await walk({ text: "предыдущая", request: { device: panelDevice() } });
  return card();
}

// ——— Инструменты «Мозга» ———

export async function toolFind({ query, folder }) {
  const hits = await findEverywhere(String(query ?? ""), folder);
  return hits.slice(0, 10).map((hit) => ({ address: hit.address, name: hit.name, kind: hit.kind }));
}

export async function toolOpen({ address, request }) {
  if (!address) return (await known()).map((folder) => ({ address: folder.address, name: folder.name }));
  const device = panelDevice();
  const stat = await host.files.stat(address);
  if (stat.folder) {
    await goTo(device, address);
    const state = walkOf(device);
    return { address, total: state.total, items: state.items.slice(0, 50).map((item) => ({ name: item.name, kind: item.kind, address: item.address })) };
  }
  const path = address.split("/").slice(0, -1).join("/");
  const page = await listing(path);
  keep(device, { path, items: page.items, total: page.total, said: SAID, open: address, kind: stat.kind, part: 0, offset: 0 });
  // Звук по слову колонке — на колонку (её плеер, «Алиса, пауза» и «стоп» — её же); в пульте — окном.
  if (stat.kind === "audio" && request?.station) return playOnStation(address);
  if (SHOWN.includes(stat.kind)) {
    const opened = await screenTry([address]);
    if (opened) return { address, kind: stat.kind, shown: "в окне на экране компьютера", window: opened[0]?.id };
  }
  return { address, kind: stat.kind, shown: "на карточке на столе" };
}

// Звук из папки — колонке: ответ инструмента с `play` шлюз включает в её ответе.
async function playOnStation(address) {
  const element = await host.files.play(address);
  const speak = await speakable(address);
  return { play: [element], say: speak ? t("playing", { name: element.title }) : t("playingBare") };
}

// Инструмент folder_show: фото, видео и звук окнами на экране компьютера, каждое — своим окном.
export async function toolShow({ addresses, add }) {
  const list = (Array.isArray(addresses) ? addresses : [addresses]).map((one) => String(one ?? "")).filter(Boolean);
  if (list.length === 0) return { opened: [], note: "Нет адресов: найди их через folder_find или folder_open" };
  const opened = await onScreen(list.slice(0, 8), add === true);
  return { opened: opened.map((window) => ({ window: window.id, title: window.title, kind: window.kind })) };
}

// Инструмент folder_play: видео или звук домашней папки в окне — играть, пауза, продолжить, стоп (окно закрывается).
export async function toolPlay({ address, action = "play", request }) {
  const at = String(address ?? "");
  const station = request?.station === true;
  if (action === "play") {
    if (!at) return { error: "Нужен адрес files/home/… видео или звука" };
    const stat = await host.files.stat(at);
    // Звук по слову колонке — на колонке; видео и звук из пульта — окном на экране компьютера.
    if (stat.kind === "audio" && station) return playOnStation(at);
    const opened = await onScreen([at], false);
    return { playing: opened.map((window) => ({ window: window.id, title: window.title, kind: window.kind })) };
  }
  const handle = { pause: "pause", resume: "resume", stop: "close" }[action];
  if (!handle) return { error: "action — play, pause, resume или stop" };
  // Сперва окна на экране; ничего там не играет, а слово — колонке, — её плеер.
  const target = at || (handle === "close" ? "temporary" : undefined);
  const done = await toScreen(handle, target ? { window: target } : {});
  const touched = done && (done.paused ?? done.resumed ?? done.closed ?? []).length > 0;
  if (touched) return done;
  if (station) return { player: action };
  return { error: "Ни окна с видео или звуком, ни колонки рядом: останавливать нечего" };
}

export async function toolRead({ address, part }) {
  return host.files.text(address, { part: Number(part ?? 0) || 0 });
}

export async function toolWrite({ folder, name, text }) {
  const result = await writeInto(panelDevice(), String(folder), `${String(name ?? t("note"))}: ${String(text ?? "")}`);
  return result.say ?? t("saved");
}
