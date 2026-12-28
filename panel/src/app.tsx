import { useEffect, useRef, useState } from 'preact/hooks';

import { AccessCatalog, ApiError, Health, MovedGateway, SessionSnapshot, Station, UnsupportedEntry, api, can, sessionStore } from './api';
import { noteAvailability } from './availability';
import { tr } from './i18n';
import { settingsPlace } from './builtin';
import { useLive, useStationLive } from './live';
import { inPhoneApp } from './phone-app';
import { Reach, isReachable, reachOf } from './presence';
import { AuthScreen } from './screens/auth';
import { tripOfHome } from './screens/trip-of-home';
import { SaySheet } from './screens/say';
import { ConnectSheet } from './screens/connect';
import { OPEN_ONBOARDING, Onboarding, onboardingPending, openOnboarding } from './screens/onboarding';
import { SetupBanner, SetupSheet, StationsPicker, needsSetup } from './screens/stations';
import { DebugState, PanelContext, PanelState } from './shell/context';
import { Place, hashOf, lastPlace, normalizePlace, parsePlace, rememberPlace, writePlace } from './shell/links';
import { flushPanelMemory, loadPanelMemory } from './shell/memory';
import { WorkshopEntryButton, pluginOfSection } from './shell/workshop-entry';
import { SearchPalette, SearchPlace, searchPlaces, useSearchKey, useTalkKey } from './shell/search';
import { MenuAppsRunner, PageComes } from './shell/app-rows';
import { RESERVED } from './shell/addresses';
import { keptTitle, usePartsNow } from './shell/menu-apps';
import { sectionAt, useSections, type SectionDef } from './shell/sections';
import { homeWindowKey, roleOf } from './shell/role';
import { noteHomeDevicesNews, notePluggedNews } from './home-devices';
import { noteHomeJoinNews } from './home-join';
import { JoinRequests } from './screens/home-join';
import { OneShell, PanelDock, TopEnd, TopFace } from './shell/one-shell';
import { TopTitle } from './kit/frame';
import { Note } from './kit/parts';
import { closeQuick, useFace } from './face/state';
import { PersonaQuick } from './screens/persona-quick';
import { CanWindow, LanguageWindow } from './screens/quick-settings';
import { CubeWindow } from './screens/cube';
import { WorkshopScreen } from './screens/workshop';
import { FittingWindow, WorkshopWindow } from './screens/workshop-window';
import { SettingsWindow } from './screens/set/window';
import { ChatsDrawer } from './screens/projects';
import { closeCube, openCube, useCube } from './shell/cube';
import { closeChatsList, openChatsList, useChatsList } from './shell/chats-list';
import { onSearchOpen } from './shell/search-open';
import { DeviceWindowHost } from './screens/device-window';
import { DeviceMark, HubAwayNotice, HubChatPage } from './shell/device-mark';
import { SpeakerCard, useEarOf } from './screens/speaker-card';
import { OwnPage } from './screens/helper-pc';
import { Boundary, Slot } from './shell/slot';
import { useTheme } from './shell/theme';
import { DIVI_DRAWING, drawingOf } from './stations';
import { MovedBanner } from './ui/moved-banner';
import { UpdateBanner } from './ui/update-banner';
import { OWN_READ_MS, readOwnUpdateStatus, readUpdateStatus, useOfferedUpdate } from './updates';
import { syncMarks, syncPackages } from './plugins/loader';
import { notePackageChange, runtimeOnly } from './plugins/versions';
import { noteAppWord } from './plugins/words';
import { ConsentSheet } from './bus/consent-sheet';
import { AppPageHost } from './apppage/host';
import { InstallPill } from './magicplace/pill';
import { PendingInstallRunner } from './magicplace/pending-install';
import { SettlingRunner } from './magicplace/settling';
import { VoiceWaitingRunner } from './voice/pending-voice';
import { noteBusChange } from './bus/state';
import { noteFoldersChange } from './folders/state';
import { noteHelperKey, noteHelpersNews } from './helpers';
import { noteTasksChange } from './tasks/state';
import { forgetStationPackages } from './sdk';
import { AddWidgetPanel } from './screens/add-widget';
import { WidgetAgent } from './screens/widget-agent';
import { noteWorkshopChange } from './voice/drafts';
import { notePathMove, noteWorkChange } from './voice/works';
import { CreationFlow } from './voice/flow';
import { MagicPlaceFlow, noteMagicPlaceOpen } from './magicplace/open';
import { STORE_TAB } from './magicplace/section';
import { noteStoreChange } from './magicplace/state';
import { dropTalkKey, pressTalkKey, releaseTalkKey } from './voice/phrase';
import { beginCall } from './screens/call-panel';
import { readAppVoice } from './voice/app-voice';
import { useVoiceAction } from './voice/phrases';
import { onTextToStation } from './voice/strip';
import { ViaRefused } from './shell/station-window';
import { leaving, mayLeave } from './shell/leave';
import { FLOAT, ONBOARDING, OWN_PAGE, TOP_VIA, VIA, VIA_LINK, WINDOW } from './via';
import { noteScreenWidgets } from './float/floats';
import { FloatPage, FloatWaits } from './float/page';
import { DeskAlone } from './screens/apps';
import { noteVoice, noteVoiceInput, useOnComputer } from './voice-input';
import { noteDropped } from './chat/attach';
import { noteWorkDoing } from './chat/live-row';
import { goDesk, goPlace, notePlaceShown, noteTalkChange, noteTalkOpen, noteTalkPlace, onAppAsked, onGoAsked, onPlaceAsked, onPlaceRequest } from './chat/state';
import { scrollsItself } from './chat/task';
import { noteDeskChange } from './shell/widgets';
import { notePinnedCard } from './screens/pinned-card';
import { windowKey as appWindowKey } from './window-key';
import { UpdateWindow } from './ui/update-window';
import { VoiceAwayBanner } from './ui/voice-away-banner';

/**
 * Пульт колонки во всё окно (этап 4) смотрит, помогает ли ей ещё этот компьютер: его /health — напрямую, без прохода.
 * Перестал (шлюз вернулся на компьютер, помощь выключили) — окно снова пульт компьютера. Окно центра по связи (этап 7
 * плана home-setup-flow) остаётся, пока компьютер помнит этот центр, и когда связь ненадолго пропала.
 */
function useLeaveWhenNotHelping(): void {
    useEffect(() => {
        if (!TOP_VIA || !VIA || FLOAT) return;
        const check = async (): Promise<void> => {
            try {
                const response = await fetch('/health', { headers: { Accept: 'application/json' } });
                if (!response.ok) return;
                const health = ((await response.json()) as { message?: Health }).message;
                const placement = health?.placement;
                if (!placement) return;
                const placed = placement.stations?.find((entry) => entry.key === VIA) ?? (placement.station?.key === VIA ? placement.station : undefined);
                if (placement.role === 'pc' && placed && placed.placement !== 'pc') return;
                if (placement.role === 'pc' && placement.centre?.key === VIA) return;
                location.replace(`${location.pathname}${location.hash}`);
            } catch {
                // компьютер не ответил — ничего не решаем
            }
        };
        const id = window.setInterval(() => void check(), 30_000);
        return () => window.clearInterval(id);
    }, []);
}

