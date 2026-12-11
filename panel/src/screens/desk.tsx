// Стол — главный экран пульта (docs/plans/desk.md, макеты docs/design/roles): колонка в середине — сцена с орбитой,
// Слух · Мозг · Голос и карточкой ответа, — вокруг виджеты: встроенные и из плагинов. На широком экране виджеты стоят
// по сторонам от колонки; на телефоне — лента: колонка посередине, виджеты выше и ниже, маленькие по два в ряд; в
// виде с боковой панелью — столбцом под колонкой. Что стоит на столе — у каждой роли своё, и хранит это шлюз, а не
// браузер (shell/widgets.ts). Замок закрепляет только свободный стол: у ленты и столбца поля нет.
// A project's desk (`#/apps/desk/<thread>`, docs/plans/widgets-apps.md, stage 2) has no scene: the switch of desks and
// the project's top line over it, its system cards and its widgets in columns; on a phone, a list.

import type { ComponentChildren } from 'preact';
import { useEffect, useState } from 'preact/hooks';

import { useProjectFocus } from '../chat/state';
import { usePanel } from '../shell/context';
import { useRecalled } from '../shell/memory';
import {
    DeskContext,
    DeskWidget,
    deskKeyOf,
    isFresh,
    orderedOnDesk,
    repairedLayout,
    setShownDesk,
    shownDesk,
    threadOfDesk,
    useDeskLayout,
    useDeskRefusal,
    useWidgets,
} from '../shell/widgets';
import { landingsOf } from '../shell/desk-repair';
import { WidgetFrame, WidgetMenu } from '../ui/widget';
import { Button } from '../kit/parts';
import { settingsPlace } from '../builtin';
import { ConnectFirstCard } from './connect';
import { HomeStatusCard } from './home-status';
import { FirstRun } from './first-run';
import { MicFirstCard } from './voice-input';
import { LocalAsrSetup, localAsrNeedsCard, useLocalAsr } from './local-asr';
import { Dashboard, type OrbitWays } from './dashboard';
import { DeskCanvas } from './desk-canvas';
import { NOTES_FOLDED } from './home-scene';
import { VIA } from '../via';
import { useWhoOpen } from './desk-widgets';
import { AddTile, DraftTile } from './draft-tile';
import { FolderOffers, useFolderOffers } from './folder-offers';
import { DeskDrafts, useDeskDrafts } from '../voice/drafts';

export { AddTile };
import { RememberedLine } from './recall';
import { DeskAsk } from './desk-ask';
import { Shortcuts } from './shortcuts';
import { useOnComputer } from '../voice-input';
import { NowList, useDeskView } from './now';
import { tr } from '../i18n';
import { DeskSwitch, ProjectTopLine, useDeskThreads } from './desk-switch';
import { useWorks } from './works';
import { usePinnedWidgets } from './pinned-card';

/** С этой ширины виджеты стоят по сторонам от колонки; уже — лентой. */
const WIDE = '(min-width: 1100px)';
/** The width from which the desk is the free canvas; narrower, the one interface shows its widgets as a list. */
export const DESK_WIDE = WIDE;

/**
 * What the one interface asks of the desk (docs/plans/one-interface.md, stage 5): the ring's nodes open the settings,
 * the DiVi opens the short setup, «Сделать своё» stands over the desk, and in a narrow window the desk is a list.
 */
export interface DeskWays {
    orbit?: OrbitWays;
    figure?: { open: () => void; label: string };
    /** Over the free desk at its right edge. */
    make?: ComponentChildren;
    /** Narrower than the free desk: the widgets as a list, without the scene (board `PhApps`). */
    list?: boolean;
}

export function useMedia(query: string): boolean {
    const [matches, setMatches] = useState(() => matchMedia(query).matches);
    useEffect(() => {
        const list = matchMedia(query);
        const update = () => setMatches(list.matches);
        update();
        list.addEventListener('change', update);
        return () => list.removeEventListener('change', update);
    }, [query]);
    return matches;
}

