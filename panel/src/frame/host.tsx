// Окошко приложения со стороны пульта (docs/plans/bus.md, «Окошки»): изолированный фрейм `sandbox="allow-scripts"` с
// frame.html, мост к нему и разведка — что приложение приносит в пульт (разделы, виджеты), не пуская его код в пульт.
// Чьё окошко, пульт знает по самому фрейму: функции зовутся только у этого приложения (их ещё раз проверяет шлюз —
// contributes.panel.calls), картинки — только его, MIDI — его канал. Темой, размером и настройками окошко живёт по
// словам пульта.

import { FunctionComponent, h } from 'preact';
import { useEffect, useRef, useState } from 'preact/hooks';

import { api, can, fetchBusPreview, fetchPluginFile } from '../api';
import { usePluginVersion } from '../plugins/versions';
import { onAppWord } from '../plugins/words';
import { useApi, useLive, useSettings, useStation } from '../sdk';
import { channelOf } from '../sdk/midi';
import { cancelTask, tasksOf, watchTasks } from '../tasks/state';
import { appAddress, mediaUrl, modelBytes } from './media';
import { MediaClosed, openMedia } from '../media/viewer';
import { askRightsForApp, recordForApp, rightsOfApp, shareFromApp } from './share';
import type { PanelPlugin } from '../shell/registry';
import { PageWaits } from '../shell/page-waits';
import { addressOf, appTitle, isPageOf, type SectionDef } from '../shell/sections';
import type { SlotContribution } from '../shell/slot';
import { useTheme } from '../shell/theme';
import { usePanel } from '../shell/context';
import { openPlacesOf } from '../shell/places-open';
import { ask } from '../ui/confirm';
import { IconPackage } from '../icons';
import { icons } from '../sdk';
import { FramePart, FrameShape, FrameState, FromFrame, ToFrame, ours } from './protocol';
import { useWidgetSize, WidgetProblem, WidgetSkeleton } from '../ui/widget';
import { tileSize, tileSizes } from '../mcp-view/app-window-model';
import { language, offeredLanguage, tr, useLanguage } from '../i18n';

/** Страница окошка — пульта же, не через проход: её код один на всех. */
const FRAME_PAGE = '/panel/frame.html';
/** Разведка ждёт ответа не дольше. */
const PROBE_MS = 15_000;
/** Окошко не выше — дальше прокрутка внутри. */
const MAX_HEIGHT = 4000;

function themeNow(): FrameState['theme'] {
    const attrs: Record<string, string> = {};
    for (const [key, value] of Object.entries(document.documentElement.dataset)) if (value != null) attrs[key] = value;
    return { css: document.getElementById('theme')?.textContent ?? '', attrs };
}

function post(frame: HTMLIFrameElement | null, message: ToFrame): void {
    // Окошко без своего происхождения: адресовать его можно только «*» — и только ему, по ссылке на его окно.
    frame?.contentWindow?.postMessage(message, '*');
}

/** Окошко, вставленное в пульт: создаётся скрытым для разведки или видимым для раздела и виджета. */
function makeFrame(hidden: boolean): HTMLIFrameElement {
    const frame = document.createElement('iframe');
    frame.setAttribute('sandbox', 'allow-scripts');
    frame.setAttribute('referrerpolicy', 'no-referrer');
    frame.setAttribute('loading', 'eager');
    frame.src = FRAME_PAGE;
    frame.className = 'app-frame';
    if (hidden) {
        frame.setAttribute('aria-hidden', 'true');
        frame.tabIndex = -1;
        frame.style.cssText = 'position:absolute;width:1px;height:1px;border:0;opacity:0;pointer-events:none;left:-9999px;top:0';
    }
    return frame;
}

/** Что приложение приносит в пульт: его модуль загружается в скрытом окошке и описывает себя словами. */
export function probeShape(id: string, module: string, styles: string | null | undefined, state: FrameState): Promise<FrameShape> {
    return new Promise((resolve, reject) => {
        const frame = makeFrame(true);
        let done = false;
        const finish = (): void => {
            done = true;
            window.removeEventListener('message', onMessage);
            window.clearTimeout(timer);
            frame.remove();
        };
        const onMessage = (event: MessageEvent): void => {
            if (event.source !== frame.contentWindow || !ours(event.data)) return;
            const message = event.data as FromFrame;
            if (message.type === 'duowave:ready') post(frame, { type: 'duowave:init', module, styles, part: { kind: 'probe' }, state });
            else if (message.type === 'duowave:shape') {
                finish();
                resolve(message.shape);
            } else if (message.type === 'duowave:failed') {
                finish();
                reject(new Error(message.message));
            }
        };
        const timer = window.setTimeout(() => {
            if (done) return;
            finish();
            reject(new Error(tr.frame.probeSilent(id)));
        }, PROBE_MS);
        window.addEventListener('message', onMessage);
        document.body.appendChild(frame);
    });
}

