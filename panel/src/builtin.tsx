// Встроенное в пульт — как плагин: разделы, виджеты стола и тема через тот же definePlugin, что у плагинов с шлюза.
// Четыре места (docs/plans/panel-rebuild.md): «Главная» — стол, колонка в середине и виджеты вокруг; «Персонаж»,
// «Навыки» и «Настройки» — screens/places.tsx. «Память» (screens/recall.tsx, docs/plans/memory.md) — страница «Приложений». Прежние разделы «Мозг», «Голос», «Дом», «Плагины» и «Журнал» лежат в них,
// а их адреса ведут на новые места (shell/links.ts). Экраны берут данные из контекста пульта (usePanel).

import { tr } from './i18n';
import { IconCheck, IconCloud, IconCode, IconFolder, IconGear, IconJournal, IconList, IconMemory, IconMusic, IconPlay, IconRobot, IconShield, IconSparkle, IconTimer } from './icons';
import { definePlugin } from './shell/registry';
import { GLASS, MINIMAL } from './shell/themes';
import { NowAnsweringCard } from './screens/characters';
import { SettingsPlace } from './screens/set/frame';
import { AppsPlace, DeskPlace } from './screens/apps';
import { ChatsPlace } from './screens/projects';
import { HomePlace } from './screens/home-place';
import { TasksPlace } from './screens/tasks';
import { KApps, KChat, KHome, KTasks } from './kit/icons';
import { MemoryWidget } from './screens/recall';
import { FittingSection } from './screens/fitting';
import { FoldersSection } from './screens/folders';
import { AllocWidget, ModeWidget, RecentWidget, UnsupportedWidget, WatchWidget, WorkshopWidget, WorksWidget, useStationOffer } from './screens/desk-widgets';
import { NowWidget } from './screens/now';
import { ProjectAskingCard, ProjectAwayCard, ProjectFilesCard, ProjectGoingCard, ProjectRulesCard, ProjectTeamCard } from './screens/desk-system';
import { HubIcon, HubWidget } from './screens/hub-widget';
import { usePanel } from './shell/context';
import { MusicWidget, TimersWidget } from './screens/station-widgets';
import { ShowcaseWidget } from './screens/showcase';
import { WidgetPlace } from './screens/widget-place';
import { useOfferedVersion } from './updates';
import { useVoiceAttention } from './voice/pending-voice';
import { IconMagicPlace } from './magicplace/icon';
import { MagicPlaceWidget, UpdatesBadge } from './magicplace/widget';

/** Ссылка дашборда: в «Персонаж», «Навыки» или «Настройки», сразу на нужную вкладку. */
export { settingsPlace } from './screens/places';

/** «Настройки»: the one list of the one interface. */
function SettingsScreen() {
    return <SettingsPlace />;
}

/**
 * Точка у «Настроек»: шлюз нашёл новую версию (её страница — «Обновления и копии») или голос ждёт решения владельца
 * (страница «Голос», voice/pending-voice.tsx).
 */
function UpdateDot() {
    const turbo = usePanel().role.role === 'helper';
    const station = useStationOffer(turbo);
    const offered = useOfferedVersion() || station;
    const voice = useVoiceAttention();
    if (!offered && !voice) return null;
    return <span class="badge-dot" role="img" aria-label={voice ? tr.voiceHome.waitDot : tr.core.newGatewayVersion} />;
}

/**
 * Виджеты о самой колонке — режим, её музыка и таймеры, кто сколько ответил, чего она не умеет: в режиме «Микрофон»
 * (docs/plans/mic-mode.md) колонки в пульте нет, и их нет тоже.
 */
const withStation = (health: { voiceInput?: string } | null): boolean => health?.voiceInput !== 'computer';

/** A list's sizes on the desk's grid (docs/plans/desk-widgets.md, stage 3): wide, tall and large, never a small square. */
const LISTS: Array<'wide' | 'tall' | 'large'> = ['wide', 'tall', 'large'];

