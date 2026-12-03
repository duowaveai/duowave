// SDK пульта для плагинов — типы для авторов panel.js (docs/plans/plugins.md, этап 5; реализация —
// panel/src/sdk/index.tsx). Модуль плагина — ES-модуль, который пульт загружает с шлюза
// (/panel-plugins/<id>/<версия>/panel.js), пока плагин включён. «preact», «preact/hooks», «preact/jsx-runtime» и
// «@duowave/panel-sdk» ведут к копиям пульта (import map): свою копию Preact плагин не везёт.
//
//   import { h } from "preact";
//   import { useEffect, useState } from "preact/hooks";
//   import { definePlugin, useApi, Card, Note } from "@duowave/panel-sdk";
//
//   function Stations() {
//     const api = useApi("radio");                         // id своего пакета
//     const [data, setData] = useState(null);
//     useEffect(() => { api.call("panelStations").then(setData); }, [api]);
//     return h(Card, { title: "Радио" }, h(Note, null, data ? `${data.stations.length} станций` : "…"));
//   }
//   export default definePlugin({ id: "radio", slots: { "home.cards": [{ id: "stations", Component: Stations }] } });
//
// В манифесте: "contributes": { "panel": { "slots": ["home.cards"], "calls": ["panelStations"] } } — calls: функции
// backend.js, которые пульт плагина может звать (POST /api/v1/packages/<id>/call/<функция>, право use:plugins).
// Стили — panel.css рядом, только через токены темы (var(--accent), var(--text) …). `?safe=1` в адресе пульта — без
// плагинов.
//
// Окошко (Host API 2, docs/plans/bus.md, «Окошки»): panel.js любого приложения работает
// в изолированном фрейме (/panel/frame.html: sandbox allow-scripts, connect-src 'none') — тот же SDK, но всё, что
// выходит за окошко, идёт мостом пульта: useApi, useFile, useMedia, ask, usePanelState().go, useMidi, readMidiFile, useTask. Ни входа
// человека, ни localStorage пульта, ни fetch у окошка нет; useLive() не видит запросов людей. Разделы и вклады в
// desk.widgets, home.cards, house.tabs пульт рисует окошками; другие слоты окошку недоступны. Виджет, который только
// показывает строки и кнопки, лучше сделать карточкой (docs/plugins/cards.md): её рисует сам пульт, без кода.

declare module "@duowave/panel-sdk" {
    import type { ComponentChildren, FunctionComponent } from "preact";

    /** Значок раздела или вкладки: компонент Preact со свойством size. */
    export type Icon = FunctionComponent<{ size?: number }>;

    /** Раздел пульта: своя страница в навигации. */
    export interface SectionDef {
        id: string;
        title: string;
        icon: Icon;
        Screen: FunctionComponent;
        /** Право из /auth/me, без которого раздела не видно. */
        permission?: string;
        /** Порядок в навигации: меньше — раньше. */
        order?: number;
        /** main — на панели вкладок, more — в «Ещё», link — без ячейки в доке: окно, которое открывает виджет (`go`). */
        nav?: "main" | "more" | "link";
    }

    /**
     * Вклад в слот: desk.widgets — виджеты стола (docs/plans/desk.md), home.cards — карточка на столе большим
     * виджетом в своей рамке, header.actions — кнопки шапки, house.tabs — вкладки «Дома», say.extras — дополнения
     * окна «Сказать».
     *
     *   slots: { "desk.widgets": [{ id: "now", title: "Погода", icon: icons.weather, size: "small", initial: true,
     *                               source: "плагин", Component: Weather }] }
     *
     * Виджет рисует только содержимое: рамку с названием, значком, источником и меню «…» даёт стол. Крупное число —
     * класс `w-big`, строки — `w-rows` > `w-row`, подпись — `w-cap`, плитка дня — `w-day`, кнопка — `w-btn`.
     */
    export interface SlotContribution {
        id: string;
        Component: FunctionComponent<Record<string, unknown>>;
        order?: number;
        permission?: string;
        /** Для house.tabs и desk.widgets: подпись и значок. */
        title?: string;
        icon?: Icon;
        /** desk.widgets: маленький (на телефоне по два в ряд) или большой (во всю ширину); по умолчанию маленький. */
        size?: "small" | "large";
        /** desk.widgets: подпись источника в шапке — «плагин», «колонка»… */
        source?: string;
        /** desk.widgets: стоит на столе сразу; без него — его ставят из «+». */
        initial?: boolean;
        /** desk.widgets: для каких ролей пульта; без него — для обеих. */
        roles?: Array<"gateway" | "helper">;
        /** desk.widgets: виджет рисует свою рамку сам (класс `widget` на корне). */
        bare?: boolean;
        /**
         * desk.widgets: стоит прямо под колонкой (сценой стола), во всю её ширину, пока человек его не передвинет; на
         * телефоне — первым после сцены, без колонки — под первыми шагами. Для главного виджета приложения («Лента»).
         */
        under?: boolean;
    }

