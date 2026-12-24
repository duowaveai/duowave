// Предпросмотр черновика (docs/plans/desk.md, этап 5; docs/plans/voice-creation.md): виджет черновика, как он встанет на
// стол, — его panel.js с шлюза по адресу-токену, данные — из песочницы мастерской. Плитка на столе и «Примерка» зовут
// песочницу на примере (`examples.json`): до «да» черновик в сеть не ходит; мастерская — по сети, как раньше.
//
// panel.js черновика работает в своём окошке — изолированном фрейме (docs/plans/bus.md, «Окошки»; frame/host.tsx):
// ни ключа входа, ни хранилища пульта у него нет, в сеть он не ходит, зовёт только функции своего черновика в
// песочнице. Поэтому показ больше не переспрашивает — даже черновик, сделанный голосом у колонки.

import { useEffect, useState } from 'preact/hooks';

import { DraftTrying as Trying, PanelWindow, api, problemOf } from '../api';
import { AppFrame, probeShape, probeState } from '../frame/host';
import { AppWindow } from '../mcp-view/app-window';
import { WINDOW_TILE, tileSize, tileSizes, windowOfManifest } from '../mcp-view/app-window-model';
import type { FrameShape, FrameSlotEntry } from '../frame/protocol';
import type { SlotContribution } from '../shell/slot';
import type { DeskWidget, WidgetSize } from '../shell/widgets';
import { WidgetFrame, WidgetSkeleton } from '../ui/widget';
import { tr } from '../i18n';
import { gw } from '../via';

/** Черновик сделан голосом у колонки (gateway/src/plugins/workshop/voice.rs: `golos-…`): попросить мог кто угодно. */
export const madeByVoice = (id: string): boolean => id.startsWith('golos-');

/** A draft's window file: `panel.js` when it has one (shown as before), else `window.html`, else none. */
export type WindowFile = 'panel.js' | 'window.html';
export function windowFileOf(files: Array<{ path: string }>): WindowFile | null {
    if (files.some((file) => file.path === 'panel.js')) return 'panel.js';
    return files.some((file) => file.path === 'window.html') ? 'window.html' : null;
}

/** panel.js черновика (или его window.html), как он лежит сейчас. */
export const panelCode = (id: string, file: WindowFile = 'panel.js'): Promise<string> => api.readDraftFile(id, file).then((answer) => answer.content);

/** Код черновика, который покажется: окошко изолировано, спрашивать не о чем. */
export async function trustOwnDraft(id: string, file?: WindowFile): Promise<string> {
    return panelCode(id, file);
}

/** Код черновика сейчас (прежде — «разрешённый уже»: окошко изолировано, разрешать нечего). */
export async function trustedCode(id: string, file?: WindowFile): Promise<string | null> {
    return panelCode(id, file);
}

/** Можно ли показать panel.js черновика: всегда — он работает в окошке, а не в пульте. Ответ — тот текст, что покажется. */
export async function mayRunDraft(id: string, file?: WindowFile): Promise<string | null> {
    return panelCode(id, file);
}

/** A draft's HTML window: its manifest's field, its title and languages; `fill`: a page of the whole place. */
type DraftPage = { window: PanelWindow; title: string; languages?: string[]; fill: boolean };

type DraftManifest = { title?: unknown; languages?: unknown; contributes?: { panel?: { window?: unknown; menu?: { fill?: unknown } | false } } };

const manifestOf = async (id: string): Promise<DraftManifest> => JSON.parse((await api.readDraftFile(id, 'manifest.json')).content) as DraftManifest;

/** The draft's page is of the whole place (`contributes.panel.menu.fill`): shown in a box of its own height. */
const fillsPlace = (manifest: DraftManifest): boolean => {
    const menu = manifest.contributes?.panel?.menu;
    return !!menu && menu.fill === true;
};

async function draftWindow(id: string, page: string): Promise<DraftPage> {
    const manifest = await manifestOf(id);
    const window = windowOfManifest(manifest.contributes?.panel?.window ?? true, id, page) ?? windowOfManifest(true, id, page)!;
    const languages = Array.isArray(manifest.languages) ? manifest.languages.filter((code): code is string => typeof code === 'string') : undefined;
    return { window, title: typeof manifest.title === 'string' ? manifest.title : id, languages, fill: fillsPlace(manifest) };
}

