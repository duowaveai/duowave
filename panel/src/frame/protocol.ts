// Окошко приложения (docs/plans/bus.md, «Окошки»): код пульта не встроенного приложения работает в изолированном
// фрейме — `sandbox="allow-scripts"` без своего происхождения, `connect-src 'none'` (gateway/src/panel/controller.rs).
// В шлюз и к другим он ходит только через пульт: сообщения ниже. Пульт знает, чьё окошко, по самому фрейму, а не по
// словам в сообщении: приложение говорит только за себя.

import type { OfferedLanguage } from '../i18n/languages';

/** Что показать в окошке: узнать, что приложение приносит (разведка), его раздел или вклад в слот. */
export type FramePart = { kind: 'probe' } | { kind: 'section'; id: string } | { kind: 'slot'; name: string; id: string };

/** Что пульт рассказывает окошку о себе: только то, что приложению можно знать. */
export interface FrameState {
    app: string;
    /** Номер перемены его пакета (plugins/versions.ts): перечитать своё. */
    version: number;
    settings: Record<string, unknown>;
    permissions: string[];
    station: { device: string | null; name: string; online: boolean; mode: string | null; role: 'gateway' | 'helper' };
    /** Канал пульта открыт ли и как слышно колонки — без запросов людей. */
    live: { connected: boolean; presence: Record<string, unknown> };
    /** Тема: правило токенов и атрибуты <html>. */
    theme: { css: string; attrs: Record<string, string> };
    /** Черновик на примере: клавиатура — экранная, сеть — пример. */
    draft: boolean;
    /** Язык пульта (docs/plans/i18n.md): код BCP 47 — `ru`, `en`… Окошко говорит на нём (`useLocale`, `useT`). */
    locale: string;
    /**
     * The pack that language comes from, as the panel knows it (docs/plans/panel-languages.md): the window has no network
     * to ask the gateway, only the pack's module is let in. None for a language of the panel's own build.
     */
    pack?: OfferedLanguage | null;
    /**
     * A tile on the desk's grid or on the computer's screen (docs/plans/desk-widgets.md, stage 3): its size and the box
     * it draws in, in points. The box never grows: what is taller scrolls inside. None outside a box.
     */
    box?: TileBox;
    /**
     * A page of the whole place (`contributes.panel.menu.fill`, docs/plans/app-places.md): the frame is as tall as the
     * place between the top bar and the dock, what is taller scrolls inside.
     */
    fill?: boolean;
    /** The address inside the app's own page, `#/<page>/<tab>/<item>`: which of its places is open. None for a tile. */
    place?: FramePlace;
}

/** A place inside an app's page: a chat of a messenger, an episode of a feed. */
export interface FramePlace {
    tab: string | null;
    item: string | null;
}

/** A tile's size on the desk and the box it draws in. */
export interface TileBox {
    size: 'small' | 'wide' | 'tall' | 'large';
    width: number;
    height: number;
}

/** Раздел или вклад, как окошко его описывает пульту: без кода, только слова и значок по имени. */
export interface FrameSection {
    id: string;
    title: string;
    icon: string;
    order?: number;
    nav?: 'main' | 'more' | 'link';
    permission?: string;
}

export interface FrameSlotEntry {
    id: string;
    title?: string;
    icon?: string;
    order?: number;
    permission?: string;
    /** On the desk: small 2×2, wide 4×2, tall 2×4 or large 4×4 cells (docs/plans/desk-widgets.md). */
    size?: 'small' | 'wide' | 'tall' | 'large';
    /** The sizes it takes; none, small, wide and large. */
    sizes?: Array<'small' | 'wide' | 'tall' | 'large'>;
    source?: string;
    initial?: boolean;
    roles?: Array<'gateway' | 'helper'>;
    bare?: boolean;
    under?: boolean;
}

export interface FrameShape {
    sections: FrameSection[];
    slots: Record<string, FrameSlotEntry[]>;
}

/** Слоты, куда окошко может принести своё: стол, главная, вкладки «Дома». */
export const FRAME_SLOTS = ['desk.widgets', 'home.cards', 'house.tabs'];

/** Пульт → окошко. */
export type ToFrame =
    | { type: 'duowave:init'; module: string; styles?: string | null; part: FramePart; state: FrameState }
    | { type: 'duowave:state'; state: FrameState }
    | { type: 'duowave:answer'; seq: number; ok: boolean; value?: unknown; error?: string }
    | { type: 'duowave:midi-state'; state: FrameMidiState }
    | { type: 'duowave:midi-event'; event: unknown }
    | { type: 'duowave:tasks-state'; tasks: FrameTask[] }
    /** A word of the app's own answer to what a person said (`tell`, plugins/words.ts). */
    | { type: 'duowave:word'; word: string };

/** Окошко → пульт. */
export type FromFrame =
    | { type: 'duowave:ready' }
    | { type: 'duowave:shape'; shape: FrameShape }
    | { type: 'duowave:failed'; message: string }
    | { type: 'duowave:size'; height: number }
    | { type: 'duowave:call'; seq: number; fn: string; input: unknown }
    | { type: 'duowave:file'; seq: number; name: string; address?: string; size?: number }
    | { type: 'duowave:media'; seq: number; name: string }
    | { type: 'duowave:model-bytes'; seq: number; name: string }
    | { type: 'duowave:open-media'; seq: number; items: Array<{ name: string; title?: string }>; options?: { start?: number; at?: number } }
    | { type: 'duowave:rights'; seq: number; op: 'state' | 'ask' }
    | { type: 'duowave:settings-save'; seq: number; values: Record<string, unknown> }
    | { type: 'duowave:share'; seq: number; request: { file?: string; text?: string; title?: string } }
    | { type: 'duowave:record'; seq: number; options: { title?: string; text?: string; maxSeconds?: number } }
    | { type: 'duowave:midi-file'; seq: number; file: Blob }
    | { type: 'duowave:ask'; seq: number; options: { title: string; text?: string; ok?: string; danger?: boolean } }
    | { type: 'duowave:go'; section: string; tab?: string; item?: string; replace?: boolean }
    | { type: 'duowave:places' }
    | { type: 'duowave:midi'; op: string; args?: unknown[] }
    | { type: 'duowave:tasks'; op: 'retain' | 'release' }
    | { type: 'duowave:task-cancel'; seq: number; id: string };

/**
 * Долгая задача своего приложения, как её видит окошко (gateway/src/tasks): то же, что отдаёт шлюз, без `app` — окошко
 * видит только свои.
 */
export interface FrameTask {
    id: string;
    title: string;
    state: 'running' | 'done' | 'failed' | 'cancelled' | 'interrupted';
    percent?: number;
    text: string;
    result?: unknown;
    error?: string;
    cancelRequested: boolean;
    startedAt: number;
    updatedAt: number;
    endedAt?: number;
}

/** Клавиатура приложения, как её видит окошко: то же, что `useMidi()` в пульте, без методов. */
export interface FrameMidiState {
    state: string;
    via: string;
    why: string | null;
    inputs: Array<{ id: string; name: string }>;
    outputs: Array<{ id: string; name: string }>;
    input: { id: string; name: string } | null;
    output: { id: string; name: string } | null;
    delayMs: number | null;
    browserPossible: boolean;
}

/** Сообщение — наше: объект с `type`, начинающимся с «duowave:». */
export function ours(data: unknown): data is { type: string } {
    return !!data && typeof data === 'object' && typeof (data as { type?: unknown }).type === 'string' && (data as { type: string }).type.startsWith('duowave:');
}