    /** Тема — данные (docs/design/glass/THEMES.md): чего нет, берётся у «Минимала». */
    export interface Theme {
        id: string;
        title: string;
        about?: string;
        modes?: { dark: string; light: string };
        palette: { dark: Record<string, string>; light: Record<string, string> };
        /** Вид, который тема советует: стол и док или боковая панель ('tabbar' — стол); выбирает человек. */
        layout?: "desk" | "tabbar" | "sidebar";
        density?: number;
        font?: string;
        radius?: { panel: number; large: number; bar: number };
    }

    export interface PanelPlugin {
        id: string;
        sections?: SectionDef[];
        slots?: Record<string, SlotContribution[]>;
        themes?: Theme[];
    }

    /** Описание плагина: модуль отдаёт его по умолчанию. Регистрирует пульт — под id пакета. */
    export function definePlugin(plugin: PanelPlugin): PanelPlugin;

    /** Бэкенд своего плагина: функции из contributes.panel.calls; права проверяет шлюз. */
    export function useApi(pluginId: string): { call<T = unknown>(fn: string, input?: unknown): Promise<T> };

    /**
     * Картинка своего плагина (`host.files.download`, право `files`) для `<img src>`: шлюз отдаёт её только с ключом
     * пульта, открытой ссылки нет. Пока не пришла или её нет — null. Host API 1.2.
     *
     *   const src = useFile("today.png");
     *   return src ? h("img", { src, alt: "Картинка дня", class: "w-big" }) : h(Note, null, "…");
     */
    export function useFile(name: string): string | null;

    /**
     * Видео, звук или фото своей папки (`files/app/<id>/…`; программа приложения пишет её сама — `DUOWAVE_APP_FILES`)
     * для `<video src>` / `<audio src>` / `<img src>` окошка — адрес движка показа шлюза `/media/v/<ключ>`: файл с
     * диска с перемоткой, целиком в память не грузится, тип — по содержимому, ничего, что браузер запустит. Ключ — за
     * это приложение (проверяет шина), на шесть часов, на один файл; папку чужого приложения он не открывает. Пока
     * адреса нет — null. Только в окошке поставленного приложения: у черновика своей папки нет. `?size=<точек>` к
     * адресу — фото меньше или кадр-обложка видео.
     *
     *   const src = useMedia("episodes/kompas-01.mp4");
     *   return src ? h("video", { src, controls: true, playsInline: true }) : h(Note, null, "…");
     */
    export function useMedia(name: string | null | undefined): string | null;

    /** То же без хука: адрес файла своей папки — для смены ролика в плеере, списка серий. */
    export function mediaUrl(name: string): Promise<string>;

    /**
     * Свой файл — в просмотрщике пульта, поверх всего пульта: фото во весь экран и листать, видео с перемоткой и во
     * весь экран, звук. Пути своей папки (`episodes/01.mp4`) или адреса папок дома по связи приложения
     * (`files/home/Photos/кот.jpg` — за того, кто смотрит); `{ path, title }` — со своим названием в шапке вместо имени
     * файла. Несколько — листаются, `start` — с какого; `at` — с какой секунды играть. Ответ — когда человек закрыл:
     * на какой вещи (`index`) и на какой секунде (`at`, null — не играло), чтобы свой плеер продолжил оттуда. Свой
     * плеер окна остаётся своим — это его «во весь экран».
     *
     *   const closed = await openMedia({ path: episode.file, title: "«Компас», серия 7" }, { at: video.currentTime });
     *   if (closed.at != null) video.currentTime = closed.at;
     */
    export function openMedia(
        what: MediaWhat | MediaWhat[],
        options?: { start?: number; at?: number },
    ): Promise<{ index: number; at: number | null }>;