/** Живая колонка или последняя закрытая сессия: когда списка колонок нет (нет права, шлюз постарше). */
function pickStation(debug: DebugState): SessionSnapshot | undefined {
    const live = debug.sessions?.find((s) => !s.closedAt);
    return live ?? debug.sessions?.[0];
}

/** Что пульт помнит в этом браузере: выбранную колонку и скрытые плашки о настройке. */
function remembered(key: string): string | null {
    try {
        return localStorage.getItem(key);
    } catch {
        return null;
    }
}

function remember(key: string, value: string): void {
    try {
        localStorage.setItem(key, value);
    } catch {
        // приватное окно: помним до перезагрузки
    }
}



const isAdmin = (): boolean => can('plugins.manage') && sessionStore.get()?.role === 'admin';


/** Разделы с ячейкой в доке; остальные голос открывает фразой «открой …» (OffDockPhrase). */
const DOCK = new Set(['chat', 'tasks', 'desk', 'home', 'character', 'skills', 'settings']);
/**
 * Places whose tab is exactly what the address names, never a remembered one (docs/plans/simpler-hub.md, stage 2):
 * `#/chat` is the general chat even after a project was open, `#/desk` the person's own desk. The page of an app too
 * (docs/plans/app-places.md): every name that is not the panel's own is one, and its first screen has no tab.
 */
const EXACT = new Set(['chat', 'tasks', 'desk', 'home', 'widget']);
const exact = (section: string): boolean => EXACT.has(section) || !RESERVED.has(section);

/** Голос открывает и разделы без ячейки в доке: «папки», «открой MagicPlace», «открой мастерскую». */
function OffDockPhrase({ title, open }: { title: string; open: () => void }) {
    const word = title.toLowerCase();
    useVoiceAction([word, tr.shell.openPhrase(word)], open, false);
    return null;
}

/**
 * Память вкладок: свой раздел — по id, раздел колонки у помощника — отдельно (`station:<id>`): вкладка своих
 * «Плагинов» не открывается в окне колонки, и наоборот.
 */
const tabKey = (section: string, query: Record<string, string>): string => (query.on === 'station' ? `station:${section}` : section);