/** Функция черновика — в песочнице мастерской. */
async function callDraft(id: string, fn: string, input: unknown, trying: Trying): Promise<unknown> {
    const report = await api.runDraft(id, fn, input, trying);
    if (!report.ok) throw new Error(report.error ?? tr.drafts.callFailed(fn));
    return report.result;
}

/** Вклад стола из того, что окошко рассказало о себе: id, размер, подпись — для «На стол». */
function contributionOf(entry: FrameSlotEntry, Component: SlotContribution['Component']): SlotContribution {
    return {
        id: entry.id,
        title: entry.title,
        size: entry.size,
        sizes: entry.sizes,
        source: entry.source,
        initial: entry.initial,
        roles: entry.roles,
        ownHead: entry.bare,
        order: entry.order,
        Component,
    };
}

/**
 * Виджет черновика, как он встанет на стол: его panel.js по адресу-токену в своём окошке, данные — из песочницы.
 * `nonce` — показать заново после правки. `code` — panel.js, который покажется: стал другим, пока шлюз отвечал, — показ
 * просит «Показать заново». `trying` — на примере и с обычными настройками (плитка, «Примерка»). `bare` — без рамки
 * виджета: рамку даёт плитка. `onWidget` — какой вклад нашёлся (его id ставится на стол). `window` — вместо виджета окно
 * приложения (его первый раздел) на том же примере: «Развернуть» в «Примерке» (docs/plans/midi.md); `onWindow` — есть ли
 * у черновика окно. `window: 'any'` — окно, если оно есть, иначе виджет: маленькая картинка результата (results/shot.tsx).
 */
