// A desk widget «на экране» (float/floats.ts): the page of its window with no frame — the widget itself in the same
// frame as on the desk, on the system's glass, and nothing around it. The window is the box of the widget's size on the
// desk and follows it when the size changes there (docs/plans/desk-widgets.md). It is dragged by
// the widget's head unless «Закрепить» is on; «⋯» and a right click open the system's menu (the DuoWave app's,
// desktop/src-tauri/src/floats.rs): «На рабочий стол (под окнами)», «Поверх окон», «Закрепить», «Открыть в DuoWave», «Убрать с
// экрана». The panel around it (context, plugins) is the same App that draws the desk, without the dock and the top bar:
// the widget needs the same data as on the desk.
//
// The window is never empty (the owner, 22.12: a deleted card left bare glass with nothing to press). While the widget
// loads, and when there is none to draw, the same frame stands there with its name, the reason (float/known.ts), «Убрать»
// and the same menu.

import { useEffect, useState } from 'preact/hooks';

import { api } from '../api';
import { tr } from '../i18n';
import { usePanel } from '../shell/context';
import { deskKeyOf } from '../shell/desk-repair';
import { type DeskWidget, type WidgetSize, useDeskLayout } from '../shell/widgets';
import { boxOf, SIZES } from '../screens/desk-cells';
import { WidgetFrame, WidgetNothing, WidgetSkeleton } from '../ui/widget';
import { dragWindow, fitWindowBox, floatOf, takeOffScreen, useScreenWidgets } from './floats';
import { missingWords, useScreenWidget } from './known';
import './float.css';

/** A frame with no widget of the desk's behind it: the window's own words. */
function standIn(key: string, title: string, size: WidgetSize): DeskWidget {
    return { id: key, key, plugin: 'core', title, size, sizes: SIZES, initial: false, Component: () => null };
}

export function FloatPage({ widget: key }: { widget: string }) {
    const desk = deskKeyOf(usePanel().role.role);
    const [layout] = useDeskLayout(desk);
    const { widget, missing } = useScreenWidget(key);
    const mine = floatOf(useScreenWidgets(), key);
    // The gateway shows it only to others: its frame draws nothing, the window says so.
    const [refused, setRefused] = useState(false);
    const title = widget?.title ?? mine?.title ?? '';
    useEffect(() => {
        if (title) document.title = title;
    }, [title]);
    // Its size on the desk now, else the one it was put on the screen with, else its own.
    const onDesk = layout.cells?.[key]?.size;
    const size = (onDesk && widget?.sizes.includes(onDesk) ? onDesk : undefined) ?? mine?.size ?? widget?.size ?? 'wide';
    const { w, h } = boxOf(size);
    useEffect(() => {
        if (widget) fitWindowBox(w, h);
    }, [!!widget, w, h]);
    const menu = (): void => {
        if (mine) void api.floatMenu(mine.id).catch(() => {});
    };
    // A right click in a text field keeps the system's own menu there (copy, paste).
    const rightClick = (event: MouseEvent): void => {
        if ((event.target as HTMLElement).closest('input, textarea, [contenteditable="true"]')) return;
        event.preventDefault();
        menu();
    };
    const off = (): void => {
        if (mine) void takeOffScreen(mine.id).catch(() => {});
    };
    const words = refused ? tr.ui.screenNotShown : missingWords(missing);
    const frame = { menu: { hide: off, native: menu }, grip: mine?.locked ? undefined : dragWindow, size, placed: true };
    // Before the desk is read the window keeps the box the app opened it with.
    const box = widget ? { width: `${w}px`, height: `${h}px` } : { width: '100vw', height: '100vh' };
    return (
        <div class={`float-page${mine?.locked ? ' is-locked' : ''}`} style={box} onContextMenu={rightClick}>
            {widget && (
                <WidgetFrame widget={widget} onRefused={setRefused} {...frame}>
                    <widget.Component />
                </WidgetFrame>
            )}
            {(!widget || refused) && (
                <WidgetFrame widget={standIn(key, title, size)} {...frame}>
                    {words ? <WidgetNothing words={words} action={mine ? { label: tr.ui.onScreenOff, act: off } : undefined} /> : <WidgetSkeleton />}
                </WidgetFrame>
            )}
        </div>
    );
}

/** The window before the sign-in is known, and signed out: the sign-in is the main window's, and this one shares it. */
export function FloatWaits({ signIn }: { signIn: boolean }) {
    return (
        <div class="float-page" style={{ width: '100vw', height: '100vh' }}>
            <WidgetFrame widget={standIn('waits', '', 'wide')} grip={dragWindow} size="wide" placed>
                {signIn ? <WidgetNothing words={tr.ui.screenSignIn} /> : <WidgetSkeleton />}
            </WidgetFrame>
        </div>
    );
}