export function App() {
    const [auth, setAuth] = useState<'loading' | 'setup' | 'login' | 'ok'>('loading');
    const [accounts, setAccounts] = useState(1);
    const [needsCode, setNeedsCode] = useState(false);
    // Войти пока может только окно приложения: пароля ещё нет ни у кого (docs/plans/onboarding-computer.md, часть K).
    const [windowOnly, setWindowOnly] = useState(false);
    /** Шлюз на колонке: код первой настройки показал установщик (замечание 19 теста 19.11). */
    const [onStationGateway, setOnStationGateway] = useState(false);
    const [health, setHealth] = useState<Health | null>(null);
    const [offline, setOffline] = useState(false);
    const [debug, setDebug] = useState<DebugState>({ sessions: null, unsupported: [], error: null });
    const [catalog, setCatalog] = useState<AccessCatalog | null>(null);
    /**
     * Куда вела ссылка, с которой открыли пульт (`#/<раздел>/<вкладка>/<id>`): ждёт входа и открывается после него.
     * Без ссылки — место, где пульт был в прошлый раз (окно приложения закрыли и открыли снова). Окна разделов и пульт
     * колонки во фрейме открываются своим.
     */
    const [boot] = useState(() => {
        const asked = parsePlace(location.hash) ?? (WINDOW || VIA || OWN_PAGE ? null : lastPlace());
        // The cube is a window, not a place: its address opens it over the desk (shell/cube.ts).
        if (asked?.section === 'cube') {
            openCube(asked.tab, asked.item, asked.query);
            return { section: 'desk', query: {} } as Place;
        }
        return asked;
    });
    const [section, setSection] = useState(() => boot?.section ?? WINDOW ?? (VIA ? 'desk' : 'chat'));
    /** DiVi's quick settings and their windows (docs/plans/simpler-hub.md, H4). */
    const faceState = useFace();
    const cube = useCube();
    const chatsList = useChatsList();
    /** Вкладки внутри разделов: раздел помнит, где его оставили, а шиты дашборда ведут прямо к нужной. */
    const [tabs, setTabs] = useState<Record<string, string>>(() => (boot?.tab ? { [tabKey(boot.section, boot.query)]: boot.tab } : {}));
    /** Что открыто во вкладке по адресу (лист подключения, карточка персонажа) и параметры ссылки. */
    const [opened, setOpened] = useState<{ item?: string; query: Record<string, string> }>(() => ({
        item: boot?.tab ? boot.item : undefined,
        query: boot?.query ?? {},
    }));
    const [sayOpen, setSayOpen] = useState(false);
    // «Текстом колонке…» с полосы голоса (решение 1: «Сказать» в доке — микрофон пульта).
    useEffect(() => onTextToStation(() => can('station.say') && setSayOpen(true)), []);
    /** «+» — новый виджет на стол. */
    const [addOpen, setAddOpen] = useState(false);
    /** Колонки дома из записей шлюза; null — список не прочитать (нет права или шлюз постарше). */
    const [stations, setStations] = useState<Station[] | null>(null);
    const [currentId, setCurrentId] = useState<string | null>(() => remembered('glass-station'));
    const [pickerOpen, setPickerOpen] = useState(false);
    /** Мастер «Подключить колонку» с главного экрана и сразу после первой настройки (из меню колонок — свой). */
    const [connectOpen, setConnectOpen] = useState(false);
    /**
     * Первый запуск: пароль задан — «Первые шаги» во весь пульт (docs/plans/onboarding.md): где живёт DuoWave, колонка
     * или модель, персонаж, что попробовать сказать, MagicPlace. Ждёт /health: у шлюза на колонке шаги другие. Не
     * дошли до конца и перезагрузили пульт — шаги открываются снова; пройти заново — «Настройки» → «Оформление».
     * Окно колонки у помощника просит их адресом `?onboarding` (via.ts): тогда они открыты с первой отрисовки.
     */
    const [firstRun, setFirstRun] = useState(false);
    /**
     * The panel's memory came from this home's gateway, or could not (shell/memory.ts): only then the first steps open
     * and read their record. Before it the browser's copy may be another home's (owner, 19.12: a fresh home opened the
     * steps in the middle).
     */
    const [memoryReady, setMemoryReady] = useState(false);
    const [onboardingOpen, setOnboardingOpen] = useState(ONBOARDING);
    const closeOnboarding = (): void => {
        setOnboardingOpen(false);
        // Просьба адресом исполнена: перезагрузка не открывает шаги снова.
        if (ONBOARDING) history.replaceState(history.state, '', `${location.pathname}${location.hash}`);
    };
    useEffect(() => {
        if (!firstRun || !health) return;
        setFirstRun(false);
        if (role.role !== 'helper') setOnboardingOpen(true);
    }, [firstRun, health]);
    /** Closes the window over the place (settings, the workshop, a fitting); set each drawing, below. */
    const closeWindowRef = useRef<() => void>(() => undefined);
    useEffect(() => {
        // «Пройти первые шаги» in the settings window (owner, 19.12): the steps open in front, the window goes.
        const open = () => {
            setOnboardingOpen(true);
            closeWindowRef.current();
        };
        window.addEventListener(OPEN_ONBOARDING, open);
        return () => window.removeEventListener(OPEN_ONBOARDING, open);
    }, []);
    useEffect(() => {
        if (!FLOAT && auth === 'ok' && memoryReady && !VIA && !OWN_PAGE && onboardingPending()) setOnboardingOpen(true);
    }, [auth, memoryReady]);
    // `#/onboarding` (docs/plans/simpler-hub.md, stage 6f): the first steps again, as «Вид» → «Пройти первые шаги ещё
    // раз» opens them. The address goes back to the desk underneath.
    useEffect(() => {
        if (auth !== 'ok' || VIA || OWN_PAGE || FLOAT) return;
        const check = () => {
            if (!/^#\/?onboarding\/?$/.test(location.hash)) return;
            history.replaceState(history.state, '', `${location.pathname}${location.search}#/home`);
            if (can('settings.edit')) openOnboarding();
        };
        check();
        window.addEventListener('hashchange', check);
        return () => window.removeEventListener('hashchange', check);
    }, [auth]);
    /** Колонки, которые ждут шлюз на прежнем порту этого компьютера, и та, что переподключают по «Переподключить». */
    const [moved, setMoved] = useState<MovedGateway[]>([]);
    const [reconnect, setReconnect] = useState<MovedGateway | null>(null);
    const [setupId, setSetupId] = useState<string | null>(null);
    const [dismissed, setDismissed] = useState<string[]>(() => (remembered('glass-setup-later') ?? '').split(',').filter(Boolean));
    /** Растёт с каждой переменой, о которой сказал шлюз: дашборд перечитывает своё. */
    const [version, setVersion] = useState(0);
    /** Растёт, когда меняются пакеты: пульт заново берёт темы пакетов и части плагинов (plugins/loader.ts). */
    const [packagesVersion, setPackagesVersion] = useState(0);
    const pollNow = useRef<() => void>();
    const theme = useTheme();
    /** Режим «Микрофон»: говорят микрофоном этого компьютера — колонки, Алисы и Яндекса в пульте нет. */
    const computer = useOnComputer();
    /** Поиск по пульту: ⌘K или Ctrl+K, лупа в верхней строке. */
    const [searchOpen, setSearchOpen] = useState(false);
    useSearchKey(() => setSearchOpen(true));
    // Правый ⌥ или своя клавиша — «Сказать»: только вошедшему и не во фрейме страницы компьютера.
    // Коротко — звонок, держать — одна фраза, как по рации.
    const talkKeyHere = auth === 'ok' && !OWN_PAGE && !FLOAT;
    useTalkKey(
        () => talkKeyHere && pressTalkKey(),
        (heldMs) => talkKeyHere && releaseTalkKey(heldMs, beginCall),
        () => talkKeyHere && dropTalkKey(),
    );
    // Клавиша «Сказать» из любой программы без уха приложения (режим «Колонка»): приложение вызвало окно и зовёт
    // микрофон пульта (desktop/src-tauri/src/hotkey.rs); отпустили после удержания — мысль кончилась.
    useEffect(() => {
        const onKey = (event: Event) => {
            const detail = (event as CustomEvent<{ what?: string; heldMs?: number }>).detail;
            if (auth !== 'ok' || OWN_PAGE || FLOAT) return;
            if (detail?.what === 'press') pressTalkKey();
            else if (detail?.what === 'release') releaseTalkKey(detail.heldMs ?? 0, beginCall);
            else if (detail?.what === 'drop') dropTalkKey();
        };
        window.addEventListener('duowave:talk-key', onKey);
        return () => window.removeEventListener('duowave:talk-key', onKey);
    }, [auth]);
    // Живой канал: присутствие колонок и запросы на ходу; перемена где-то ещё — перечитать сейчас, не ждать опроса.
    const feed = useLive(auth === 'ok' && can('station.view'), (name, subject, change) => {
        // Долгая задача приложения сдвинулась (tasks/state.ts): перечитывают только окна этого приложения. Ход идёт
        // дважды в секунду — остальному пульту от него перечитывать нечего.
        noteTasksChange(name, subject);
        if (name === 'tasks.changed') return;
        // A step of a screen run: its card alone reads its path again (screens/run-path.tsx).
        if (name === 'work.path') return notePathMove(subject);
        // A task does something else now: its row alone is read again (chat/live-row.ts).
        if (name === 'work.doing') return noteWorkDoing(subject);
        // Новая версия или канал открылся заново (пока его не было, шлюз мог найти версию или поставить её).
        if (name === 'update.available' || name === 'hello') void readUpdateStatus();
        // Ухо приложения этого компьютера: есть ли, его клавиша и выключатели (voice/app-voice.ts).
        if (name === 'hello' || name === 'settings.changed') void readAppVoice();
        // Части плагинов меняются, когда пакеты включают, ставят, обновляют, — не когда их код загрузился или выгрузился.
        if ((name === 'packages.changed' && !runtimeOnly(change)) || name === 'hello') setPackagesVersion((value) => value + 1);
        // An app counted anew: its row in the menu shows another number.
        if (name === 'packages.data' && change === 'badge') void syncMarks();
        // Виджеты плагинов перечитывают своё только по переменам своего пакета (plugins/versions.ts).
        notePackageChange(name, subject, change);
        // An app's word to its own open windows (plugins/words.ts).
        noteAppWord(name, subject, change);
        // Шина «Связи»: лист «да» и экраны связей перечитывают своё (bus/state.ts).
        noteBusChange(name);
        // Домашняя папка: раздел «Папки» и плитка флешки на столе (folders/state.ts).
        noteFoldersChange(name);
        // Ключ подключения этого компьютера сменили или потратили: лист «Подключить шлюз» читает новый (helpers.ts).
        noteHelperKey(name, change);
        // Помощник пришёл, ушёл, список сменился: «Помощники» перечитывают его и сразу после своего ответа (helpers.ts).
        noteHelpersNews(name);
        // Устройства дома: строка вверху, «Устройства», сцена стола перечитывают список (home-devices.ts).
        noteHomeDevicesNews(name);
        // Просятся в дом по коду: карточка «Разрешить» у администратора перечитывает список (home-join.ts).
        noteHomeJoinNews(name);
        // Подключено к компьютерам дома: «Устройства» и «Что этот компьютер даёт дому» перечитывают своё (home-devices.ts).
        notePluggedNews(name);
        // Черновики мастерской: плитка на столе, «Готово» на полосе, «Примерка» по просьбе колонки (voice/drafts.ts).
        if (name === 'workshop.changed' || name === 'hello') noteWorkshopChange(subject, change);
        // Работы разговора: «Готово…» на полосе и голосом компьютера, заметки на плитке (voice/works.ts).
        if (name === 'work.changed') noteWorkChange(subject, change);
        // Чат и проекты: строка в чате, проект завели или убрали, дело сдвинулось (chat/state.ts).
        noteTalkChange(name, change);
        // «Открой проекты» по клавише «Сказать» или колонке: пульт идёт в это место (shell/places.tsx).
        noteTalkPlace(name, subject);
        // A project's desk written in another panel: read it again (shell/widgets.ts).
        noteDeskChange(name, subject, change);
        // Desk widgets on this computer's screen: the desk's «Установить на рабочий стол» or «Убрать с рабочего стола» (float/floats.ts).
        noteScreenWidgets(name);
        // An agent's card pinned on a desk, updated or deleted: read it again (screens/pinned-card.tsx).
        notePinnedCard(name, subject);
        // «Показать» и «Открыть» в пилюле: окно открылось, пульт идёт в чат у карточки дела или туда, где окно инструмента.
        noteTalkOpen(name, subject, change);
        // Файлы, брошенные на окно приложения: значки над строкой открытого чата (chat/attach.ts).
        noteDropped(name, subject);
        // MagicPlace: снимок каталога для точки в доке и виджета; колонка попросила открыть магазин (magicplace/*).
        noteStoreChange(name);
        noteMagicPlaceOpen(name, subject, change);
        setVersion((value) => value + 1);
        readAvailability.current = 0;
        pollNow.current?.();
    });
    // Темы пакетов и части плагинов с шлюза — после входа и при каждой перемене пакетов (не в безопасном режиме ?safe=1).
    useEffect(() => {
        if (auth === 'ok' && can('station.view')) void syncPackages();
    }, [auth, packagesVersion]);
    // Язык дома (docs/plans/i18n.md): шлюз, поставленный до языков, его не знает — без него приложения говорили бы
    // по-английски. Тот, кто может менять настройки, задаёт его один раз языком своего пульта.
    useEffect(() => {
        if (auth !== 'ok' || !can('settings.edit')) return;
        void api
            .language()
            .then((answer) => (answer.language ? undefined : api.settleLanguage()))
            .catch(() => undefined);
    }, [auth]);
    /** Когда пульт последний раз читал, что где доступно: перечитывает при каждой перемене на шлюзе и раз в минуту. */
    const readAvailability = useRef(0);

    const readStations = (): Promise<void> =>
        can('station.view')
            ? api
                  .stations()
                  .then(setStations)
                  .catch(() => {})
            : Promise.resolve();

    /** Кто вошёл и что ему можно: права приходят от шлюза, пульт их только показывает. */
    const learnWhoIAm = async (): Promise<boolean> => {
        try {
            const me = await api.me();
            const session = sessionStore.get();
            if (session) sessionStore.set({ ...session, name: me.name, role: me.role, permissions: me.permissions });
            void api
                .catalog()
                .then(setCatalog)
                .catch(() => {});
            return true;
        } catch (e) {
            if (e instanceof ApiError && e.status === 401) {
                sessionStore.clear();
                return false;
            }
            return true; // шлюз молчит — панель покажет баннер недоступности
        }
    };

    // Первый вопрос пульта — состоянию шлюза: показать визард, вход или сразу панель.
    useEffect(() => {
        void (async () => {
            try {
                // Окно приложения: сессия владельца этого компьютера по ключу окна, без пароля (часть K). Владелец
                // заведён только что — дальше первые шаги.
                const key = appWindowKey();
                const viaWindow = async (): Promise<boolean> => {
                    const session = key ? await api.windowSession(key).catch(() => null) : null;
                    if (!session) return false;
                    sessionStore.set({ token: session.token, name: session.user.name, role: session.user.role });
                    if (session.fresh) setFirstRun(true);
                    return true;
                };
                // Кто-то вошёл в этом окне своим паролем — его сессия остаётся; окно входит владельцем, когда её нет.
                if (!sessionStore.get()) await viaWindow();
                else if (key && !(await learnWhoIAm())) await viaWindow();
                const state = await api.panelState();
                setAccounts(state.accounts);
                setNeedsCode(state.needsCode);
                setWindowOnly(!!state.windowOnly);
                setOnStationGateway(!!state.station);
                if (!state.configured) return setAuth('setup');
            } catch {
                return setAuth('ok'); // шлюз молчит — панель покажет баннер недоступности
            }
            if (!sessionStore.get()) return setAuth('login');
            setAuth((await learnWhoIAm()) ? 'ok' : 'login');
        })();
    }, []);

    // Что шлюз знает о новой версии: для точки на «Дом» и строки на главном экране. Без живого канала — раз в час.
    // В окне колонки — и что знает сам компьютер (updates.ts, OWN_READ_MS): его находку живой канал окна не несёт.
    useEffect(() => {
        if (auth !== 'ok') return;
        void readUpdateStatus();
        void readOwnUpdateStatus();
        const timer = window.setInterval(() => void readUpdateStatus(), 60 * 60_000);
        const ownTimer = VIA ? window.setInterval(() => void readOwnUpdateStatus(), OWN_READ_MS) : undefined;
        return () => {
            window.clearInterval(timer);
            if (ownTimer !== undefined) window.clearInterval(ownTimer);
        };
    }, [auth]);
    const offered = useOfferedUpdate();
    const [hiddenUpdate, setHiddenUpdate] = useState(() => remembered('glass-update-later'));

    // Что пульт помнит о человеке — на шлюзе (shell/memory.ts): при входе и когда к вкладке вернулись, — вдруг на другом
    // устройстве что-то поменяли (место в «Папках», слой разработчика).
    useEffect(() => {
        if (auth !== 'ok') return;
        // A gateway that does not answer holds nothing up for long: the copy stands in after a few seconds.
        const late = window.setTimeout(() => setMemoryReady(true), 4000);
        void loadPanelMemory().finally(() => {
            window.clearTimeout(late);
            setMemoryReady(true);
        });
        const back = () => document.visibilityState === 'visible' && void loadPanelMemory();
        document.addEventListener('visibilitychange', back);
        return () => document.removeEventListener('visibilitychange', back);
    }, [auth]);

    // Шлюз сменил порт (другой был занят), а колонка ходит на прежний: её голос никуда не доходит. Читается при входе
    // и после мастера подключения; без права подключать колонки — ничего.
    const readMoved = (): void => {
        if (!can('stations.manage')) return;
        api.movedGateway()
            .then(setMoved)
            .catch(() => setMoved([]));
    };
    useEffect(() => {
        if (auth === 'ok') readMoved();
    }, [auth]);

    useEffect(() => {
        if (auth !== 'ok') return;
        let alive = true;
        let tick = 0;
        let inFlight = false;
        const run = async () => {
            if (inFlight) return;
            inFlight = true;
            try {
                try {
                    const h = await api.health();
                    if (alive) {
                        noteVoiceInput(h.voiceInput);
                        noteVoice(h.tts);
                        setHealth(h);
                        setOffline(false);
                    }
                } catch {
                    if (alive) setOffline(true);
                }
                if (can('station.view') && Date.now() - readAvailability.current > 60_000) {
                    readAvailability.current = Date.now();
                    await api
                        .availability()
                        .then(noteAvailability)
                        .catch(() => undefined);
                }
                // Сессии и «пока не умеем» — вдвое реже: они меняются медленнее. Журнал — только тем, кому можно.
                if (tick++ % 2 === 0 && can('station.view')) {
                    try {
                        const sessions = await api.sessions();
                        const unsupported = can('journal.view') ? await api.unsupported().catch(() => [] as UnsupportedEntry[]) : [];
                        if (alive) setDebug({ sessions, unsupported, error: null });
                        await readStations();
                    } catch (e) {
                        if (e instanceof ApiError && e.status === 401) {
                            sessionStore.clear();
                            if (alive) setAuth('login');
                            return;
                        }
                        if (alive) setDebug({ sessions: null, unsupported: [], error: e as ApiError });
                    }
                }
            } finally {
                inFlight = false;
            }
        };
        pollNow.current = () => void run();
        void run();
        // С живым каналом перемены приходят сами: опрос — только страховка.
        const id = setInterval(run, feed.connected ? 15_000 : 3000);
        return () => {
            alive = false;
            clearInterval(id);
        };
    }, [auth, feed.connected]);

    // Выбранная колонка: запомненная, иначе та, что в сети, иначе первая подключённая.
    const live = (device: string): SessionSnapshot | undefined => debug.sessions?.find((s) => s.deviceTag === device && !s.closedAt);
    const approved = (stations ?? []).filter((entry) => entry.status === 'approved');
    const current =
        approved.find((entry) => entry.device === currentId) ?? approved.find((entry) => live(entry.device)) ?? approved[0] ?? null;
    const role = roleOf(health, current?.device);
    // Колонка помощника — со своим шлюзом: её голос идёт мимо компьютера, и в его записях колонок её может не быть.
    const helperStation = role.role === 'helper' ? role.station : undefined;
    const sections = useSections();
    // Раздел, которого этому входу не видно (или его плагин выключили), — первый из видных. A page of an app that has not
    // come yet is none for now (PageComes): the chat does not flash in its place.
    const parts = usePartsNow();
    const placeOf = (name: string): SectionDef | undefined =>
        sectionAt(sections, name) ?? (parts !== 'here' && can('station.view') && !RESERVED.has(name) ? undefined : sections[0]);
    const active = placeOf(section);
    // The place the settings' window stands over: the last one that was not the settings (the home when the settings
    // were opened first, by their address).
    const behind = useRef<Place>({ section: 'home', query: {} });
    // Её перемены — на её шине: «добавь молоко», сказанное ей, шина компьютера не услышит. Её канал шлюз компьютера
    // пересказывает по сокету этой страницы (live.ts, gateway/src/placement/relay.rs) — своего потока к колонке у
    // страницы нет, и у окна колонки тоже: прежде их было по два на вкладку, и браузер, давая адресу шесть соединений
    // (HTTP/1.1), вставал. Виджеты, что читают колонку или зовут её плагины, перечитывают своё. Опрос компьютера
    // (pollNow) её перемены не трогают. В окне колонки (VIA) этого нет: тот пульт и так слышит колонку своим каналом.
    useStationLive(auth === 'ok' && !VIA && helperStation && can('station.view') ? helperStation.key : null, (name, subject, change) => {
        // Пакеты на колонке поменялись (или канал открылся заново): виджет плагина заново узнает, включён ли тот на ней.
        if ((name === 'packages.changed' && !runtimeOnly(change)) || name === 'hello') forgetStationPackages();
        notePackageChange(name, subject, change);
        // Said to the station, answered by an app of this home: its word and its page are for the screen here too.
        noteAppWord(name, subject, change);
        if (subject?.startsWith('app:')) noteTalkPlace(name, subject);
        // Шаг агента её мастерской — перемена на каждый вызов. Виджеты стола помощника её мастерскую не читают: это
        // слышит только плашка «Делаю виджет» (shell/agent-plaque.tsx, onStationChange).
        if (name === 'workshop.changed') return;
        setVersion((value) => value + 1);
    });
    // Ни одной колонки: ни подключённой, ни просящей подключиться. null — список не прочитан, тогда не знаем. У
    // помощника колонка есть всегда — та, с чьим шлюзом он связан.
    // Режим «Микрофон» (docs/plans/mic-mode.md): колонки в пульте нет — стол не зовёт её подключать, в центре ДиВи.
    // A hub on a speaker has that speaker, whoever answers in it: Yandex holding the voice is a line over the desk.
    const onSpeaker = health?.placement?.role === 'station';
    const noStation = !onSpeaker && !computer && !helperStation && stations !== null && stations.every((entry) => entry.status === 'blocked');
    const station = computer ? undefined : current ? (live(current.device) ?? debug.sessions?.find((s) => s.deviceTag === current.device)) : pickStation(debug);
    // A speaker is drawn only once the hub is known to stand on one and its model or look is known. Until then DiVi: a
    // blue Lite 2 flashed for a second before DiVi on a computer hub (owner's hand check 01.12).
    const speakerDrawing = computer ? null : drawingOf(current?.look, station?.device?.deviceModel ?? current?.deviceModel);
    const drawing = speakerDrawing && (speakerDrawing.drawn || current?.look) ? speakerDrawing : DIVI_DRAWING;
    // Как её слышно: по присутствию из живого канала, а без него — по голосовой сессии или по /health.
    const presence = current ? feed.presence[current.device] : undefined;
    const voiceSession = current && debug.sessions ? !!live(current.device) : health ? (health.station?.connected ?? false) : undefined;
    // У помощника колонку слышно по её шлюзу: голосовой сессии с компьютером у неё нет.
    // В режиме «Микрофон» «на связи» — когда отвечает шлюз: он и слушает, и говорит.
    const reach: Reach = computer
        ? offline
            ? 'offline'
            : health
              ? 'online'
              : 'unknown'
        : helperStation
          ? helperStation.reachable
              ? 'online'
              : 'offline'
          : reachOf(presence, voiceSession);
    const online = isReachable(reach);
    // The question's path on the dashboard: any ear's of this home, not one station's (screens/trip-of-home.ts).
    const { trip, ofHome } = tripOfHome(feed.requests, {
        onComputer: computer,
        station: current?.device,
        stations: (stations ?? []).map((entry) => entry.device),
    });
    const waiting = computer ? undefined : (stations ?? []).find((entry) => needsSetup(entry) && !dismissed.includes(entry.device));
    const setupStation = setupId ? (stations ?? []).find((entry) => entry.device === setupId) : undefined;
    const later = (device: string): void => {
        const next = [...dismissed.filter((entry) => entry !== device), device];
        setDismissed(next);
        remember('glass-setup-later', next.join(','));
        setSetupId(null);
    };
    /** Встать туда, куда ведёт место: раздел, его вкладка, открытое во вкладке. Адрес не трогает. */
    const settle = (place: Place): void => {
        // The cube's address opens its window over the place where the person is.
        if (place.section === 'cube') return openCube(place.tab, place.item, place.query);
        const tab = place.tab;
        const key = tabKey(place.section, place.query);
        setSection(place.section);
        if (tab) setTabs((old) => (old[key] === tab ? old : { ...old, [key]: tab }));
        else if (exact(place.section)) setTabs((old) => (key in old ? Object.fromEntries(Object.entries(old).filter(([name]) => name !== key)) : old));
        setOpened({ item: tab ? place.item : undefined, query: place.query });
    };
    // Назад и вперёд браузера, ссылка, вставленная в адрес открытого пульта: пульт идёт за адресом.
    useEffect(() => {
        const follow = (): void => settle(parsePlace(location.hash) ?? { section: 'home', query: {} });
        window.addEventListener('hashchange', follow);
        window.addEventListener('popstate', follow);
        return () => {
            window.removeEventListener('hashchange', follow);
            window.removeEventListener('popstate', follow);
        };
    }, []);
    // Место прошлого раза — и в адрес: «назад» и ссылка на страницу ведут туда же.
    useEffect(() => {
        if (boot && !location.hash) writePlace(boot, true);
    }, []);
    // Где пульт сейчас: с этого места он откроется в следующий раз. Пишется после входа (до него раздел — тот, куда
    // ведёт ссылка); окна разделов и пульт колонки во фрейме своё место не пишут.
    useEffect(() => {
        if (auth !== 'ok' || WINDOW || VIA || OWN_PAGE || FLOAT) return;
        rememberPlace({ section, tab: tabs[tabKey(section, opened.query)], item: opened.item, query: opened.query });
    }, [auth, section, tabs, opened]);
    /** Перейти и записать адрес: новый шаг истории или замена текущего. */
    const navigate = (raw: Place, replace = false): void => {
        const place = normalizePlace(raw);
        settle(place);
        if (place.section !== 'cube') writePlace(place, replace);
    };
    /**
     * В раздел, а если названа вкладка — сразу на неё, а если элемент — сразу к нему. Несохранённое в открытом
     * (мастерская) сначала спрашивает: закрыть окно, выбрать раздел в доке — всё идёт сюда (shell/leave.ts).
     */
    const go = (next: string, tab?: string, item?: string, query: Record<string, string> = {}): void => {
        // Going somewhere closes the quick settings, and the ☰ list where it covers the place.
        closeQuick();
        closeChatsList();
        // Прежнее имя раздела («Мозг», «Дом», «Журнал») — сразу на его новое место (shell/links.ts).
        const named = normalizePlace({ section: next, tab, item, query });
        // The workshop of this computer in a frame of the home's window (`?own=workshop`) draws no places: a move from
        // it goes to the panel around it, by its address (the same origin).
        if (OWN_PAGE && window.parent !== window) {
            try {
                window.parent.location.hash = hashOf(named);
                return;
            } catch {
                // another origin: the move stays here
            }
        }
        // A widget on the screen draws no places: the app's main window opens it («Играть» — the game's window).
        if (FLOAT) {
            void api.floatGo(hashOf(named)).catch(() => {});
            return;
        }
        // Пустая вкладка — раздел как есть, без запомненной (док открывает «Настройки» списком на телефоне).
        const remembered = tab === '' || exact(named.section) ? undefined : tabs[tabKey(named.section, query)];
        const place: Place = { section: named.section, tab: named.tab ?? remembered, item: named.tab ? named.item : undefined, query: named.query };
        // Пустая вкладка и забывает запомненную: иначе раздел строился бы по ней же (link.tab) — «Все работы» открывали
        // последнюю открытую работу, а не список (замечание 6 теста 19.11).
        const key = tabKey(named.section, query);
        const arrive = (): void => {
            // A place, a page or the workshop from inside the cube's window leaves the cube (owner 19.12: «Сделать
            // своё» opened the chat behind the window that stayed).
            closeCube();
            if (tab === '') setTabs((old) => (key in old ? Object.fromEntries(Object.entries(old).filter(([name]) => name !== key)) : old));
            navigate(place);
        };
        // The cube is a window over the place: nothing to leave.
        if (named.section === 'cube') return navigate(place);
        if (!leaving()) return arrive();
        void mayLeave().then((ok) => ok && arrive());
    };
    const openHouse = (connector?: string): void => go('skills', 'connectors', connector);
    const signOut = (): void => {
        sessionStore.clear();
        setAuth('login');
        navigate({ section: 'home', query: {} }, true);
    };
    // Этап 4: компьютер помогает колонке — его окно и есть её пульт. Весь пульт идёт к колонке через проход компьютера;
    // своё у компьютера — «Настройки» → «Этот компьютер». `?local` оставляет пульт компьютера (разработчику).
    // Пока идут «Первые шаги» — открыты или не дошли до конца, — пульт остаётся здесь: компьютер становится помощником
    // посреди шага «Колонка» (перенос записал колонку), а шаги дальше («Кто отвечает», персонаж) ведёт этот пульт и
    // пишет на колонку сам (screens/onb/*). Закончили или закрыли — тогда в окно колонки.
    // Турбо центра-компьютера по связи (этап 7 плана home-setup-flow) — так же, в окно центра, пока связь с ним есть.
    const windowKey = homeWindowKey(role);
    useEffect(() => {
        if (VIA || OWN_PAGE || FLOAT || auth !== 'ok' || !windowKey || !memoryReady) return;
        if (onboardingOpen || onboardingPending()) return;
        // Сначала память пульта: «шаги пройдены» только что записаны и ещё ждут отправки (shell/memory.ts).
        const station = encodeURIComponent(windowKey);
        void flushPanelMemory().then(() => location.replace(`${location.pathname}?via=${station}${location.hash}`));
    }, [auth, windowKey, onboardingOpen, memoryReady]);
    useLeaveWhenNotHelping();
    // A second computer (docs/plans/one-interface-devices.md, D7): the whole home through the pass, in the same shell.
    const second = !!VIA || role.role === 'helper';
    // Its «Чат» and «Проекты» are the hub's, through the pass, when the hub is a speaker (docs/plans/one-interface-later.md,
    // item 1, variant А of 07.12): the talk is kept at the hub. A hub that is another computer (`link:`) and this
    // computer's own panel of a Turbo (`?local`, the first steps) still say «Разговор идёт на хабе».
    const hubChat = !!VIA && !VIA_LINK;
    // A speaker that hears for a hub, opened by its own address: its short page (one-interface-devices.md, D8).
    const earOf = useEarOf(VIA ? null : health);
    const linkTab = tabs[tabKey(section, opened.query)];
    // Where the panel is now: the chat, a project, the desk (chat/state.ts mirrors the address for the voice and cards).
    useEffect(() => {
        // A project's chat is `#/chat/<id>`: for the voice and the cards it is still «a project shown».
        const shown = section === 'chat' ? (linkTab ? 'projects' : 'chat') : section === 'desk' ? 'desk' : null;
        notePlaceShown(shown, shown === 'chat' ? null : (linkTab ?? null));
    }, [section, linkTab]);
    // A place asked by a phrase, a card or a button (chat/state.ts): the router moves there.
    const goRef = useRef(go);
    goRef.current = go;
    useEffect(
        () =>
            onPlaceRequest((to, project) => {
                if (to === 'chat') goRef.current('chat', '');
                else if (to === 'projects' && project) goRef.current('chat', project);
                else if (to === 'projects') {
                    // «Проекты» without one: the general chat with the ☰ list open.
                    goRef.current('chat', '');
                    openChatsList();
                } else goRef.current('desk', project ?? '');
            }),
        [],
    );
    // «Открой проекты» by the talk key or a speaker (`talk.place`): what the panel does not hear itself.
    useEffect(() => onPlaceAsked((next, project) => (next === 'desk' && project ? goDesk(project) : goPlace(next))), []);
    // `open_place` of the face or an agent: «Работы», «Мастерская», a settings page.
    useEffect(
        () =>
            onGoAsked((section, tab) => {
                if (section === 'works') goRef.current('tasks', '');
                else if (section === 'workshop') goRef.current('apps', 'workshop');
                else goRef.current('settings', tab);
            }),
        [],
    );
    // An app's answer that asks for its page: wherever the page stands, `app-<package>` leads there (shell/sections.ts).
    useEffect(() => onAppAsked((app, tab, item) => goRef.current(`app-${app}`, tab, item)), []);
    // «Найти» of the ☰ list opens the search's window (H3).
    useEffect(() => onSearchOpen(() => setSearchOpen(true)), []);

    if (auth === 'setup' || auth === 'login') {
        // A widget's window asks no sign-in: the sign-in is the main window's, and this one shares it.
        if (FLOAT) return <FloatWaits signIn />;
        // Окно колонки у помощника вход не спрашивает: вход — у пульта компьютера; окно говорит, почему колонка не пустила.
        if (VIA) return <ViaRefused setup={auth === 'setup'} top={TOP_VIA} />;
        return (
            <AuthScreen
                mode={auth}
                accounts={accounts}
                needsCode={needsCode}
                station={onStationGateway}
                windowOnly={windowOnly}
                onDone={() => {
                    // После первой настройки — шаг 2: как говорить с DuoWave (колонка — дальше её подключение).
                    const first = auth === 'setup';
                    void learnWhoIAm().then((ok) => {
                        setAuth(ok ? 'ok' : 'login');
                        if (ok && first) setFirstRun(true);
                    });
                }}
            />
        );
    }
    if (auth === 'loading') return FLOAT ? <FloatWaits signIn={false} /> : <div class="screen" />;
    if (earOf && !FLOAT) return <SpeakerCard earOf={earOf} health={health} />;

    const link: Place = { section, tab: tabs[tabKey(section, opened.query)], item: opened.item, query: opened.query };
    // «Мастерская» is a window over the place, as «Настройки» (owner 19.12); in a frame of the hub it stays a page.
    const workshopOpen = section === 'apps' && link.tab === 'workshop' && !TOP_VIA && isAdmin();
    // «Примерка» too (owner 19.12): the built widget is offered over the place, its desk seen around the window.
    const fittingOpen = section === 'fitting' && !TOP_VIA;
    if (section !== 'settings' && !workshopOpen && !fittingOpen && sectionAt(sections, section)) behind.current = { section, tab: link.tab, item: link.item, query: link.query };
    const panel: PanelState = {
        section,
        go,
        tabOf: <T extends string>(id: string, fallback: T): T => (tabs[id] as T | undefined) ?? fallback,
        setTab: (id, tab) => {
            if (id !== section) return setTabs((old) => ({ ...old, [id]: tab }));
            // Другая вкладка открытого раздела — тоже уход с несохранённого (мастерская — вкладка «Плагинов»).
            if (!leaving()) return navigate({ section: id, tab, query: {} });
            void mayLeave().then((ok) => ok && navigate({ section: id, tab, query: {} }));
        },
        link,
        openItem: (id, tab, item, query = {}, replace = false) => navigate({ section: id, tab, item: item ?? undefined, query }, replace),
        health,
        offline,
        debug,
        catalog,
        stations,
        feed,
        current,
        session: station,
        drawing,
        online,
        trip,
        version,
        recent: can('journal.view') ? ofHome.slice(0, 3) : undefined,
        banner: (
            <>
                {moved.map((entry) => (
                    <MovedBanner
                        key={entry.address}
                        moved={entry}
                        name={(stations ?? []).find((station) => station.device === entry.device)}
                        onReconnect={() => setReconnect(entry)}
                    />
                ))}
                {waiting && <SetupBanner station={waiting} onOpen={() => setSetupId(waiting.device)} />}
                {onSpeaker && health?.placement?.voice?.local === false && <VoiceAwayBanner />}
                {/* Кто просится в дом по коду (этап 2 плана home-setup-flow): на любом экране, у администратора. */}
                <JoinRequests />
                {/* Срочный выпуск не прячется: «скрыть» у прошлой версии его не касается. */}
                {/* Not on «Обновления и копии» itself: its own card says the same and has the same button. */}
                {offered && (offered.critical || offered.version !== hiddenUpdate) && !(section === 'settings' && linkTab === 'app') && (
                    <UpdateBanner
                        version={offered.version}
                        critical={offered.critical}
                        auto={offered.auto}
                        computer={offered.computer && !!VIA}
                        onOpen={() => go('settings', 'updates')}
                        onHide={() => {
                            setHiddenUpdate(offered.version);
                            remember('glass-update-later', offered.version);
                        }}
                    />
                )}
            </>
        ),
        noStation,
        openConnect: () => setConnectOpen(true),
        openHouse,
        // Лист подключения — элемент страницы «Подключения»: `#/settings/connections/telegram` открывает его сразу.
        openConnector: section === 'settings' && (linkTab === 'connections' || linkTab === 'agent') ? (opened.item ?? null) : null,
        connectorOpened: () => opened.item && navigate({ section: 'settings', tab: linkTab ?? 'connections', query: {} }, true),
        signOut,
        role,
        openAdd: () => setAddOpen(true),
    };
    // The workshop of this computer inside the home's window (`?own=workshop`, docs/plans/desk.md, stage 4): drafts are
    // written here and installed into the home. The one page of this computer still shown in a frame.
    // A desk widget on the computer's screen (float/page.tsx): only it, without the dock and the top bar.
    if (FLOAT)
        return (
            <PanelContext.Provider value={panel}>
                <FloatPage widget={FLOAT} />
            </PanelContext.Provider>
        );
    if (OWN_PAGE)
        return (
            <PanelContext.Provider value={panel}>
                <OwnPage page={OWN_PAGE} />
            </PanelContext.Provider>
        );
    // The desk alone (`#/apps/desk?only=desk`, docs/plans/desk-widgets.md, «Desk only»): the phone apps' desk, the grid
    // only, with no top bar, dock, side list, banners or mic. The mark rides in the address of the place, not of the
    // page: the apps keep one page and move it by its address, so a link out of a widget opens the whole panel.
    if (section === 'desk' && opened.query.only === 'desk')
        return (
            <PanelContext.Provider value={panel}>
                <DeskAlone />
            </PanelContext.Provider>
        );
    const places: SearchPlace[] = searchPlaces(role.role === 'helper', health?.placement?.role === 'station');
    const pickPlace = (entry: SearchPlace): void => {
        setSearchOpen(false);
        if (entry.act === 'say') return setSayOpen(true);
        if (entry.act === 'add') return setAddOpen(true);
        if (entry.act === 'theme') return theme.toggleMode();
        if (entry.place) go(entry.place.section, entry.place.tab, entry.place.item, entry.place.query ?? {});
    };
    // Windows and runners over any place: search, the new widget, the say sheet, the flows of the store and the voice,
    // the first steps, the speakers' sheets.
    const overlays = (
        <>
            {searchOpen && <SearchPalette places={places} onPick={pickPlace} onClose={() => setSearchOpen(false)} />}
            {addOpen && (
                <AddWidgetPanel onClose={() => setAddOpen(false)}>
                    {/* Просьба уходит агенту, панель закрывается: дальше вещь рождается на столе плиткой. */}
                    <WidgetAgent onMade={() => setAddOpen(false)} />
                </AddWidgetPanel>
            )}
            {sayOpen && <SaySheet health={health} debug={debug} onClose={() => setSayOpen(false)} />}
            {auth === 'ok' && <CreationFlow />}
            {auth === 'ok' && <MagicPlaceFlow tab={STORE_TAB} />}
            {auth === 'ok' && <AppPageHost />}
            {auth === 'ok' && <PendingInstallRunner />}
            {auth === 'ok' && <SettlingRunner />}
            {/* Голос ждёт решения владельца — вопрос с любого экрана (voice/pending-voice.tsx). */}
            {auth === 'ok' && <VoiceWaitingRunner />}
            {auth === 'ok' && <ConsentSheet />}
            {auth === 'ok' && memoryReady && onboardingOpen && !VIA && !OWN_PAGE && <Onboarding onClose={closeOnboarding} />}
            {pickerOpen && (
                <StationsPicker
                    stations={stations}
                    current={current}
                    sessions={debug.sessions}
                    presence={feed.presence}
                    onPick={(device) => {
                        setCurrentId(device);
                        remember('glass-station', device);
                    }}
                    onSetup={(device) => {
                        setPickerOpen(false);
                        setSetupId(device);
                    }}
                    onChanged={() => void readStations()}
                    onClose={() => setPickerOpen(false)}
                    onOpenBrain={() => {
                        setPickerOpen(false);
                        void readStations();
                        go(...settingsPlace('brain'));
                    }}
                />
            )}
            {(connectOpen || reconnect) && (
                <ConnectSheet
                    initial={reconnect ? { address: reconnect.address, gateway: reconnect.now } : undefined}
                    onClose={() => {
                        setConnectOpen(false);
                        setReconnect(null);
                        void readStations();
                        readMoved();
                    }}
                    onConnected={() => {
                        // Первый запуск (этап 5): имя и вид — позже, плашкой на главной, без отдельного шага.
                        setConnectOpen(false);
                        setReconnect(null);
                        void readStations();
                        readMoved();
                    }}
                    onOpenBrain={() => {
                        setConnectOpen(false);
                        setReconnect(null);
                        void readStations();
                        readMoved();
                        go(...settingsPlace('brain'));
                    }}
                />
            )}
            {setupStation && (
                <SetupSheet
                    key={setupStation.device}
                    station={setupStation}
                    onClose={() => setSetupId(null)}
                    onChanged={() => void readStations()}
                    onLater={() => later(setupStation.device)}
                />
            )}
        </>
    );
    // Sections of plugins have no dock cell: the voice opens them by their name («открой …»).
    const phrases = (
        <>
            {sections
                .filter((entry) => !DOCK.has(entry.id) && entry.nav !== 'link')
                .map((entry) => (
                    <OffDockPhrase key={entry.id} title={entry.title} open={() => go(entry.id)} />
                ))}
            {isAdmin() && <OffDockPhrase title={tr.core.workshop} open={() => go('skills', 'workshop')} />}
            <MenuAppsRunner />
        </>
    );
    // «Настройки» are a window over the place where the person was (owner 18.12): that place stays drawn under it, as
    // it was, and the cross leads back there.
    const settingsOpen = section === 'settings';
    const under = settingsOpen || workshopOpen || fittingOpen ? behind.current : null;
    const place = under?.section ?? section;
    const placeLink = under ?? link;
    const placeActive = under ? placeOf(under.section) : active;
    const placePanel: PanelState = under ? { ...panel, section: under.section, link: under } : panel;
    closeWindowRef.current = () => {
        if (under) go(under.section, under.tab ?? '', under.item, under.query);
    };
    // The one interface (docs/plans/one-interface.md): the character on top, the place, the dock.
    const desk = place === 'desk';
    // On a second computer whose hub's chat does not come through the pass, «Чат» says that the talk goes on at the hub
    // (the owner's decision 5).
    const onHub = second && !hubChat && place === 'chat';
    // «Задачи» is a list beside a talk: its columns scroll themselves, as the chat does.
    const talking = !onHub && (place === 'chat' || (place === 'tasks' && scrollsItself(placeLink.tab)));
    // An app's page that asked for the whole place (docs/plans/app-places.md): no box around it, it scrolls itself.
    const fills = !onHub && !!placeActive?.fill;
    const title = place === 'chat' ? tr.one.generalChat : (placeActive?.title ?? keptTitle(place));
    const own = place === 'chat' || place === 'tasks' || place === 'desk' || place === 'home' || place === 'apps';
    return (
        <PanelContext.Provider value={panel}>
            {phrases}
            <PanelContext.Provider value={placePanel}>
            <OneShell
                start={<TopTitle>{title}</TopTitle>}
                face={<TopFace />}
                extras={
                    <>
                        {/* How an install or a voice goes, by the search: a press opens its window again (owner's hand
                            check 01.12, as before the one interface). */}
                        <InstallPill place="top" />
                        {/* An app's own page: a pencil to its workshop (owner 19.12). */}
                        {!own && <WorkshopEntryButton plugin={pluginOfSection(placeActive?.id)} />}
                        {second && <DeviceMark />}
                        <Slot name="header.actions" />
                    </>
                }
                end={<TopEnd />}
                notice={
                    <>
                        {offline && !second && <Note tone="warn">{tr.core.gatewayDown}</Note>}
                        {second && <HubAwayNotice away={offline} />}
                        {/* The desk shows the banners itself, under its scene. */}
                        {!desk && panel.banner}
                    </>
                }
                dock={<PanelDock />}
                ownScroll={talking || desk || fills}
                // The phone's app has a header, a bar and a way back of its own over the page of one widget.
                bare={place === 'widget' && inPhoneApp()}
                // The ☰ list slides in from the left over every place, the rest dimmed.
                floating={chatsList.open && <ChatsDrawer />}
            >
                {onHub ? (
                    <HubChatPage />
                ) : !placeActive ? (
                    <PageComes />
                ) : (
                    (own ? (
                        <Boundary key={placeActive.id} name={`раздел ${placeActive.id}`} fallback={<SectionFailed title={placeActive.title} />}>
                            <placeActive.Screen />
                        </Boundary>
                    ) : (
                        <div class={`k-place${fills ? ' is-fill' : ''}`}>
                            <Boundary key={placeActive.id} name={`раздел ${placeActive.id}`} fallback={<SectionFailed title={placeActive.title} />}>
                                <placeActive.Screen />
                            </Boundary>
                        </div>
                    ))
                )}
            </OneShell>
            </PanelContext.Provider>
            {settingsOpen && under && active && (
                <SettingsWindow onClose={() => go(under.section, under.tab ?? '', under.item, under.query)}>
                    <Boundary key={active.id} name={`раздел ${active.id}`} fallback={<SectionFailed title={active.title} />}>
                        <active.Screen />
                    </Boundary>
                </SettingsWindow>
            )}
            {workshopOpen && under && (
                <WorkshopWindow onClose={() => go(under.section, under.tab ?? '', under.item, under.query)}>
                    <Boundary key="workshop" name="мастерская" fallback={<SectionFailed title={tr.workshop.title} />}>
                        <WorkshopScreen />
                    </Boundary>
                </WorkshopWindow>
            )}
            {fittingOpen && under && active && (
                <FittingWindow onClose={() => go(under.section, under.tab ?? '', under.item, under.query)}>
                    <Boundary key={`fitting-${link.tab ?? ''}`} name="примерка" fallback={<SectionFailed title={active.title} />}>
                        <active.Screen />
                    </Boundary>
                </FittingWindow>
            )}
            {faceState.persona && <PersonaQuick part={faceState.persona === 'all' ? undefined : faceState.persona} />}
            {faceState.language && <LanguageWindow />}
            {faceState.can && <CanWindow />}
            {cube.open && <CubeWindow />}
            {/* A device's window over any place (docs/plans/one-interface-devices.md, D3). */}
            <DeviceWindowHost />
            {/* How an update goes, over everything: what came down, then the install and the restart. */}
            <UpdateWindow />
            {overlays}
        </PanelContext.Provider>
    );
}

/** Раздел упал при отрисовке: остальной пульт работает, раздел говорит, что случилось. */
function SectionFailed({ title }: { title: string }) {
    return (
        <section class="card glass" role="alert">
            <p class="t-meta m-0">
                {tr.core.sectionFailed(title)}
            </p>
        </section>
    );
}