    /** Что открыть в просмотрщике: путь своей папки или адрес `files/…`, или он же со своим названием. */
    export type MediaWhat = string | { path: string; title?: string };

    /**
     * 3D-модель `.glb` своей папки (`models/stand/model.glb`) или папки дома по связи (`files/home/…`) — общий
     * 3D-просмотр пульта, тот же, что у детали карточки `model3d` и у просмотрщика: крутить пальцем или мышью,
     * приближать, сама поворачивается, пока не тронули. Своей сети у окошка нет — байты модели (до 20 МБ) приносит
     * пульт. `poster` — картинка своей папки, пока модель грузится и где 3D нет; `expand` (по умолчанию да) — кнопка
     * «⤢», открывает модель в просмотрщике пульта; `height` — высота, CSS (по умолчанию квадрат по ширине).
     *
     *   <Model3D name="models/stand/model.glb" poster="models/stand/views.png" caption="Подставка" />
     */
    export const Model3D: FunctionComponent<{ name: string; poster?: string; caption?: string; expand?: boolean; height?: string }>;

    /**
     * «Поделиться» файлом своей папки и текстом к посту. Окошко наружу не ходит: пульт показывает своё окно — системное
     * меню «Поделиться» телефона, «Сохранить в «Видео»» (копия в папку дома), «Скачать», «Скопировать текст» и
     * страницы загрузки площадок (ТикТок, Reels, Shorts, Telegram, ВКонтакте — адреса из списка пульта). Отправку
     * начинает человек — отдельного «да» нет; журнал приложения помнит, что и куда ушло. Ответ — куда ушло; null —
     * человек закрыл окно. Только у поставленного приложения.
     *
     *   await share({ file: "share/kompas-01.mp4", text: "Компас, серия 1. Пиши в комментариях: ① или ②" });
     */
    export function share(what: { file?: string; text?: string; title?: string }): Promise<{ where: string | null; saved?: string | null }>;

    /**
     * Запись своим голосом: пульт открывает микрофон и своё окно записи (с текстом, который читать), окошко микрофона
     * не получает. Запись — WAV в своей папке (`recordings/<время>.wav`); ответ — её путь и длина. Человек закрыл
     * окно — ошибка «запись отменена». Микрофон браузер даёт только на localhost и по HTTPS.
     */
    export function record(options?: { title?: string; text?: string; maxSeconds?: number }): Promise<{ file: string; seconds: number }>;

    /** Связь шины, которую приложение просит в манифесте: `words` — словами для человека. */
    export interface AppRight {
        right: string;
        words: string;
        allowed: boolean;
    }

    /** Какие связи приложение просит и сколько ещё ждут «да» (`pending`). */
    export function rights(): Promise<{ asked: AppRight[]; pending: number }>;

    /**
     * Все неразрешённые связи — одним листом пульта: «„Лента“ просит: модель, голос, сообщения…», «Разрешить всё» /
     * «Не сейчас». Ответ — что стало; разрешает администратор пульта (у другого — ошибка словами).
     *
     *   const { pending } = await rights();
     *   if (pending) await askRights();
     */
    export function askRights(): Promise<{ asked: AppRight[]; pending: number }>;

    /**
     * Записать свои настройки из окна — как в окне настроек приложения: только ключи из `settings` манифеста, тайные — в
     * сейф шлюза, остальные настройки не трогаются. Администратор пульта; у другого — ошибка.
     *
     *   await saveSettings({ elevenlabsKey: key });
     */
    export function saveSettings(values: Record<string, unknown>): Promise<boolean>;

