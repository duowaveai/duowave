// Стол — главный экран пульта (docs/plans/desk.md, макеты docs/design/roles): виджеты, встроенные и из плагинов, и хаб —
// сцена с орбитой, Слух · Мозг · Голос и карточкой ответа. On a wide screen the desk is a grid of cells
// (screens/desk-grid.tsx, docs/plans/desk-widgets.md, stage 2), the hub a widget in it (screens/hub-widget.tsx); on a
// phone and in a narrow window, a grid of four columns in the phone's own order and sizes (screens/desk-phone.tsx,
// stage 6). Что стоит на столе — у каждой роли своё, и хранит это шлюз, а не браузер (shell/widgets.ts).
// A project's desk (`#/apps/desk/<thread>`, docs/plans/widgets-apps.md, stage 2) has no scene: the switch of desks and
// the project's top line over it, its system cards and its widgets on the same grids.

import type { ComponentChildren } from 'preact';
import { useEffect, useState } from 'preact/hooks';

import { useTalkAt } from '../chat/state';
import { usePanel } from '../shell/context';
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
import { PopItem, WidgetFrame, WidgetMenu } from '../ui/widget';
import { Button } from '../kit/parts';
import { FirstRun } from './first-run';
import { LocalAsrSetup, localAsrNeedsCard, useLocalAsr } from './local-asr';
import type { OrbitWays } from './dashboard';
import { DeskStart } from './desk-start';
import { type CellExtra, DeskGrid, HUB } from './desk-grid';
import { PhoneGrid } from './desk-phone';
import { HubLines, HubLinesHost, HubWays } from './hub-widget';
import { VIA } from '../via';
import { DraftTile } from './draft-tile';
import { FolderOffers, useFolderOffers } from './folder-offers';
import { useDeskDrafts } from '../voice/drafts';
import { RememberedLine } from './recall';
import { DeskAsk } from './desk-ask';
import { Shortcuts } from './shortcuts';
import { useOnComputer } from '../voice-input';
import { NowList, useDeskView } from './now';
import { tr } from '../i18n';
import { DeskTitle, useDeskThreads } from './desk-switch';
import { mayAnswer } from './desk-system';
import { useWorks } from './works';
import { usePinnedWidgets } from './pinned-card';
import { problemOf } from '../api';
import { floatOf, putOnScreen, takeOffScreen, useScreenWidgets } from '../float/floats';
import { ScreenWidgetsButton } from '../float/list';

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
    /** Narrower than the free desk: the phone's grid (screens/desk-phone.tsx). */
    list?: boolean;
    /**
     * The desk alone (`#/apps/desk?only=desk`, the phone apps, docs/plans/desk-widgets.md, «Desk only»): the grid and the
     * hub's lines only, no title, «+», shortcuts or banners. The edit mode comes by a long press.
     */
    only?: boolean;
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