/** Состояние пульта, каким его видит приложение `id`. */
function useFrameState(id: string, draft: boolean): FrameState {
    const version = usePluginVersion(id);
    const settings = useSettings(id);
    const station = useStation();
    const live = useLive();
    const theme = useTheme();
    const locale = useLanguage();
    return {
        locale,
        pack: offeredLanguage(locale),
        app: id,
        version,
        settings,
        permissions: ['plugins.manage', 'station.view', 'journal.view', 'settings.edit'].filter((permission) => can(permission)),
        station: { device: station.device, name: station.name, online: station.online, mode: station.mode, role: station.role },
        live: { connected: live.connected, presence: live.presence as Record<string, unknown> },
        theme: { ...themeNow(), attrs: { ...themeNow().attrs, theme: theme.mode } },
        draft,
    };
}

/**
 * Окошко приложения в пульте: его раздел или вклад в слот, нарисованный его кодом в изолированном фрейме. `call` — как
 * звать его функции (у черновика — песочница мастерской). `fill` — a page of the whole place: the frame is as tall as
 * what it stands in and scrolls inside.
 */
export function AppFrame({
    id,
    module,
    styles,
    part,
    draft = false,
    call,
    minHeight = 48,
    fill = false,
}: {
    id: string;
    module: string;
    styles?: string | null;
    part: Exclude<FramePart, { kind: 'probe' }>;
    draft?: boolean;
    call?: (fn: string, input: unknown) => Promise<unknown>;
    minHeight?: number;
    fill?: boolean;
}) {
    const box = useRef<HTMLDivElement>(null);
    const frameRef = useRef<HTMLIFrameElement | null>(null);
    const [height, setHeight] = useState(minHeight);
    const [failed, setFailed] = useState<string | null>(null);
    // On the desk's grid (docs/plans/desk-widgets.md, stage 3): the box is the cells', a skeleton stands in it until
    // the tile has drawn, and an error stays inside it with «Повторить».
    const size = useWidgetSize();
    const boxed = !!size || fill;
    const [ready, setReady] = useState(false);
    const [opened, setOpened] = useState(0);
    const [measured, setMeasured] = useState<{ width: number; height: number } | null>(null);
    useEffect(() => {
        const spot = box.current;
        if (!size || !spot || typeof ResizeObserver === 'undefined') {
            setMeasured(null);
            return undefined;
        }
        const tell = (): void => {
            const rect = spot.getBoundingClientRect();
            const next = { width: Math.round(rect.width), height: Math.round(rect.height) };
            setMeasured((old) => (old && old.width === next.width && old.height === next.height ? old : next));
        };
        const watch = new ResizeObserver(tell);
        watch.observe(spot);
        tell();
        return () => watch.disconnect();
    }, [size]);
    const panel = usePanel();
    const panelRef = useRef(panel);
    panelRef.current = panel;
    const own = useApi(id);
    // A page is told the address inside it; a draft has none, the address there is the workshop's.
    const link = part.kind === 'section' && !draft && isPageOf(id, part.id, panel.section) ? panel.link : null;
    const state: FrameState = {
        ...useFrameState(id, draft),
        ...(size && measured ? { box: { size, ...measured } } : {}),
        ...(fill ? { fill } : {}),
        ...(part.kind === 'section' ? { place: { tab: link?.tab || null, item: link?.item || null } } : {}),
    };
    const stateRef = useRef(state);
    stateRef.current = state;
    const callRef = useRef(call ?? ((fn: string, input: unknown) => own.call(fn, input)));
    callRef.current = call ?? ((fn: string, input: unknown) => own.call(fn, input));

    useEffect(() => {
        setReady(false);
        setFailed(null);
        const frame = makeFrame(false);
        frame.title = tr.frame.frameTitle(appTitle(id));
        frame.style.cssText = `width:100%;border:0;display:block;height:${minHeight}px;background:transparent;color-scheme:inherit`;
        frameRef.current = frame;
        box.current?.appendChild(frame);
        let started = false;
        const midi = channelOf(id, draft);
        let midiHeld = false;
        let stopWatch: (() => void) | null = null;
        let stopEvents: (() => void) | null = null;
        // Долгие задачи приложения (tasks/state.ts): пульт читает их, только пока окошко следит (`useTask`).
        let stopTasks: (() => void) | null = null;
        const tellTasks = (): void => post(frame, { type: 'duowave:tasks-state', tasks: tasksOf(id).tasks.map(({ app: _app, ...task }) => task) });
        const midiState = () => ({
            state: midi.state,
            via: midi.via,
            why: midi.why,
            inputs: midi.inputs,
            outputs: midi.outputs,
            input: midi.input,
            output: midi.output,
            delayMs: midi.delayMs,
            browserPossible: 'requestMIDIAccess' in navigator,
        });
        const answer = (seq: number, work: Promise<unknown>): void => {
            work.then(
                (value) => post(frame, { type: 'duowave:answer', seq, ok: true, value }),
                (error) => post(frame, { type: 'duowave:answer', seq, ok: false, error: error instanceof Error ? error.message : String(error) }),
            );
        };
        const onMessage = (event: MessageEvent): void => {
            if (event.source !== frame.contentWindow || !ours(event.data)) return;
            const message = event.data as FromFrame;
            switch (message.type) {
                case 'duowave:ready':
                    // Окошко загрузилось заново (его код перешёл куда-то своим адресом) — второй раз ему ничего не дают.
                    if (started) {
                        setFailed(tr.frame.reloadedItself);
                        frame.remove();
                        return;
                    }
                    started = true;
                    post(frame, { type: 'duowave:init', module, styles, part, state: stateRef.current });
                    break;
                case 'duowave:size':
                    setHeight(Math.max(minHeight, Math.min(MAX_HEIGHT, Math.ceil(message.height))));
                    // Its first size: it has drawn.
                    setReady(true);
                    break;
                case 'duowave:failed':
                    setFailed(message.message);
                    break;
                case 'duowave:call':
                    answer(message.seq, callRef.current(String(message.fn), message.input ?? {}));
                    break;
                case 'duowave:file':
                    // A picture of the home folder (`useFolderFile`): made small, as the app for whoever looks.
                    answer(
                        message.seq,
                        message.address
                            ? fetchBusPreview(id, String(message.address), Math.min(Math.max(Number(message.size) || 960, 64), 2048))
                            : fetchPluginFile(id, String(message.name)),
                    );
                    break;
                case 'duowave:share':
                    // «Поделиться»: окно пульта с тем, что уходит и куда; черновику отдавать нечего.
                    answer(message.seq, draft ? Promise.reject(new Error(tr.share.draftNoShare)) : shareFromApp(id, message.request ?? {}));
                    break;
                case 'duowave:record':
                    // Микрофон открывает пульт, не окошко; запись ложится в папку приложения.
                    answer(message.seq, draft ? Promise.reject(new Error(tr.share.draftNoFolder)) : recordForApp(id, message.options ?? {}));
                    break;
                case 'duowave:rights':
                    // Связи, что приложение просит в манифесте: что уже разрешено; «ask» — один лист «Разрешить всё».
                    answer(message.seq, draft ? Promise.resolve({ asked: [], pending: 0 }) : message.op === 'ask' ? askRightsForApp(id) : rightsOfApp(id));
                    break;
                case 'duowave:settings-save':
                    // Свои настройки из окна (ключ сервиса, канал): пишет пульт, как в окне настроек приложения.
                    answer(
                        message.seq,
                        draft
                            ? Promise.reject(new Error(tr.share.draftSettings))
                            : can('plugins.manage')
                              ? api.setPackageSettings(id, (message.values ?? {}) as Record<string, unknown>).then(() => true)
                              : Promise.reject(new Error(tr.share.settingsAdminOnly)),
                    );
                    break;
                case 'duowave:media':
                    // Видео и звук своей папки: ключ движка показа за это приложение, шлюз отдаёт с перемоткой.
                    answer(message.seq, draft ? Promise.reject(new Error(tr.media.draftNoFolder)) : mediaUrl(id, String(message.name)));
                    break;
                case 'duowave:model-bytes':
                    // 3D-модель своей папки для `Model3D` окошка: байты целиком, сеть у окошка закрыта.
                    answer(message.seq, draft ? Promise.reject(new Error(tr.media.draftNoFolder)) : modelBytes(id, String(message.name)));
                    break;
                case 'duowave:open-media':
                    // Своё — в просмотрщике пульта, поверх всего пульта; ключи — за это приложение (его связи).
                    answer(message.seq, draft ? Promise.reject(new Error(tr.media.draftNoFolder)) : openForApp(id, message.items, message.options));
                    break;
                case 'duowave:midi-file':
                    answer(message.seq, message.file instanceof Blob ? api.midiRead(message.file) : Promise.reject(new Error(tr.frame.notAFile)));
                    break;
                case 'duowave:ask':
                    answer(
                        message.seq,
                        ask({
                            title: tr.frame.asks(appTitle(id), String(message.options?.title ?? '').slice(0, 120)),
                            text: message.options?.text ? String(message.options.text).slice(0, 600) : undefined,
                            ok: message.options?.ok ? String(message.options.ok).slice(0, 40) : undefined,
                            danger: !!message.options?.danger,
                        }),
                    );
                    break;
                case 'duowave:go': {
                    const now = panelRef.current;
                    const to = addressOf(id, String(message.section));
                    const tab = message.tab ? String(message.tab) : undefined;
                    const item = message.item ? String(message.item) : undefined;
                    // `replace`: a change that is no place of its own (a filter) takes the step of the history it is at.
                    // Only on the page open now: to leave it is always a step, and what is not saved is asked about.
                    if (message.replace && isPageOf(id, String(message.section), now.section)) now.openItem(to, tab ?? '', item ?? null, {}, true);
                    else now.go(to, tab, item);
                    break;
                }
                case 'duowave:places':
                    // A draft stands in no menu yet.
                    if (!draft) openPlacesOf(id);
                    break;
                case 'duowave:tasks':
                    // У черновика на примере задач нет: долгую работу ведёт только поставленное приложение.
                    if (message.op === 'retain' && !stopTasks) {
                        if (draft) post(frame, { type: 'duowave:tasks-state', tasks: [] });
                        else stopTasks = watchTasks(id, tellTasks);
                    } else if (message.op === 'release' && stopTasks) {
                        stopTasks();
                        stopTasks = null;
                    }
                    break;
                case 'duowave:task-cancel':
                    answer(message.seq, cancelTask(id, String(message.id)));
                    break;
                case 'duowave:midi': {
                    const args = Array.isArray(message.args) ? message.args : [];
                    if (message.op === 'retain' && !midiHeld) {
                        midiHeld = true;
                        midi.retain();
                        stopWatch = midi.watch(() => post(frame, { type: 'duowave:midi-state', state: midiState() }));
                        stopEvents = midi.on((midiEvent) => post(frame, { type: 'duowave:midi-event', event: midiEvent }));
                        post(frame, { type: 'duowave:midi-state', state: midiState() });
                    } else if (message.op === 'release' && midiHeld) {
                        midiHeld = false;
                        stopWatch?.();
                        stopEvents?.();
                        midi.releaseRef();
                    } else if (midiHeld) {
                        if (message.op === 'choose') midi.choose(String(args[0]));
                        else if (message.op === 'press') midi.press(Number(args[0]), args[1] == null ? undefined : Number(args[1]));
                        else if (message.op === 'release-note') midi.release(Number(args[0]));
                        else if (message.op === 'send' && args[0] && typeof args[0] === 'object') midi.send(args[0] as Parameters<typeof midi.send>[0]);
                        else if (message.op === 'play' && Array.isArray(args[0])) midi.play(args[0] as Array<[number, number, number, number]>, args[1] ? String(args[1]) : undefined);
                        else if (message.op === 'stop') midi.stop();
                        else if (message.op === 'browser') void midi.useBrowser();
                    }
                    break;
                }
            }
        };
        window.addEventListener('message', onMessage);
        // A word of the app's own answer to what a person said (plugins/words.ts); a draft answers nobody.
        const stopWords = draft ? null : onAppWord(id, (word) => started && post(frame, { type: 'duowave:word', word }));
        return () => {
            window.removeEventListener('message', onMessage);
            stopWords?.();
            stopTasks?.();
            if (midiHeld) {
                stopWatch?.();
                stopEvents?.();
                midi.releaseRef();
            }
            frame.remove();
            frameRef.current = null;
        };
    }, [id, module, styles, JSON.stringify(part), draft, opened, boxed]);

    // Перемены пульта — окошку: тема, настройки, номер перемены его пакета.
    const stateKey = JSON.stringify(state);
    useEffect(() => {
        post(frameRef.current, { type: 'duowave:state', state });
    }, [stateKey]);

    useEffect(() => {
        // In a box the frame fills it and scrolls inside (frame/frame.css, `is-boxed`, `is-filled`); else it is as tall as
        // it draws.
        if (frameRef.current) frameRef.current.style.height = boxed ? '100%' : `${height}px`;
    }, [height, boxed, opened]);

    if (boxed)
        return (
            <div class={`app-frame-box is-boxed${ready && !failed ? '' : ' is-waiting'}`}>
                <div ref={box} class="app-frame-spot" />
                {!ready && !failed && <div class="app-frame-over">{size ? <WidgetSkeleton /> : <PageWaits />}</div>}
                {failed && (
                    <div class="app-frame-over">
                        <WidgetProblem title={tr.frame.tileFailed} reason={failed} retry={() => setOpened((n) => n + 1)} />
                    </div>
                )}
            </div>
        );
    return (
        <div class="app-frame-box">
            <div ref={box} />
            {failed && <p class="t-caption m-0 c-dot-offline">{tr.frame.didNotOpen} {failed}</p>}
        </div>
    );
}