    /**
     * Картинка из домашней папки DuoWave по адресу (`files/home/Photos/лето.jpg`) для `<img src>` — уменьшенной (`size` —
     * длинная сторона, до 2048, по умолчанию 960). Шлюз проверяет связь приложения с папкой (`call:files/home/Photos/*`)
     * и права того, кто смотрит; код сами байты не видит. Пока не пришла или её нет — null.
     *
     *   const src = useFolderFile("files/home/Photos/Отпуск/1.jpg", { size: 320 });
     */
    export function useFolderFile(address: string, options?: { size?: number }): string | null;

    /**
     * Тексты приложения по языкам (docs/plans/i18n.md): по коду языка — по ключу строка с `{параметрами}` или формы
     * числа (`{ one, few, many, other }` по `params.count`).
     */
    export type AppMessages = Record<string, Record<string, string | { zero?: string; one?: string; two?: string; few?: string; many?: string; other?: string }>>;

    /** Язык пульта сейчас — код BCP 47 (`ru`, `en`…); человек сменил язык — перерисовка. */
    export function useLocale(): string;

    /**
     * `t(key, params)` на языке пульта; нет текста на нём — английский, затем русский, затем любой, затем сам ключ.
     *
     *   const T = { ru: { hello: "Привет, {name}" }, en: { hello: "Hello, {name}" } };
     *   const t = useT(T);
     *   return h(Card, { title: t("hello", { name }) });
     */
    export function useT(messages: AppMessages): (key: string, params?: Record<string, string | number>) => string;

    /** То же без хука: для подписей разделов и виджетов в `definePlugin`. */
    export function t(messages: AppMessages, key: string, params?: Record<string, string | number>): string;

    /** Одно значение по языку пульта: `pick({ ru: "Станции", en: "Stations" })`. */
    export function pick<T>(variants: Partial<Record<string, T>>): T | undefined;

    /** Значения настроек своего плагина (меняет их администратор в окне плагина). */
    export function useSettings(pluginId: string): Record<string, unknown>;

    /**
     * Номер перемены своего плагина (перечитать своё) и переход в раздел пульта. Растёт с переменами его пакета — его
     * данные (`host.kv`), настройки, включение — не чаще раза в 5 с; не с каждой переменой в пульте.
     */
    export function usePanelState(): { version: number; go(section: string, tab?: string, item?: string): void };

    /** Есть ли у вошедшего право. */
    export function can(permission: string): boolean;

    /** Запрос к колонке из живого канала: от первого звука до последнего слова ответа. Слова — тому, у кого журнал. */
    export interface RequestView {
        id: string;
        device: string;
        kind: "voice" | "text" | "say";
        status: "active" | "answered" | "silent" | "cancelled" | "failed";
        startedAt: string;
        ms?: number;
        text?: string;
        answer?: string;
        capability?: string;
    }

    /** Живой канал пульта, только чтение: открыт ли он, запросы к колонкам (новые сначала), как колонки слышно. */
    export function useLive(): {
        connected: boolean;
        requests: RequestView[];
        presence: Record<string, { device: string; state: "voice" | "alive" | "reconnecting" | "offline"; since: string }>;
    };

    /** Выбранная колонка, только чтение: устройство, имя, на связи ли, режим и роль пульта. */
    export function useStation(): {
        device: string | null;
        name: string;
        online: boolean;
        mode: "relay" | "gateway" | "own" | null;
        role: "gateway" | "helper";
    };

    /** Значки пульта: для шапки виджета (icon) и раздела. */
    export const icons: Record<"weather" | "music" | "timer" | "list" | "coins" | "globe" | "heart" | "speaker" | "sparkle" | "package", Icon>;

    export const Card: FunctionComponent<{ title?: string; meta?: string; children?: ComponentChildren }>;
    export const Note: FunctionComponent<{ tone?: "meta" | "warning" | "error"; children?: ComponentChildren }>;
    export const Pill: FunctionComponent<{ tone?: "own" | "yandex" | "agent" | "off"; children?: ComponentChildren }>;
    export const Action: FunctionComponent<{
        label: string;
        tone?: "off" | "on" | "yandex";
        busy?: boolean;
        disabled?: boolean;
        onClick: () => void;
    }>;
    export const Switch: FunctionComponent<{ on: boolean; label: string; disabled?: boolean; onChange: (on: boolean) => void }>;
    export const Sheet: FunctionComponent<{ title: string; about?: string; onClose: () => void; children?: ComponentChildren }>;
    /**
     * A question before something that cannot be undone, in the panel's own sheet (window.confirm shows nothing in the
     * desktop app): true for the confirming button, false for «Отмена», Esc or a tap outside. `danger` paints the button
     * red and puts the focus on «Отмена». Example: `if (!(await ask({ title: 'Удалить?', ok: 'Удалить', danger: true }))) return;`
     */
    export function ask(options: string | { title: string; text?: string; ok?: string; cancel?: string; danger?: boolean }): Promise<boolean>;