export function WidgetOnDesk({ widget, menu, fresh, ...extra }: { widget: DeskWidget; menu: WidgetMenu; fresh?: boolean } & CellExtra) {
    const { Component } = widget;
    return (
        <WidgetFrame widget={widget} menu={menu} fresh={fresh} {...extra}>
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
    // «Установить на рабочий стол», or «Убрать с рабочего стола» for one already there: only on this computer, where the DuoWave app is
    // (float/floats.ts); a project's desk has none, the widget's window reads the main desk. What the gateway refused
    // shows over the desk for a while.
    const onScreen = useScreenWidgets();
    const [screenProblem, setScreenProblem] = useState<string | null>(null);
    /** The place in the top line where a wide or small hub puts its warning lines. */
    const [hubLinesHost, setHubLinesHost] = useState<HTMLDivElement | null>(null);
    useEffect(() => {
        if (!screenProblem) return;
        const timer = setTimeout(() => setScreenProblem(null), 8000);
        return () => clearTimeout(timer);
    }, [screenProblem]);
    const screenAct = (act: () => Promise<void>) => () =>
        void act().then(
            () => setScreenProblem(null),
            (error) => setScreenProblem(problemOf(error)),
        );
    const screenItem = (widget: DeskWidget): PopItem | undefined => {
        if (!onScreen.available || onProject) return undefined;
        const there = floatOf(onScreen, widget.key);
        return there
            ? { label: tr.ui.offScreen, act: screenAct(() => takeOffScreen(there.id)) }
            : {
                  label: tr.ui.toScreen,
                  act: screenAct(() => putOnScreen(widget.key, widget.title ?? widget.id, layout.cells?.[widget.key]?.size ?? widget.size)),
              };
    };
    const refusal = useDeskRefusal(desk);
    // The desk on screen: «+» puts there, the fitting lands at its tile there.
    useEffect(() => {
        setShownDesk(desk);
        return () => {
            if (shownDesk() === desk) setShownDesk(null);
        };
    }, [desk]);
    // The app's own ear says its phrases into the project whose desk is open.
    useTalkAt(thread ? { thread } : null);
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
    const screenRefused = screenProblem ? (
        <p class="desk-too-big card glass" role="alert">
            {screenProblem}
        </p>
    ) : null;
    const banner =
        !ways?.only && (panel.banner || setup || offers.length > 0 || tooBig || screenRefused) ? (
            <>
                {tooBig}
                {screenRefused}
                {panel.banner}
                {setup}
                {/* «Состояние дома» is off the desk for now (owner 19.12): «Дом» shows the same. Put <HomeStatusCard /> back here to return it. */}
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
    // Компьютер без колонки (docs/plans/onboarding-computer.md, решение 13): стол с карточкой «Сейчас» — первый вид, тот
    // же список — второй, за «Стол / Список»; в узком окне и на телефоне — только список.
    const computer = useOnComputer();
    const deskView = useDeskView();
    // Без колонки столу нечего показать: режимы и орбита были бы о колонке, которой нет. Виджеты «под сценой» —
    // приложения этого компьютера («Лента») — стоят и здесь, под первыми шагами: им колонка не нужна.
    // Широкий виджет «под сценой» (витрина) — во всю свою ширину, под столбцом: в столбце в 560 точек он сжимался
    // (замечание 18 после 0.18.1).
    const soloUnder = (wide: boolean) =>
        ordered
            .filter((widget) => widget.under && !!widget.wide === wide)
            .map((widget) => <WidgetOnDesk key={widget.key} widget={widget} menu={{ hide: () => actions.hide(widget.key), screen: screenItem(widget) }} fresh={isFresh(layout, widget.key)} />);
    // The title «Мой стол ▾» in the top bar picks the desk (decision 11); on a project's desk the line under it counts the
    // works waiting for a yes. Over a project's desk: what was just remembered and «Поставить на стол?».
    const asking = deskContext.works?.filter((work) => work.group === 'asking') ?? [];
    const yours = asking.filter(mayAnswer).length;
    const title = places ? <DeskTitle project={thread} projects={threads?.projects ?? null} waiting={{ yours, others: asking.length - yours }} /> : null;
    // The hub's lines (docs/plans/desk-widgets.md, «The hub»): in the top line of the grid, with what was just remembered
    // and «Поставить на стол?», in every size of the hub and with it taken off. A large hub held them over its ring until
    // 21.12, and two of them left the ring too little room (the owner's variant В).
    const hub = ordered.find((widget) => widget.key === HUB);
    const hubOn = !!hub;
    const hubUp = !onProject && !panel.noStation;
    const topLines =
        onProject || hubUp ? (
            <div class="desk-scene-lines desk-top-lines">
                {hubUp && (hubOn ? <div ref={setHubLinesHost} class="desk-hub-lines" /> : <HubLines ways={ways} />)}
                {(onProject || role !== 'helper') && (
                    <>
                        <RememberedLine />
                        <DeskAsk desk={desk} />
                    </>
                )}
            </div>
        ) : null;
    const head = topLines ? (
        <div class="desk-head">
            {title}
            {topLines}
        </div>
    ) : (
        title
    );
    if (onProject && refusal === 404)
        return (
            <div class="desk-missing">
                <p class="k-sub">{tr.desk.noSuchDesk}</p>
                <Button onClick={() => panel.go('desk', '')}>{tr.desk.myDesk}</Button>
            </div>
        );
    if (panel.noStation && !onProject)
        return (
            <>
                <div class="desk-solo">
                    {title}
                    <ScreenWidgetsButton />
                    {banner}
                    <Shortcuts layout={layout} actions={actions} place="row" />
                    <FirstRun />
                </div>
                {/* The two ways to talk and the showcase as wide as each other, then the narrow widgets of this computer. */}
                <div class="desk-solo-wide">
                    <DeskStart onConnect={panel.openConnect} />
                    {soloUnder(true)}
                </div>
                <div class="desk-solo desk-solo-after">{soloUnder(false)}</div>
            </>
        );
    // Виджеты «под сценой» (`under`) — сразу под колонкой или ДиВи: on the grids they have their cells as all do, and
    // take them first. The hub is a widget on both grids.
    const shown = [...ordered.filter((widget) => widget.under), ...ordered.filter((widget) => !widget.under)];
    const empty = onProject && shown.every((widget) => widget.plugin === 'core' && !!widget.project);
    const draftTile = drafts.tile ? <DraftTile key={drafts.tile.id} draft={drafts.tile} more={drafts.more} /> : null;
    const render = (widget: DeskWidget, menu: WidgetMenu, extra: CellExtra) => (
        <WidgetOnDesk widget={widget} menu={{ ...menu, screen: screenItem(widget) }} fresh={isFresh(layout, widget.key)} {...extra} />
    );
    const hubWays = (children: ComponentChildren) => (
        <DeskContext.Provider value={deskContext}>
            <HubWays.Provider value={ways}>
                <HubLinesHost.Provider value={hubUp && hubOn ? hubLinesHost : null}>{children}</HubLinesHost.Provider>
            </HubWays.Provider>
        </DeskContext.Provider>
    );
    // A phone and a narrow window (docs/plans/desk-widgets.md, «On the phone»): four columns in the phone's own order and
    // sizes; the place around it draws the switch, the hint and «Сделать своё». On the desk alone, the grid only.
    const phone = () =>
        hubWays(
            <PhoneGrid
                widgets={shown}
                layout={repaired ?? layout}
                actions={actions}
                head={ways?.only ? undefined : title}
                lines={
                    <>
                        {topLines}
                        {!onProject && !ways?.only && <Shortcuts layout={layout} actions={actions} place="row" />}
                    </>
                }
                banner={banner}
                draft={draftTile}
                onAdd={ways?.only ? undefined : panel.openAdd}
                tools={<ScreenWidgetsButton />}
                hint={empty ? tr.desk.emptyHint : undefined}
                only={ways?.only}
                render={render}
            />,
        );
    if ((ways?.list || onProject) && (!wide || ways?.only)) return phone();
    if (computer && deskView === 'list' && !(places && wide) && !onProject) {
        return (
            <div class="now-page">
                {banner}
                <h1 class="now-page-title">{tr.now.title}</h1>
                <NowList />
            </div>
        );
    }
    if (!wide) return phone();

    // Широкий экран: the grid (docs/plans/desk-widgets.md, stage 2), the hub a widget in it. A project's desk: no hub,
    // no shortcuts. «+» and «Изменить» stand in the desk's top line on every desk.
    return hubWays(
        <DeskGrid
            desk={desk}
            widgets={shown}
            layout={layout}
            actions={actions}
            head={
                <>
                    {head}
                    {!onProject && <Shortcuts layout={layout} actions={actions} place="row" />}
                </>
            }
            banner={banner}
            draft={draftTile}
            onAdd={panel.openAdd}
            tools={<ScreenWidgetsButton />}
            hint={empty ? tr.desk.emptyHint : undefined}
            render={render}
        />,
    );
}