/** Сцена колонки — середина стола. `room` — её высота, без неё — до низа экрана; `notesFolded` — подписи свёрнуты. */
function Scene({ room, notesFolded, ways }: { room?: number; notesFolded?: boolean; ways?: DeskWays }) {
    const panel = usePanel();
    const [whoOpen, toggleWho] = useWhoOpen();
    return (
        <div class="desk-scene">
            <Dashboard
                health={panel.health}
                session={panel.session}
                drawing={panel.drawing}
                online={panel.online}
                trip={panel.trip}
                skew={panel.feed.skew}
                version={panel.version}
                onOpenSettings={(place) => panel.go(...settingsPlace(place))}
                onOpenHouse={(connector) => panel.openHouse(connector)}
                whoOpen={whoOpen}
                onToggleWho={toggleWho}
                room={room}
                onOpenHome={() => panel.go('settings', 'helpers')}
                onOpenTurbo={(id) => panel.go('settings', 'devices', `turbo:${id}`, { view: 'computer' })}
                notesFolded={notesFolded}
                orbit={ways?.orbit}
                figure={ways?.figure}
            />
            {/* Персонаж только что запомнил что-то голосом или мимоходом: видно сразу, с «Отменить». */}
            {/* Строки под сценой — своим блоком с отступом снизу: широкий виджет под сценой (витрина) заходит на пустой низ
                кольца, но не на них. Нет строк — блока нет. */}
            {panel.role.role !== 'helper' && (
                <div class="desk-scene-lines">
                    <RememberedLine />
                    {/* Второй раз спросили то, на что отвечает приложение со своей карточкой, — «Поставить на стол?». */}
                    <DeskAsk />
                </div>
            )}
        </div>
    );
}

/**
 * Место «Новый виджет» (docs/plans/voice-creation.md): черновик, над которым агент работает или который ждёт на
 * примерке, стоит плиткой здесь — вещь рождается там, где будет стоять, — а «Новый виджет» сдвигается ниже.
 */
function Making({ drafts, onAdd, hint }: { drafts: DeskDrafts; onAdd: () => void; hint?: string }) {
    const { tile, more } = drafts;
    return (
        <>
            {tile && <DraftTile key={tile.id} draft={tile} more={more} />}
            <AddTile onAdd={onAdd} small={!!tile} />
            {/* An empty project desk: what to say to fill it. */}
            {hint && <p class="desk-empty-hint">{hint}</p>}
        </>
    );
}

/** Плитка-черновик первой в ленте телефона. */
function FeedDraft({ drafts }: { drafts: DeskDrafts }) {
    const { tile, more } = drafts;
    return tile ? <DraftTile key={tile.id} draft={tile} more={more} /> : null;
}

export function WidgetOnDesk({ widget, menu, grip, fresh }: { widget: DeskWidget; menu: WidgetMenu; grip?: (event: PointerEvent) => void; fresh?: boolean }) {
    const { Component } = widget;
    return (
        <WidgetFrame widget={widget} menu={menu} grip={grip} fresh={fresh}>
            <Component />
        </WidgetFrame>
    );
}