    // ── MIDI-клавиатура (связь `listen:device/midi`, только в окошке; docs/plans/midi.md) ──
    //
    //   const midi = useMidi();
    //   const synth = useSynth();
    //   useEffect(() => midi.on((e) => {
    //     if (e.type === "on") synth.down(e.note, e.velocity);
    //     if (e.type === "off") synth.up(e.note);
    //     if (e.type === "pedal") synth.pedal(e.down);
    //   }), [midi, synth]);
    //   return h(PianoKeys, { from: 48, to: 72, next: [60], onDown: (n) => midi.press(n), onUp: (n) => midi.release(n) });

    export type MidiState = "connecting" | "ready" | "nodevice" | "browser" | "off" | "example";

    /** Что сыграли. `from` — клавиатура или клавиша на экране (`press`). */
    export interface MidiEvent {
        type: "on" | "off" | "pedal" | "cc" | "bend" | "program" | "pressure" | "touch";
        note?: number;
        velocity?: number;
        /** 1–16. */
        channel: number;
        control?: number;
        value?: number;
        /** Педаль нажата. */
        down?: boolean;
        /** Время шлюза или браузера, мс: для ритма. */
        at: number;
        from: "keyboard" | "screen";
    }

    export interface MidiPort {
        id: string;
        name: string;
    }

    /**
     * MIDI-клавиатура своего приложения. Клавиатуру слышит шлюз на компьютере — в приложении DuoWave, в любом браузере
     * и с планшета дома; ноты — только этой странице, пока она открыта. В предпросмотре черновика — пример
     * (`state: "example"`): клавиатура на экране, без устройства. Шлюз без клавиатуры, а браузер — Chromium на
     * `localhost` или https — `state: "browser"`: кнопка «Подключить через браузер» зовёт `useBrowser()` по нажатию.
     * Когда не `ready`, `why` говорит, что сделать.
     */
    export function useMidi(): {
        state: MidiState;
        via: "gateway" | "browser" | "example";
        why: string | null;
        inputs: MidiPort[];
        outputs: MidiPort[];
        input: MidiPort | null;
        output: MidiPort | null;
        choose(id: string): void;
        /** Слушать события; отдаёт «перестать» — удобно вернуть из useEffect. */
        on(handler: (event: MidiEvent) => void): () => void;
        /** Клавиша на экране — как с клавиатуры. */
        press(note: number, velocity?: number): void;
        release(note: number): void;
        /** В клавиатуру: `{ type: "on", note, velocity }`, `{ type: "cc", control, value }`. SysEx — нет. */
        send(event: Partial<MidiEvent> & { type: MidiEvent["type"] }): void;
        /** Мелодия на клавиатуру со своим звуком: `[нота, сила, начало мс, длина мс]`, до 2000 нот и 10 минут. */
        play(notes: Array<[number, number, number, number]>, options?: { id?: string }): void;
        stop(): void;
        useBrowser(): Promise<void>;
        browserPossible: boolean;
        /** До шлюза, мс; null — не знаем. */
        delayMs: number | null;
    };

    /**
     * Звук пульта — простой «рояль» на Web Audio, один на страницу. Браузеры включают звук только после клика или
     * касания, а нажатие на MIDI-клавиатуре таким не считается: пока `needsTap`, покажите «Начать» (`start()`).
     * `playAll` играет `[нота, начало, длина]` в долях по часам звука — ровно, даже в фоне.
     */
    export function useSynth(): {
        needsTap: boolean;
        supported: boolean;
        start(): Promise<void>;
        down(note: number, velocity?: number): void;
        up(note: number): void;
        pedal(on: boolean): void;
        playAll(
            notes: Array<[number, number, number]>,
            options?: { tempo?: number; velocity?: number; onNote?: (i: number) => void; onEnd?: () => void },
        ): void;
        stop(): void;
        /** Сколько звук идёт до динамика, мс, если браузер говорит; больше 80 — скорее Bluetooth: предупредите. */
        delayMs: number | null;
    };