export default definePlugin({
    id: 'core',
    sections: [
        // The dock (docs/plans/simpler-hub.md, decision 1): «Чат» with the projects' chats, «Задачи», «Стол», and the
        // round «Дом» beside them. «Настройки» open from the person at the top right. «Приложения» are link-only: the
        // workshop and the tabs apps put in; the list and the catalog are the cube's window.
        { id: 'chat', get title() { return tr.one.chat; }, icon: KChat, Screen: ChatsPlace, order: 5, mode: 'one' },
        { id: 'tasks', get title() { return tr.hub.tasks; }, icon: KTasks, Screen: TasksPlace, order: 6, mode: 'one' },
        { id: 'desk', get title() { return tr.one.desk; }, icon: KApps, Screen: DeskPlace, order: 7, mode: 'one' },
        { id: 'home', get title() { return tr.hub.home; }, icon: KHome, Screen: HomePlace, order: 8, mode: 'one' },
        { id: 'apps', get title() { return tr.one.apps; }, icon: KApps, Screen: AppsPlace, order: 30, mode: 'one', nav: 'link', Badge: UpdatesBadge },
        // One widget of the desk, by address only (`#/widget/<key>`): the phone apps open it from a tile.
        { id: 'widget', get title() { return tr.one.desk; }, icon: KApps, Screen: WidgetPlace, order: 31, mode: 'one', nav: 'link', permission: 'station.view' },
        { id: 'settings', get title() { return tr.core.sectionSettings; }, icon: IconGear, Screen: SettingsScreen, order: 40, Badge: UpdateDot },
        // Домашняя папка DuoWave (docs/plans/shared-folders.md): что в ней, что подключено, кто что видит.
        // Ячейки в доке нет: «Папки» — приложение, открываются ярлыком со стола, плиткой и голосом.
        { id: 'folders', get title() { return tr.core.sectionFolders; }, icon: IconFolder, Screen: FoldersSection, order: 35, nav: 'link', permission: 'station.view' },
        // «Примерка» черновика (docs/plans/voice-creation.md): только по ссылке `#/fitting/<черновик>` — её открывают
        // плитка, полоса голоса и колонка («примерить»); ячейки в доке нет.
        { id: 'fitting', get title() { return tr.core.sectionFitting; }, icon: IconSparkle, Screen: FittingSection, order: 90, nav: 'link', permission: 'plugins.manage' },
    ],
    slots: {
        // Виджеты стола: у шлюза — о колонке и её ответах, у помощника — о том, что он ей даёт.
        'desk.widgets': [
            // The hub (docs/plans/desk-widgets.md, decision 2): the scene as a widget, first at the top left; large until
            // stage 5 gives it its wide and small faces. On every personal desk, old and new; never on a project's.
            { id: 'hub', get title() { return tr.desk.hubTitle; }, icon: HubIcon, Component: HubWidget, order: -10, size: 'large', sizes: ['small', 'wide', 'large'], ownHead: true, start: true, initial: true },
            // Витрина (docs/plans/start-desk.md): под сценой, шире её — три карточки «скажи — и сделается»; сначала «Сделайте
            // Алису умнее». Только на новом стартовом столе; попробовали всё или скрыли — уходит.
            { id: 'showcase', get title() { return tr.showcase.label; }, icon: IconSparkle, Component: ShowcaseWidget, order: 5, size: 'large', sizes: ['wide', 'large'], ownHead: true, under: true, wide: true, roles: ['gateway'], start: true, initial: false, hideWhileEmpty: true },
            { id: 'mode', get title() { return tr.core.widgetMode; }, icon: IconSparkle, Component: ModeWidget, order: 10, size: 'wide', sizes: ['wide', 'large'], get source() { return tr.core.sourceStation; }, roles: ['gateway'], available: withStation },
            { id: 'music', get title() { return tr.core.widgetMusic; }, icon: IconMusic, Component: MusicWidget, order: 12, start: true, hideWhileEmpty: true, size: 'wide', sizes: ['small', 'wide', 'large'], ownHead: true, permission: 'station.view', available: withStation },
            { id: 'timers', get title() { return tr.core.widgetTimers; }, icon: IconTimer, Component: TimersWidget, order: 14, start: true, hideWhileEmpty: true, size: 'small', sizes: ['small', 'wide', 'tall'], get source() { return tr.core.sourceStation; }, permission: 'station.view', available: withStation, kind: 'list' },
            { id: 'character', get title() { return tr.core.widgetCharacter; }, Component: NowAnsweringCard, order: 15, size: 'small', sizes: ['small', 'wide'], ownHead: true, roles: ['gateway'], permission: 'station.view' },
            // Память: стартовый экран простой — на стол её ставят сами, через «Новый виджет» (владелец, 12.11).
            { id: 'memory', get title() { return tr.core.widgetMemory; }, icon: IconMemory, Component: MemoryWidget, order: 16, size: 'small', sizes: ['small', 'wide'], get source() { return tr.core.sourceHome; }, roles: ['gateway'], permission: 'memory.view', initial: false, kind: 'list' },
            // MagicPlace на столе: знак и одна строка — обновления, новое, рекомендуем; убрать можно, магазин остаётся в доке.
            // Сразу на столе не стоит (владелец, 15.11): MagicPlace — ярлык; виджет со строкой новостей — по желанию.
            { id: 'magicplace', get title() { return tr.magicplace.title; }, icon: IconMagicPlace, Component: MagicPlaceWidget, order: 18, size: 'small', sizes: ['small', 'wide'], ownHead: true, permission: 'station.view', initial: false },
            // «Работы»: сколько идёт и сколько ждёт ответа, по строке на работу; нажатие — страница «Работы» (решение 17).
            // Пока работ не было ни одной, его не видно: у новичка пустой виджет — шум (владелец, 16.11), появится сам.
            { id: 'works', get title() { return tr.router.widgetTitle; }, icon: IconList, Component: WorksWidget, order: 19, start: true, size: 'wide', sizes: LISTS, get source() { return tr.core.sourceHome; }, permission: 'settings.edit', hideWhileEmpty: true, available: withStation, kind: 'list' },
            // «Сейчас» (docs/plans/onboarding-computer.md, часть I): главная карточка стола компьютера без колонки — что
            // ждёт вас, что идёт, что готово, лентой хаба; «Работы» — её предок, у колонки он остаётся.
            { id: 'now', get title() { return tr.now.title; }, icon: IconList, Component: NowWidget, order: 1, start: true, size: 'large', sizes: LISTS, get source() { return tr.core.sourceHome; }, permission: 'settings.edit', available: (health) => !withStation(health), kind: 'list' },
            // «Последние вопросы»: до первого вопроса не видны — подсказка «спросите что-нибудь» уже есть под колонкой.
            { id: 'recent', get title() { return tr.core.widgetRecent; }, icon: IconJournal, Component: RecentWidget, order: 20, start: true, size: 'wide', sizes: LISTS, get source() { return tr.core.sourceHistory; }, permission: 'journal.view', hideWhileEmpty: true, kind: 'list' },
            // «Где сейчас» и «Этот компьютер — помощник» ушли со стола (решение владельца 16.11): кто слышит, думает и
            // говорит — на сцене, Турбо — вторым телом рядом со шлюзом; у пульта Турбо его шлюзы — на его столе.
            { id: 'alloc', get title() { return tr.core.widgetAlloc; }, Component: AllocWidget, order: 30, size: 'wide', sizes: ['wide', 'large'], ownHead: true, roles: ['gateway'], available: withStation },
            { id: 'unsupported', get title() { return tr.core.widgetUnsupported; }, icon: IconJournal, Component: UnsupportedWidget, order: 40, start: true, hideWhileEmpty: true, size: 'wide', sizes: LISTS, get source() { return tr.core.sourceHistory; }, roles: ['gateway'], permission: 'journal.view', available: withStation, kind: 'list' },
            { id: 'watch', get title() { return tr.core.widgetWatch; }, icon: IconShield, Component: WatchWidget, order: 20, size: 'wide', sizes: LISTS, get source() { return tr.core.sourceThisComputer; }, roles: ['helper'], permission: 'station.view', kind: 'list' },
            { id: 'workshop', get title() { return tr.core.widgetWorkshop; }, icon: IconCode, Component: WorkshopWidget, order: 30, size: 'wide', sizes: LISTS, get source() { return tr.core.sourceThisComputer; }, roles: ['helper'], permission: 'plugins.manage', kind: 'list' },
            // A project's desk (docs/plans/widgets-apps.md, stage 2): its system cards, from the start and only there; «Что
            // ушло из дома» is offered on the personal desk too, for the whole home. No `permission`: the panel does not
            // see `use:` rights, the routes check them and a refused card hides (desk-system.tsx).
            { id: 'project-asking', get title() { return tr.desk.cardAsking; }, icon: IconCheck, Component: ProjectAskingCard, order: 1, kind: 'list', project: 'only', size: 'wide', sizes: LISTS, roles: ['gateway'], hideWhileEmpty: true },
            { id: 'project-going', get title() { return tr.desk.cardGoing; }, icon: IconPlay, Component: ProjectGoingCard, order: 2, kind: 'list', project: 'only', size: 'wide', sizes: LISTS, roles: ['gateway'], hideWhileEmpty: true },
            { id: 'project-away', get title() { return tr.desk.cardAway; }, icon: IconCloud, Component: ProjectAwayCard, order: 3, kind: 'chart', project: 'also', initial: false, size: 'wide', sizes: ['wide', 'large'], roles: ['gateway'], hideWhileEmpty: true },
            { id: 'project-team', get title() { return tr.desk.cardTeam; }, icon: IconRobot, Component: ProjectTeamCard, order: 4, kind: 'list', project: 'only', size: 'wide', sizes: LISTS, roles: ['gateway'], hideWhileEmpty: true },
            { id: 'project-rules', get title() { return tr.desk.cardRules; }, icon: IconTimer, Component: ProjectRulesCard, order: 5, kind: 'list', project: 'only', size: 'wide', sizes: LISTS, roles: ['gateway'], hideWhileEmpty: true },
            { id: 'project-files', get title() { return tr.desk.cardFiles; }, icon: IconFolder, Component: ProjectFilesCard, order: 6, kind: 'list', project: 'only', size: 'wide', sizes: LISTS, roles: ['gateway'], hideWhileEmpty: true },
        ],
    },
    themes: [GLASS, MINIMAL],
});