/** Окно приложения просит показать своё в просмотрщике пульта: пути своей папки или адреса `files/…` (их проверит
 *  шина — по связям приложения, за того, кто смотрит). Ответ — где человек закрыл. */
function openForApp(app: string, items: unknown, options?: { start?: number; at?: number }): Promise<MediaClosed> {
    return Promise.resolve().then(() => {
        const asked = (Array.isArray(items) ? items : [items]).slice(0, 200) as Array<{ name?: unknown; title?: unknown } | string>;
        const list = asked.map((item) => {
            const name = typeof item === 'string' ? item : String(item?.name ?? '');
            const title = typeof item === 'object' && item?.title ? String(item.title).slice(0, 200) : undefined;
            return { address: appAddress(app, name), title };
        });
        const at = Number(options?.at);
        return openMedia(list, { app, start: Math.max(0, Number(options?.start) || 0), at: Number.isFinite(at) && at > 0 ? at : undefined });
    });
}

/** Значок по имени, которым его назвало окошко. */
function iconOf(name?: string) {
    return (name && (icons as Record<string, unknown>)[name]) || IconPackage;
}

/**
 * Плагин пульта из того, что окошко рассказало о себе: разделы и вклады — окошки его же кода. `id` — пакет, `key` —
 * имя плагина в реестре.
 */