    /** Клавиатура на экране: 48–72 — 25 клавиш, 36–84 — 49, 36–96 — 61, 21–108 — 88. */
    export const PianoKeys: FunctionComponent<{
        from: number;
        to: number;
        next?: number[];
        down?: number[];
        wrong?: number[];
        names?: boolean;
        onDown?: (note: number) => void;
        onUp?: (note: number) => void;
        height?: number;
    }>;

    export interface MidiTrack {
        index: number;
        name?: string;
        drums: boolean;
        notes: number;
        /** Верхний голос дорожки: `[нота, начало, длина]` в долях. */
        melody: Array<[number, number, number]>;
    }

    /**
     * Файл `.mid` (до 256 КБ) — дорожки с мелодиями; читает шлюз, файл нигде не хранится. Ошибка — словами. `null`
     * там, где читать некому: на витрине сайта (веб-хозяин, panel/src/web-host) шлюза нет — спрячьте кнопку файла.
     */
    export const readMidiFile: ((file: Blob) => Promise<{ tempo: number; meter: [number, number]; tracks: MidiTrack[] }>) | null;

    /**
     * Долгая задача приложения (docs/plugins/AUTHORING.md, «Долгие задачи»): работа дольше, чем ждёт вызов функции, —
     * минуты, а не секунды. Начинает её программа приложения (Host API), окно видит ход и просит отменить.
     */
    export interface Task {
        id: string;
        /** Что делается, словами для человека: «Снимаю серию 3». */
        title: string;
        /**
         * running — идёт; done — готова (`result`); failed — не получилась (`error`); cancelled — отменена человеком;
         * interrupted — прервалась не по его слову: шлюз перезапустился, приложение упало или замолчало (`error`).
         * Прерванную задачу никто не продолжит сам: решает приложение — предложить начать заново.
         */
        state: "running" | "done" | "failed" | "cancelled" | "interrupted";
        /** 0–100; нет — приложение пока не знает. */
        percent?: number;
        /** Что делается сейчас: «Озвучка». */
        text: string;
        /** Что дала готовая задача: JSON до 64 КБ. Большое — файлом в своей папке, здесь — его имя. */
        result?: unknown;
        error?: string;
        /** «Отменить» нажато, приложение ещё не остановилось (до 30 с — потом задачу закроет шлюз). */
        cancelRequested: boolean;
        /** Мс от эпохи, часы шлюза. */
        startedAt: number;
        updatedAt: number;
        endedAt?: number;
    }

    /**
     * Ход и отмена своей задачи. `useTask(id)` — задача с этим id (его вернула функция бэкенда, которая её начала);
     * `useTask()` — та, что идёт сейчас, а нет такой — последняя. `tasks` — все свои: что идёт — первым, потом новые;
     * законченные шлюз хранит сутки. `ready` — пульт уже прочитал задачи: до того `task` — null. Окно перерисуется
     * с каждой переменой (ход — не чаще двух раз в секунду). `cancel()` просит приложение остановиться: задача
     * станет cancelled, когда оно остановится.
     *
     *   const api = useApi("feed");
     *   const { task, cancel } = useTask();
     *   if (task?.state === "running")
     *     return h("div", null, `${task.title}: ${task.percent ?? 0}% — ${task.text}`,
     *              h(Action, { label: "Отменить", onClick: cancel }));
     *   return h(Action, { label: "Снять серию", onClick: () => api.call("film", {}) });
     */
    export function useTask(id?: string): { task: Task | null; tasks: Task[]; ready: boolean; cancel(): Promise<void> };

    /** Мелодия дорожки с нуля: `[нота, начало, длина]` в долях. */
    export function melodyOf(track: MidiTrack): Array<[number, number, number]>;

    /** `noteName(60)` → «до первой октавы»; `noteName(60, true)` → «до». */
    export function noteName(note: number, short?: boolean): string;
}