export function DraftWidgetPreview({
    id,
    nonce,
    code,
    trying,
    bare,
    onWidget,
    window: asWindow,
    onWindow,
    size,
}: {
    id: string;
    nonce: number;
    code: string;
    trying?: Trying;
    bare?: boolean;
    onWidget?: (contribution: SlotContribution) => void;
    window?: boolean | 'any';
    onWindow?: (has: boolean) => void;
    /** Drawn in this size's box, as on the desk's grid («Примерка», docs/plans/desk-widgets.md); none, as it draws. */
    size?: WidgetSize;
}) {
    const [found, setFound] = useState<{ module: string; styles: string | null; shape: FrameShape; widget?: FrameSlotEntry; fill: boolean } | null>(null);
    const [page, setPage] = useState<DraftPage | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [hidden, setHidden] = useState(false);
    const settings = JSON.stringify(trying?.settings ?? {});
    useEffect(() => {
        let alive = true;
        setError(null);
        setFound(null);
        setPage(null);
        setHidden(false);
        void (async () => {
            try {
                const { module, styles, window: windowPage } = await api.draftPreview(id);
                if (!module && windowPage) {
                    // window.html: an MCP Apps page in its frame, its calls in the Workshop's sandbox.
                    const now = await panelCode(id, 'window.html');
                    if (!alive) return;
                    if (now !== code) throw new Error(tr.drafts.codeChanged);
                    const next = await draftWindow(id, windowPage);
                    if (!alive) return;
                    onWindow?.(next.window.screen);
                    setPage(next);
                    const tile = next.window.tile;
                    const shown = {
                        id: WINDOW_TILE,
                        title: next.title,
                        size: tileSize(tile?.size),
                        sizes: tileSizes(tile?.size, tile?.sizes),
                        initial: tile?.initial ?? false,
                        Component: () => <DraftAppWindow id={id} page={next} mode="tile" trying={trying} />,
                    };
                    onWidget?.(shown);
                    return;
                }
                if (!module) throw new Error(tr.drafts.noDeskWidget);
                // Код сейчас — тот, что собирались показать? Агент мог переписать его, пока шлюз отвечал.
                const now = await panelCode(id);
                if (!alive) return;
                if (now !== code) throw new Error(tr.drafts.codeChanged);
                const shape = await probeShape(id, gw(module), styles ? gw(styles) : null, { ...probeState(id, trying?.settings ?? {}), draft: true });
                if (!alive) return;
                onWindow?.(shape.sections.length > 0);
                const widget = shape.slots['desk.widgets']?.[0];
                if (!widget && !(asWindow === 'any' && shape.sections.length > 0)) throw new Error(tr.drafts.noDeskWidget);
                const fill = !!asWindow && fillsPlace(await manifestOf(id));
                if (!alive) return;
                const next = { module: gw(module), styles: styles ? gw(styles) : null, shape, widget, fill };
                setFound(next);
                if (!widget) return;
                const shown = contributionOf(widget, () => <DraftFrame id={id} found={next} part={{ kind: 'slot', name: 'desk.widgets', id: widget.id }} trying={trying} />);
                onWidget?.(shown);
            } catch (e) {
                if (alive) setError(e instanceof Error && !('status' in e) ? e.message : problemOf(e));
            }
        })();
        return () => {
            alive = false;
        };
    }, [id, nonce, code, settings, trying?.example]);
    if (error) return <p class="t-caption c-dot-offline m-0">{error}</p>;
    if (page) {
        if (hidden) return null;
        if (asWindow === 'any' ? page.window.screen : asWindow)
            return (
                <div class={`fitting-window${page.fill ? ' is-fill' : ''}`}>
                    <DraftAppWindow id={id} page={page} mode="screen" trying={trying} />
                </div>
            );
        const body = <DraftAppWindow id={id} page={page} mode="tile" trying={trying} />;
        if (bare) return body;
        const widget: DeskWidget = {
            id: WINDOW_TILE,
            title: page.title,
            Component: () => body,
            plugin: `package.${id}`,
            key: `preview.${id}`,
            size: tileSize(page.window.tile?.size),
            sizes: tileSizes(page.window.tile?.size, page.window.tile?.sizes),
            initial: true,
        };
        return (
            <div class="widget-agent-preview">
                <WidgetFrame widget={widget} menu={size ? undefined : { hide: () => setHidden(true) }} size={size} placed={!!size}>
                    {body}
                </WidgetFrame>
            </div>
        );
    }
    if (!found && size) return <WidgetSkeleton />;
    if (!found || hidden) return found ? null : <p class="t-caption m-0">{tr.drafts.loadingWidget}</p>;
    const section = found.shape.sections[0];
    if (asWindow && section) {
        return (
            <div class={`fitting-window${found.fill ? ' is-fill' : ''}`}>
                <DraftFrame id={id} found={found} part={{ kind: 'section', id: section.id }} trying={trying} minHeight={320} fill={found.fill} />
            </div>
        );
    }
    if (!found.widget) return null;
    const body = <DraftFrame id={id} found={found} part={{ kind: 'slot', name: 'desk.widgets', id: found.widget.id }} trying={trying} />;
    if (bare) return body;
    const widget: DeskWidget = {
        ...contributionOf(found.widget, () => body),
        plugin: `package.${id}`,
        key: `preview.${id}`,
        size: found.widget.size ?? 'small',
        sizes: found.widget.sizes ?? ['small', 'wide', 'large'],
        initial: true,
    };
    return (
        <div class="widget-agent-preview">
            <WidgetFrame widget={widget} menu={size ? undefined : { hide: () => setHidden(true) }} size={size} placed={!!size}>
                {body}
            </WidgetFrame>
        </div>
    );
}

/** A draft's HTML window: its page by the preview token, its calls in the Workshop's sandbox. */
function DraftAppWindow({ id, page, mode, trying }: { id: string; page: DraftPage; mode: 'screen' | 'tile'; trying?: Trying }) {
    return (
        <AppWindow
            app={id}
            page={page.window.page}
            title={page.title}
            mode={mode}
            fill={page.fill}
            prefersBorder={page.window.prefersBorder}
            languages={page.languages}
            call={(fn, input) => callDraft(id, fn, input, trying ?? {})}
        />
    );
}

/** Окошко черновика: его код в изолированном фрейме, функции — в песочнице мастерской. */
function DraftFrame({
    id,
    found,
    part,
    trying,
    minHeight,
    fill,
}: {
    id: string;
    found: { module: string; styles: string | null };
    part: { kind: 'section'; id: string } | { kind: 'slot'; name: string; id: string };
    trying?: Trying;
    minHeight?: number;
    fill?: boolean;
}) {
    return <AppFrame id={id} module={found.module} styles={found.styles} part={part} draft call={(fn, input) => callDraft(id, fn, input, trying ?? {})} minHeight={minHeight} fill={fill} />;
}