export function framedPlugin(key: string, id: string, module: string, styles: string | null | undefined, shape: FrameShape, fill = false): PanelPlugin {
    const sections: SectionDef[] = shape.sections.map((section) => {
        const Screen: FunctionComponent = () => h(AppFrame, { id, module, styles, part: { kind: 'section', id: section.id }, minHeight: 240, fill });
        return {
            id: section.id,
            title: section.title,
            icon: iconOf(section.icon) as SectionDef['icon'],
            iconName: section.icon,
            order: section.order ?? 500,
            nav: section.nav,
            permission: section.permission,
            fill,
            Screen,
        };
    });
    const slots: Record<string, SlotContribution[]> = {};
    for (const [name, list] of Object.entries(shape.slots)) {
        slots[name] = list.map((entry) => {
            const Component: FunctionComponent = () => h(AppFrame, { id, module, styles, part: { kind: 'slot', name, id: entry.id } });
            return {
                id: entry.id,
                title: entry.title,
                icon: entry.icon ? (iconOf(entry.icon) as SlotContribution['icon']) : undefined,
                order: entry.order,
                permission: entry.permission,
                // What the frame says is checked: a size of the four, else the panel's default (docs/plans/desk-widgets.md).
                size: entry.size === undefined ? undefined : tileSize(entry.size),
                sizes: tileSizes(entry.size ?? 'small', entry.sizes),
                source: entry.source,
                initial: entry.initial,
                roles: entry.roles,
                // A tile that drew its own frame (`bare`) draws its own top line too: the desk's frame shows no name over it.
                ownHead: entry.bare,
                under: entry.under,
                Component: Component as SlotContribution['Component'],
            };
        });
    }
    return { id: key, sections, slots };
}

/** Состояние для разведки: без пульта вокруг, одни настройки и тема. */
export function probeState(id: string, settings: Record<string, unknown>): FrameState {
    return {
        locale: language(),
        pack: offeredLanguage(language()),
        app: id,
        version: 0,
        settings,
        permissions: [],
        station: { device: null, name: '', online: false, mode: null, role: 'gateway' },
        live: { connected: false, presence: {} },
        theme: themeNow(),
        draft: false,
    };
}