export function DeskScreen({ ways, project }: { ways?: DeskWays; project?: string; children?: ComponentChildren }) {
    const panel = usePanel();
    const wide = useMedia(WIDE);
    const role = panel.role.role;
    const desk = deskKeyOf(role, project);
    const thread = threadOfDesk(desk);
    const onProject = thread !== null;
    const contributed = useWidgets(role, panel.health, desk);
    const [layout, layoutActions] = useDeskLayout(desk);
    // Agents' cards pinned here (`pinned.<id>`, docs/plans/widgets-apps.md, §9): widgets of the layout itself, and
    // «Убрать со стола» deletes them.
    const pinned = usePinnedWidgets(desk, layout, layoutActions);
    const widgets = [...contributed, ...pinned.widgets];
    const actions = pinned.actions;
    const refusal = useDeskRefusal(desk);
    // The desk on screen: «+» puts there, the fitting lands at its tile there.
    useEffect(() => {
        setShownDesk(desk);
        return () => {
            if (shownDesk() === desk) setShownDesk(null);
        };
    }, [desk]);
    // The app's own ear says its phrases into the project whose desk is open.
    useProjectFocus(thread);
    // «Стол / Список» — посередине верхней строки (app.tsx), не здесь: в обоих видах на одном месте (владелец, 28.11).
    // На узком экране и телефоне стол — лента со сценой, список — первым. Где есть три места (решение 9), «Стол /
    // Список» ушёл: список открывает полоска «Сейчас» в чате, и широкий стол — всегда стол.
    const places = role !== 'helper' && !VIA;
    // The person's projects: for the switch, and the project of this desk. Its works: for the top line and the cards.
    const threads = useDeskThreads(role === 'gateway' && (places || onProject));
    const projectView = threads?.projects.find((entry) => entry.id === thread) ?? null;
    const projectWorks = useWorks([], onProject, thread ?? undefined);
    const deskContext = {
        key: desk,
        thread: projectView,
        // Only the project's own, also from a gateway that does not filter yet.
        works: projectWorks.works?.filter((work) => work.origin?.thread === thread) ?? null,
        worksProblem: projectWorks.problem,
        reread: projectWorks.reread,
    };
    // Слух этого компьютера, пока он готовится или упал: над всем остальным, в любой раскладке.
    const [localAsr, setLocalAsr] = useLocalAsr();
    const setup = localAsrNeedsCard(localAsr) ? <LocalAsrSetup local={localAsr} onChange={setLocalAsr} /> : null;
    // Флешку воткнули или папку бросили на окно: плитка «Посмотреть?» — над столом, в любой раскладке. Страну дома пульт
    // не спрашивает (владелец, 16.11): её спрашивает в своём окне приложение, которому она нужна («VPN»).
    const offers = useFolderOffers();
    // A project's desk the gateway did not take: over 64 KB, it lives only in this browser.
    const tooBig = refusal === 400 ? <p class="desk-too-big card glass">{tr.desk.deskTooBig}</p> : null;
    const banner =
        panel.banner || setup || offers.length > 0 || tooBig ? (
            <>
                {tooBig}
                {panel.banner}
                {setup}
                {/* «Состояние дома» (этап 4 плана home-setup-flow): пока не всё зелёное. */}
                <HomeStatusCard />
                <FolderOffers offers={offers} />
            </>
        ) : null;
    // Плитка, положенная под ключом, которого стол не рисует (п. 47), — на настоящую плитку пакета, и это сохраняется.
    const repaired = repairedLayout(layout, widgets);
    useEffect(() => {
        if (repaired) actions.repair(widgets);
    }, [repaired !== null]);
    // Виджет, поставленный голосом мимо «Примерки» (шлюз сказал «На столе.»), садится на стол, как только стол его рисует.
    // Only the drafts of this desk: one made in a project's chat lands on that project's desk.
    const drafts = useDeskDrafts(desk, role);
    const landings = landingsOf(drafts.installed, repaired ?? layout, widgets);
    useEffect(() => {
        for (const key of landings) actions.land(key);
    }, [landings.join()]);
    const ordered = orderedOnDesk(widgets, repaired ?? layout, desk);
    const sceneExtra = 0;
    // Подписи под колонкой сворачиваются, когда на столе свои виджеты (поставили сами или убрали стартовые): место —
    // виджетам. Свернуть самому и «Не сворачивать» — память пульта.
    const notesChoice = useRecalled<boolean>(NOTES_FOLDED);
    // Компьютер без колонки (docs/plans/onboarding-computer.md, решение 13): стол с карточкой «Сейчас» — первый вид, тот
    // же список — второй, за «Стол / Список»; в узком окне и на телефоне — только список.
    const computer = useOnComputer();
    const deskView = useDeskView();
    const notesFolded = notesChoice ?? (layout.added.length > 0 || layout.hidden.length > 0);
    // Без колонки столу нечего показать: режимы и орбита были бы о колонке, которой нет. Виджеты «под сценой» —
    // приложения этого компьютера («Лента») — стоят и здесь, под первыми шагами: им колонка не нужна.
    // Широкий виджет «под сценой» (витрина) — во всю свою ширину, под столбцом: в столбце в 560 точек он сжимался
    // (замечание 18 после 0.18.1).
    const soloUnder = (wide: boolean) =>
        ordered
            .filter((widget) => widget.under && !!widget.wide === wide)
            .map((widget) => <WidgetOnDesk key={widget.key} widget={widget} menu={{ hide: () => actions.hide(widget.key) }} fresh={isFresh(layout, widget.key)} />);
    // Over the desk: the switch of desks, and on a project's desk its top line with what was just remembered and «Поставить
    // на стол?» under it.
    // A personal desk without a live project has no switch, and nothing over it moves the scene.
    const switchShown = places && (onProject || !!threads?.projects.some((entry) => !entry.archived));
    const head =
        switchShown || onProject ? (
            <div class="desk-head">
                {switchShown && <DeskSwitch project={thread} projects={threads?.projects ?? null} />}
                {thread && <ProjectTopLine />}
                {thread && (
                    <div class="desk-scene-lines desk-top-lines">
                        <RememberedLine />
                        <DeskAsk desk={desk} />
                    </div>
                )}
            </div>
        ) : null;
    if (onProject && refusal === 404)
        return (
            <div class="desk-missing">
                <p class="k-sub">{tr.desk.noSuchDesk}</p>
                <Button onClick={() => panel.go('apps', 'desk')}>{tr.desk.myDesk}</Button>
            </div>
        );
    if (panel.noStation && !onProject)
        return (
            <>
                <div class="desk-solo">
                    {banner}
                    <Shortcuts layout={layout} actions={actions} place="row" />
                    <FirstRun />
                    <ConnectFirstCard onConnect={panel.openConnect} />
                    <MicFirstCard />
                    {soloUnder(false)}
                </div>
                <div class="desk-solo-wide">{soloUnder(true)}</div>
            </>
        );
    // Виджеты «под сценой» (`under`) — сразу под колонкой или ДиВи: в ленте телефона первыми после сцены, в столбце —
    // первыми; на свободном столе их ставит DeskCanvas.
    const shown = [...ordered.filter((widget) => widget.under), ...ordered.filter((widget) => !widget.under)];
    const unders = shown.filter((widget) => widget.under);
    const others = shown.filter((widget) => !widget.under);
    const keys = shown.map((widget) => widget.key);
    const menuOf = (widget: DeskWidget, feed: boolean): WidgetMenu => ({
        hide: () => actions.hide(widget.key),
        earlier: feed && keys.indexOf(widget.key) > 0 ? () => actions.move(widget.key, -1, keys) : undefined,
        later: feed && keys.indexOf(widget.key) < keys.length - 1 ? () => actions.move(widget.key, 1, keys) : undefined,
    });
    const tile = (widget: DeskWidget, feed: boolean) => (
        <WidgetOnDesk key={widget.key} widget={widget} menu={menuOf(widget, feed)} fresh={isFresh(layout, widget.key)} />
    );

    // The one interface (docs/plans/one-interface.md, decision 4): narrower than the free desk, the desk is a list of the
    // same widgets, without the scene (board `PhApps`). The place around it draws the switch, the hint and «Сделать своё».
    // A project's desk is a list there always: it has no scene to stand in a feed.
    const empty = onProject && shown.every((widget) => widget.plugin === 'core' && !!widget.project);
    if ((ways?.list || onProject) && !wide)
        return (
            <DeskContext.Provider value={deskContext}>
                <div class="k-apps-desk-widgets">
                    {head}
                    {banner}
                    {!onProject && <Shortcuts layout={layout} actions={actions} place="row" />}
                    <FeedDraft drafts={drafts} />
                    {shown.map((widget) => tile(widget, true))}
                    {empty && <p class="desk-empty-hint">{tr.desk.emptyHint}</p>}
                </div>
            </DeskContext.Provider>
        );
    if (computer && deskView === 'list' && !(places && wide) && !onProject) {
        return (
            <div class="now-page">
                {banner}
                <h1 class="now-page-title">{tr.now.title}</h1>
                <NowList />
            </div>
        );
    }

    // Телефон и узкое окно: лента — колонка посередине, по виджету-два выше, остальные ниже. Плитка-черновик — первой в
    // ленте (решение 9), над колонкой.
    if (!wide) {
        const above = others.slice(0, Math.min(2, Math.floor(others.length / 3)));
        const below = [...unders, ...others.slice(above.length)];
        return (
            <div class="desk-feed">
                {banner}
                <Shortcuts layout={layout} actions={actions} place="row" />
                <FeedDraft drafts={drafts} />
                {above.length > 0 && <div class="desk-feed-grid">{above.map((widget) => tile(widget, true))}</div>}
                {/* Здесь подписи сворачиваются только крестиком: сами — лишь на свободном столе со своими виджетами. */}
                <Scene room={420} notesFolded={notesChoice === true} ways={ways} />
                <div class="desk-feed-grid">
                    {below.map((widget) => tile(widget, true))}
                    <AddTile onAdd={panel.openAdd} />
                </div>
            </div>
        );
    }

    // Широкий экран: свободный стол — колонка в середине поля, виджеты там, где их поставили (этап 3). A project's desk:
    // no scene, no shortcuts. «Сделать своё» stands at the same place on every desk, to that desk's chat (the hand check
    // of 11.12: it jumped from the right edge to the project's title and back).
    return (
        <DeskContext.Provider value={deskContext}>
            {/* Ярлыки — у левого края, на месте, когда стол двигают и масштабируют. */}
            {!onProject && <Shortcuts layout={layout} actions={actions} place="column" />}
            <DeskCanvas
                widgets={shown}
                sceneExtra={sceneExtra}
                layout={layout}
                actions={actions}
                scene={onProject ? null : <Scene room={460} notesFolded={notesFolded} ways={ways} />}
                head={head}
                addTile={<Making drafts={drafts} onAdd={panel.openAdd} hint={empty ? tr.desk.emptyHint : undefined} />}
                banner={banner}
                render={(widget, menu, grip) => <WidgetOnDesk widget={widget} menu={menu} grip={grip} fresh={isFresh(layout, widget.key)} />}
                float={ways?.make}
            />
        </DeskContext.Provider>
    );
}
