// Вид карточки (`look`, gateway/src/bus/cards.rs): цвета фона градиентом, своя картинка фоном и живая сцена пульта —
// дождь, снег, солнце, звёзды, волны (scenes.ts). Красит весь виджет: рамка стола даёт карточке контекст `WidgetPaint`;
// где рамки нет (черновик, чат), карточка красит свою коробку сама.
// On the desk only what means something is drawn (docs/plans/desk-widgets.md, decision 7): a sky in the panel's own
// colours, still, or a picture of the content under a veil (`deskLookOf`, `DeskLookLayers`). The chat keeps the whole
// look. The layers are the kit's (kit/areas/cards.css).

import { createContext } from 'preact';
import { useContext, useEffect, useRef } from 'preact/hooks';

import { useMediaSrc } from '../media/links';
import { isSky, runScene, SCENE_COLORS, SCENES, SceneName, SKY_COLORS, SkyName } from './scenes';
import '../kit/areas/cards.css';
import './cards.css';

export interface CardLook {
    scene?: SceneName;
    colors?: string[];
    /**
     * `name` of the app's folder or `address` of the home's. `src` and `soft` are the panel's own, never read from an
     * app (`lookOf`): the station's music paints its frame with its cover, soft (docs/plans/desk-widgets.md).
     */
    picture?: { name?: string; address?: string; src?: string; soft?: boolean };
    /** Цвет текста: light — светлый (по умолчанию), dark — тёмный на светлом фоне. */
    ink?: 'light' | 'dark';
}

/** Вид, которым пульт умеет красить: незнакомое отброшено, пусто — null. */
export function lookOf(raw: unknown): CardLook | null {
    if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return null;
    const given = raw as Record<string, unknown>;
    const look: CardLook = {};
    if (typeof given.scene === 'string' && (SCENES as string[]).includes(given.scene)) look.scene = given.scene as SceneName;
    if (Array.isArray(given.colors)) {
        const colors = given.colors.filter((color): color is string => typeof color === 'string' && /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.test(color)).slice(0, 3);
        if (colors.length > 0) look.colors = colors;
    }
    const picture = given.picture as { name?: unknown; address?: unknown } | undefined;
    if (picture && typeof picture === 'object') {
        if (typeof picture.name === 'string' && picture.name) look.picture = { name: picture.name };
        else if (typeof picture.address === 'string' && picture.address.startsWith('files/')) look.picture = { address: picture.address };
    }
    if (given.ink === 'dark' || given.ink === 'light') look.ink = given.ink;
    return look.scene || look.colors || look.picture ? look : null;
}

/**
 * The look's background colours: its own, else the scene's, else a calm dark. A sky with no colours of its own (the
 * weather gives none) is dark by night, as on the desk.
 */
function colorsOf(look: CardLook): string[] {
    if (look.colors) return look.colors;
    if (!look.scene) return ['#2b2f3a', '#454b59'];
    if (isSky(look.scene) && nightOf(look)) return SKY_COLORS[look.scene].night;
    return SCENE_COLORS[look.scene];
}

/** Фон вида градиентом. */
export function gradientOf(look: CardLook): string {
    const colors = colorsOf(look);
    return colors.length === 1 ? colors[0] : `linear-gradient(160deg, ${colors.join(', ')})`;
}

/** Яркость цвета для глаза (WCAG, 0 — чёрный, 1 — белый). */
function luminance(color: string): number {
    let hex = color.replace('#', '');
    if (hex.length === 3) hex = hex.replace(/./g, (c) => c + c);
    const channel = (at: number): number => {
        const value = parseInt(hex.slice(at, at + 2), 16) / 255;
        return value <= 0.03928 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
    };
    return 0.2126 * channel(0) + 0.7152 * channel(2) + 0.0722 * channel(4);
}

/**
 * Каким текстом писать по фону и надо ли его притушить. Цвет текста — свой у вида или по яркости фона: светлый фон —
 * тёмный текст. Край градиента, на котором текст не прочтётся (белый текст на светлом краю, тёмный на тёмном),
 * пульт притушивает тенью: вид не зависит от темы пульта и всегда читается.
 */
export function inkOf(look: CardLook): { ink: 'light' | 'dark'; shade: 'soft' | 'strong' } {
    const levels = colorsOf(look).map(luminance);
    const average = levels.reduce((sum, level) => sum + level, 0) / levels.length;
    const ink = look.ink ?? (average > 0.45 && !look.picture ? 'dark' : 'light');
    const clash = ink === 'light' ? Math.max(...levels) > 0.55 : Math.min(...levels) < 0.18;
    return { ink, shade: clash ? 'strong' : 'soft' };
}

/** Стабильный случай сцены по приложению: у погоды одни и те же облака после перерисовки. */
function seedOf(text: string): number {
    let hash = 2166136261;
    for (let i = 0; i < text.length; i += 1) hash = Math.imul(hash ^ text.charCodeAt(i), 16777619);
    return hash >>> 0;
}

function SceneCanvas({ scene, seed, still = false }: { scene: SceneName; seed: number; still?: boolean }) {
    const canvas = useRef<HTMLCanvasElement>(null);
    useEffect(() => {
        if (!canvas.current) return undefined;
        return runScene(canvas.current, scene, seed, 2, still);
    }, [scene, seed, still]);
    return <canvas ref={canvas} class="k-cards-look-scene" />;
}

function Backdrop({ app, picture }: { app: string; picture: NonNullable<CardLook['picture']> }) {
    // The media engine's key (gateway/media), as the app for whoever looks: a home folder's photo made small, the app's
    // own picture as it is. A picture the panel already has (`src`) is drawn as it is.
    const target = picture.src ? null : (picture.address ?? (picture.name ? `files/app/${app}/${picture.name}` : null));
    const { src, retry } = useMediaSrc(target, { app, size: picture.address ? 960 : undefined });
    const shown = picture.src ?? src;
    return shown ? <img class="k-cards-look-picture" src={shown} alt="" onError={picture.src ? undefined : retry} /> : null;
}

/** Слои вида за содержимым: градиент, фото, сцена, тень для текста. */
export function LookLayers({ app, look }: { app: string; look: CardLook }) {
    const { ink, shade } = inkOf(look);
    return (
        <div class="k-cards-look" aria-hidden="true" style={{ background: gradientOf(look) }}>
            {look.picture && <Backdrop app={app} picture={look.picture} />}
            {look.scene && <SceneCanvas scene={look.scene} seed={seedOf(`${app}:${look.scene}`)} />}
            <div class="k-cards-look-shade" data-ink={ink} data-shade={shade} />
        </div>
    );
}

/**
 * A look as the desk draws it (docs/plans/desk-widgets.md, decision 7, colour by meaning): a sky, or a picture of the
 * content. The app's own colours and the decorative scenes are not drawn there; they only tell day from night.
 */
export interface DeskLook {
    sky: SkyName | null;
    night: boolean;
    picture: NonNullable<CardLook['picture']> | null;
}

/** Night by the colours an app gave, else by the scene (a clear night is stars), else by this computer's clock. */
function nightOf(look: CardLook): boolean {
    if (look.scene === 'stars') return true;
    if (look.colors) return look.colors.map(luminance).reduce((sum, level) => sum + level, 0) / look.colors.length < 0.1;
    const hour = new Date().getHours();
    return hour < 6 || hour >= 19;
}

/** What the desk draws of a look; null — nothing, the widget keeps the desk's own material. */
export function deskLookOf(look: CardLook | null): DeskLook | null {
    if (!look) return null;
    const sky = look.scene && isSky(look.scene) ? look.scene : null;
    if (!sky && !look.picture) return null;
    const night = nightOf(look);
    // The sun is not drawn by night: a clear night is stars.
    return { sky: sky === 'sun' && night ? 'stars' : sky, night, picture: look.picture ?? null };
}

/** The layers of a desk look: the panel's sky, still, or the picture under a veil; text over them is light. */
export function DeskLookLayers({ app, look }: { app: string; look: DeskLook }) {
    const colors = look.sky ? SKY_COLORS[look.sky][look.night ? 'night' : 'day'] : ['#30343d', '#1c1f26'];
    return (
        <div class={`k-cards-look is-desk${look.picture ? ' has-picture' : ''}${look.picture?.soft ? ' is-soft' : ''}`} aria-hidden="true" style={{ background: `linear-gradient(180deg, ${colors[0]}, ${colors[1]})` }}>
            {look.picture && <Backdrop app={app} picture={look.picture} />}
            {look.sky && !look.picture && <SceneCanvas scene={look.sky} seed={seedOf(`${app}:${look.sky}`)} still />}
            <div class="k-cards-look-veil" />
        </div>
    );
}

/** Рамка стола даёт карточке, чем покрасить весь виджет; null — рамки нет, карточка красит себя сама. */
export const WidgetPaint = createContext<((paint: { app: string; look: CardLook } | null) => void) | null>(null);

/**
 * Вид карточки отдан рамке виджета, если она есть: вернёт true — красит рамка; false — пусть карточка красит себя.
 */
export function usePaint(app: string, look: CardLook | null): boolean {
    const paint = useContext(WidgetPaint);
    const key = look ? JSON.stringify(look) : '';
    useEffect(() => {
        if (!paint) return undefined;
        paint(look ? { app, look } : null);
        return () => paint(null);
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [paint, app, key]);
    return Boolean(paint);
}
