// Темы пульта — данные, а не код: палитры двух режимов, плотность, шрифт и скругления. Встроенных две: «Стекло» (по
// умолчанию, docs/plans/glass-theme.md) и «Минимал» (docs/plans/desk.md); темы пакетов перекрашивают одну из них. Вид (стол и док или боковая панель) выбирает человек отдельно
// от темы (theme.ts). Встроенную тему регистрирует тот же definePlugin, что зовут плагины (builtin.tsx).
// Файл чистый — без DOM и Preact: его читает и vite.config.ts, чтобы вшить тему по умолчанию в index.html. Поэтому подписи
// здесь русские и без словаря: на язык их переводит пульт по `id` темы (shell.themeNames), см. themeTitle в theme-picker.tsx.

import { SCENES, SceneName } from '../cards/scenes';
import { dataTokensOf, solidOver } from './data-colors';
import { Anchors, floatsOf, glassPaletteFromAnchors, isHex, isLight, mix, paletteFromAnchors } from './theme-colors';

/** Режим внутри темы: тёмный или светлый. */
export type Mode = 'dark' | 'light';

/** Слой фона: живая сцена пульта (cards/scenes.ts) и насколько она видна. */
export interface BackdropLayer {
    scene: SceneName;
    /** 0,1–1: 1 — как есть. */
    opacity: number;
}

/**
 * Рисованный фон за столом (THEMES.md, «Фон»): градиент своих цветов (или от `bg`) и до трёх слоёв сцен поверх —
 * звёзды, сияние, снег… Рисует пульт, тема только называет: тема — данные, кода в ней нет.
 */
export interface Backdrop {
    layers: BackdropLayer[];
    /** 1–3 цвета градиента под сценами; без них — ровный `bg` режима. */
    colors?: string[];
    /** 0–0,8: насколько притушить фон цветом `bg`, чтобы надписи на столе читались. */
    dim: number;
}

/**
 * Палитра одного режима: CSS-токены без «--» — те, что читают стили и экраны (bg, text, accent, pill-own-fg…).
 * Тема-пакет приносит только то, что меняет: остальное берётся у «Минимала».
 */
export type Palette = Record<string, string>;

export interface Theme {
    id: string;
    title: string;
    /** Одна строка в выборе темы: чем она отличается. */
    about: string;
    /** Подписи режимов в выборе темы. */
    modes: Record<Mode, string>;
    /** Строка под выбором режима, если режиму есть что сказать о себе (тёмный «Минимал» — производная светлого). */
    modeNotes?: Partial<Record<Mode, string>>;
    /** Режим, пока человек не выбрал свой; без него — как у системы. */
    defaultMode?: Mode;
    palette: Record<Mode, Palette>;
    /**
     * Материал — всегда 'minimal' (плоские тёплые карточки с линией, капсулы и белые листы; DESIGN.md, «Минимал»).
     * Поле осталось для пакетов, которые его пишут; ставится на `<html data-look>`. Стекло — второй слой, `material`.
     */
    look?: string;
    /**
     * Вид, который тема советует: 'desk' — стол и док, 'sidebar' — боковая панель ('tabbar' прежних пакетов —
     * стол). Вид выбирает человек (theme.ts), а тема его не навязывает.
     */
    layout: string;
    /** Плотность — множитель отступов: 1 — как в DESIGN.md, больше — просторнее. Высоту нажимаемых целей не трогает. */
    density: number;
    /** Шрифт интерфейса — CSS font-family. Файлы шрифта приносит тот, кто приносит тему. */
    font: string;
    /** Скругления, px: панели и карточки, большие поверхности (шит, боковая панель), плавающая панель вкладок. */
    radius: { panel: number; large: number; bar: number };
    /** Три цвета режима, из которых достроена палитра (theme-colors.ts); палитра темы — поверх. */
    colors?: Partial<Record<Mode, Anchors>>;
    /** Рисованный фон режима; нет — ровный `bg`. */
    backdrop?: Partial<Record<Mode, Backdrop>>;
    /**
     * Second material on top of «Минимал» (docs/plans/glass-theme.md): 'glass' — frosted surfaces over a gradient,
     * rules in ui/glass-material.css under `<html data-material="glass">`. Without it the theme is flat, as before.
     */
    material?: 'glass';
    /** Gradients a person can pick for the page's background, each mode on its own (only «Стекло» has them). */
    backgrounds?: ThemeBackground[];
    /** The background of each mode until the person picks one: an id from `backgrounds`. */
    defaultBackground?: Record<Mode, string>;
}

/** One background to pick: the `aurora` gradient and the flat `bg` under it, for each mode. */
export interface ThemeBackground {
    id: string;
    title: string;
    light: { aurora: string; bg: string };
    dark: { aurora: string; bg: string };
}

/**
 * «Минимал» — стиль нового duowave.app (landing-design/minimal, плашки С1–С6): белый фон без сияния и градиентов,
 * тонкие линии, светло-серые карточки #FAFAFA, белые листы и плитки, капсулы; лайм — только у главного действия. Заголовки
 * Inter Tight 300, текст Inter 400/500, код JetBrains Mono (ui/minimal.css).
 * Цвет исполнителя живёт в точках статусов, кольце колонки, свечении за ней и кометах: лайм — своё, янтарь — снаружи,
 * фиолет — агент, серый — выключено. Тёмный режим — сдержанная производная того же вида, не стекло: макета у него нет.
 * Видов два, их выбирает человек: стол и док (основной) и боковая панель (theme.ts).
 */
export const MINIMAL: Theme = {
    id: 'minimal',
    title: 'Минимал',
    about: 'Тонкие линии, светлые карточки, лайм — только у «Сказать»',
    modes: { dark: 'Тёмный', light: 'Светлый' },
    look: 'minimal',
    layout: 'desk',
    density: 1,
    font: "'Inter Panel', 'Inter', system-ui, -apple-system, 'Segoe UI', sans-serif",
    radius: { panel: 16, large: 20, bar: 20 },
    palette: {
        light: {
            // Основа: почти белый фон дизайн-системы без сияния (холст «Один интерфейс», 30.11), текст, вторичный 56 %,
            // приглушённый 38 %
            bg: '#FDFCFC',
            aurora: 'none',
            text: '#000000',
            sub: 'rgba(0, 0, 0, 0.56)',
            mute: 'rgba(0, 0, 0, 0.38)',
            // Карточка — светло-серая #FAFAFA (решение владельца 08.11.2026) с линией, без стекла: блика, тени нет
            'glass-bg': '#FAFAFA',
            // Карточка дизайн-системы: пузырь фразы в чате, плитка значка в строке (kit/kit.css, --k-card)
            card: '#F5F3F1',
            'glass-border': '#ECE9E6',
            'glass-hi': 'transparent',
            'glass-shadow': '0 0 0 rgba(0, 0, 0, 0)',
            'glass-blur': '0px',
            // То, что плавает (панель вкладок, боковая панель, шит), — белый лист с линией и мягкой тенью
            'strong-bg': '#FFFFFF',
            'strong-border': '#ECE9E6',
            'strong-hi': 'transparent',
            'strong-shadow': '0 10px 40px rgba(0, 0, 0, 0.05)',
            'strong-blur': '0px',
            'menu-bg': '#FFFFFF',
            divider: '#ECE9E6',
            'row-line': '#F1EFED',
            track: '#EFECE9',
            'icon-bg': '#FFFFFF',
            'chip-bg': '#F3F1EF',
            'field-bg': '#FFFFFF',
            'hover-bg': '#FAF9F8',
            // Акцент — лайм, только у главного действия; текст лаймового смысла — глубокий оливковый
            accent: '#B6F36A',
            'accent-hi': '#A3E635',
            'on-accent': '#0B0F0A',
            'accent-text': '#3F6212',
            'talk-shadow': '0 6px 18px rgba(132, 204, 22, 0.32)',
            'talk-shadow-hi': '0 8px 26px rgba(132, 204, 22, 0.46)',
            // Вторая кнопка — чёрная
            'ink-bg': '#0B0F0A',
            'ink-hi': '#262626',
            'ink-fg': '#FFFFFF',
            // Исполнители (С1, статусы): работает — лайм, снаружи — янтарь, агент — фиолет, нет — камень
            'bar-own': '#84CC16',
            'bar-yandex': '#F59E0B',
            'bar-agent': '#8B5CF6',
            'bar-off': '#A8A29E',
            'pill-own-fg': '#3F6212',
            'pill-own-bg': '#EEF8DF',
            'pill-yandex-fg': '#92400E',
            'pill-yandex-bg': '#FCF1DE',
            'pill-agent-fg': '#5B21B6',
            'pill-agent-bg': '#F1ECFE',
            'pill-off-fg': 'rgba(0, 0, 0, 0.56)',
            'pill-off-bg': '#F3F1EF',
            'dot-offline': '#C8321F',
            // Слои памяти (окно «Память»): дом — бирюзовый, личное персонажа — розовый, из пакета — синий с замком.
            // Лайм, янтарь и фиолет не берутся: они значат «кто отвечает».
            'mem-home-fg': '#0F5F59',
            // Выбор — белая капсула с тенью на тёплой дорожке (вкладки панели, сегменты)
            'seg-on-bg': '#FFFFFF',
            'seg-on-fg': '#000000',
            'seg-off-fg': 'rgba(0, 0, 0, 0.56)',
            'seg-shadow': '0 1px 3px rgba(0, 0, 0, 0.08)',
            'radio-on-bg': '#000000',
            'radio-on-fg': '#FFFFFF',
            'radio-off': 'rgba(0, 0, 0, 0.2)',
            // Сцена дашборда: подписи и узлы — белые, орбита — тонкая тёплая линия, свечение за колонкой
            'label-bg': '#FFFFFF',
            'label-border': '#ECE9E6',
            'label-hi': 'transparent',
            'label-shadow': '0 2px 10px rgba(0, 0, 0, 0.04)',
            'node-hi': 'transparent',
            'node-shadow': '0 4px 14px rgba(0, 0, 0, 0.06)',
            'soft-own': 'rgba(132, 204, 22, 0.45)',
            'soft-yandex': 'rgba(245, 158, 11, 0.45)',
            'soft-agent': 'rgba(139, 92, 246, 0.4)',
            'soft-off': 'rgba(168, 162, 158, 0.4)',
            'on-badge': '#FFFFFF',
            orbit: '#E2DDD8',
            'orbit-hi': '#84CC16',
            'glow-rest': '#E7E5E4',
            'glow-opacity': '0.45',
            scrim: 'rgba(28, 25, 23, 0.18)',
            grabber: '#E2DDD8',
            'station-shadow': '0.22',
        },
        dark: {
            // Тот же вид в сумерках: тёплый почти чёрный фон, карточки на тон светлее, линии — ещё на тон
            bg: '#11100F',
            aurora: 'none',
            text: '#F5F3F1',
            sub: 'rgba(245, 243, 241, 0.6)',
            mute: 'rgba(245, 243, 241, 0.4)',
            'glass-bg': '#1A1918',
            card: '#1F1D1C',
            'glass-border': '#2A2826',
            'glass-hi': 'transparent',
            'glass-shadow': '0 0 0 rgba(0, 0, 0, 0)',
            'glass-blur': '0px',
            'strong-bg': '#201F1D',
            'strong-border': '#2E2C2A',
            'strong-hi': 'transparent',
            'strong-shadow': '0 10px 40px rgba(0, 0, 0, 0.35)',
            'strong-blur': '0px',
            'menu-bg': '#201F1D',
            divider: '#2A2826',
            'row-line': '#262422',
            track: '#262422',
            'icon-bg': '#242220',
            'chip-bg': '#262422',
            'field-bg': '#151413',
            'hover-bg': '#242220',
            accent: '#B6F36A',
            'accent-hi': '#C5F78A',
            'on-accent': '#0B0F0A',
            'accent-text': '#B6F36A',
            'talk-shadow': '0 6px 18px rgba(132, 204, 22, 0.22)',
            'talk-shadow-hi': '0 8px 26px rgba(132, 204, 22, 0.32)',
            'ink-bg': '#F5F3F1',
            'ink-hi': '#FFFFFF',
            'ink-fg': '#11100F',
            'bar-own': '#A3E635',
            'bar-yandex': '#FBBF24',
            'bar-agent': '#A78BFA',
            'bar-off': '#8A8580',
            'pill-own-fg': '#BEF264',
            'pill-own-bg': 'rgba(163, 230, 53, 0.12)',
            'pill-yandex-fg': '#FCD34D',
            'pill-yandex-bg': 'rgba(251, 191, 36, 0.12)',
            'pill-agent-fg': '#C4B5FD',
            'pill-agent-bg': 'rgba(167, 139, 250, 0.14)',
            'pill-off-fg': 'rgba(245, 243, 241, 0.6)',
            'pill-off-bg': '#262422',
            'dot-offline': '#FF8A75',
            'mem-home-fg': '#8FD8CA',
            'seg-on-bg': '#33312E',
            'seg-on-fg': '#F5F3F1',
            'seg-off-fg': 'rgba(245, 243, 241, 0.6)',
            'seg-shadow': '0 1px 3px rgba(0, 0, 0, 0.4)',
            'radio-on-bg': '#F5F3F1',
            'radio-on-fg': '#11100F',
            'radio-off': 'rgba(245, 243, 241, 0.26)',
            'label-bg': '#201F1D',
            'label-border': '#2E2C2A',
            'label-hi': 'transparent',
            'label-shadow': '0 2px 10px rgba(0, 0, 0, 0.3)',
            'node-hi': 'transparent',
            'node-shadow': '0 4px 14px rgba(0, 0, 0, 0.4)',
            'soft-own': 'rgba(163, 230, 53, 0.4)',
            'soft-yandex': 'rgba(251, 191, 36, 0.4)',
            'soft-agent': 'rgba(167, 139, 250, 0.4)',
            'soft-off': 'rgba(138, 133, 128, 0.4)',
            'on-badge': '#11100F',
            orbit: '#3A3734',
            'orbit-hi': '#A3E635',
            'glow-rest': '#3A3734',
            'glow-opacity': '0.32',
            scrim: 'rgba(0, 0, 0, 0.5)',
            grabber: '#3A3734',
            'station-shadow': '0.5',
        },
    },
};

/** A colored blob of the background: `r, g, b` and its strength in the middle. */
type Blob = [rgb: string, alpha: number];

/**
 * A glass background (canvas «DuoWave: проба нового стиля», 06.12): a soft white light top left, three colored blobs
 * (top right, bottom right, bottom left) over a vertical gradient of three tones. Pure CSS, painted once on <body>.
 * Owner 06.12, after trying them in the panel: «менее яркие», the colors showed too much. So the blobs are at
 * `SOFT` of the canvas's strength, and the bottom tone is pulled halfway to the middle one.
 */
export function glassAurora(white: number, a: Blob, b: Blob, c: Blob, base: [string, string, string]): string {
    const blob = (at: string, [rgb, alpha]: Blob, reach: number): string =>
        `radial-gradient(circle at ${at}, rgba(${rgb}, ${Math.round(alpha * SOFT * 1000) / 1000}) 0%, rgba(${rgb}, 0) ${reach}%)`;
    return [
        `radial-gradient(circle at 12% 14%, rgba(255, 255, 255, ${white}) 0%, rgba(255, 255, 255, 0) 46%)`,
        blob('88% 22%', a, 48),
        blob('80% 72%', b, 52),
        blob('18% 84%', c, 46),
        `linear-gradient(180deg, ${base[0]} 0%, ${base[1]} 40%, ${mix(base[2], base[1], 0.5)} 100%)`,
    ].join(', ');
}

/** How much of the canvas's color the blobs keep. */
const SOFT = 0.5;


const LILAC = '154, 108, 240';
const TEAL = '120, 165, 183';
const ROSE = '187, 130, 129';

/**
 * The backgrounds of «Стекло»: «Без цвета» (owner 06.12: «выбор вообще без цвета»), a flat neutral tone with no
 * gradient, then the five gradients of the canvas boards, softened. «Без цвета» is the default of both modes (owner
 * 06.12: «дефолтные цвета без градиента и в тёмной и в светлой»); the gradients are a choice.
 */
export const GLASS_BACKGROUNDS: ThemeBackground[] = [
    {
        id: 'plain',
        title: 'Без цвета',
        light: { bg: '#ECEBEA', aurora: 'none' },
        dark: { bg: '#161617', aurora: 'none' },
    },
    {
        id: 'lilac',
        title: 'Сирень',
        light: { bg: '#E3E0E6', aurora: glassAurora(0.85, [TEAL, 0.26], [ROSE, 0.22], [LILAC, 0.14], ['#E7E5E8', '#E3E0E6', '#C6BFC9']) },
        dark: { bg: '#16141B', aurora: glassAurora(0.07, [TEAL, 0.24], [ROSE, 0.2], [LILAC, 0.24], ['#1C1A21', '#16141B', '#0E0D12']) },
    },
    {
        id: 'dawn',
        title: 'Рассвет',
        light: { bg: '#EFE3E0', aurora: glassAurora(0.85, ['245, 157, 85', 0.24], ['201, 63, 84', 0.14], [LILAC, 0.12], ['#F3ECE8', '#EFE3E0', '#D9C7CC']) },
        dark: { bg: '#1A1416', aurora: glassAurora(0.06, ['245, 157, 85', 0.22], ['201, 63, 84', 0.2], [LILAC, 0.16], ['#211A1C', '#1A1416', '#100C0E']) },
    },
    {
        id: 'mint',
        title: 'Мята',
        light: { bg: '#DFE8E6', aurora: glassAurora(0.85, ['39, 157, 128', 0.22], ['34, 133, 178', 0.18], ['182, 243, 106', 0.2], ['#E6ECEA', '#DFE8E6', '#BFD0CD']) },
        dark: { bg: '#111816', aurora: glassAurora(0.06, ['39, 157, 128', 0.26], ['34, 133, 178', 0.2], ['182, 243, 106', 0.12], ['#161D1C', '#111816', '#0B0F0E']) },
    },
    {
        id: 'sky',
        title: 'Небо',
        light: { bg: '#DFE4EE', aurora: glassAurora(0.85, ['98, 126, 234', 0.24], ['36, 170, 158', 0.14], [LILAC, 0.16], ['#E6E9EF', '#DFE4EE', '#C3CBDC']) },
        dark: { bg: '#12151D', aurora: glassAurora(0.06, ['98, 126, 234', 0.3], ['36, 170, 158', 0.16], [LILAC, 0.2], ['#171B24', '#12151D', '#0C0E14']) },
    },
    {
        id: 'sand',
        title: 'Песок',
        light: { bg: '#E6E1DA', aurora: glassAurora(0.85, ['240, 196, 65', 0.22], [ROSE, 0.2], [TEAL, 0.16], ['#ECE9E4', '#E6E1DA', '#CDC4B8']) },
        dark: { bg: '#181512', aurora: glassAurora(0.06, ['240, 196, 65', 0.18], [ROSE, 0.2], [TEAL, 0.16], ['#1F1C18', '#181512', '#0F0D0B']) },
    },
];

const GLASS_DEFAULT_BACKGROUND: Record<Mode, string> = { light: 'plain', dark: 'plain' };
const PLAIN = GLASS_BACKGROUNDS.find((entry) => entry.id === 'plain')!;

/** The background of a mode by id; an unknown id is the theme's default, and that failing, the first. */
export function backgroundOf(theme: Theme, mode: Mode, id?: string | null): ThemeBackground | null {
    const list = theme.backgrounds ?? [];
    return list.find((entry) => entry.id === id) ?? list.find((entry) => entry.id === theme.defaultBackground?.[mode]) ?? list[0] ?? null;
}

/**
 * Glass surfaces of one mode, shared by «Стекло» and voice themes on glass (theme-colors.ts derives the same names).
 * A surface is see-through only where ui/glass-material.css blurs what is under it. The desk's widgets are frosted there
 * (docs/plans/desk-widgets.md); `widget-bg` is the sheet of an app's window and of a widget in «Минимал», and the dotted
 * stage that shows a widget keeps today's opaque look (`stage-bg`, `stage-dot`).
 */
const GLASS_LIGHT: Palette = {
    ...MINIMAL.palette.light,
    bg: PLAIN.light.bg,
    aurora: PLAIN.light.aurora,
    text: '#111111',
    sub: '#5F5C63',
    mute: 'rgba(17, 17, 17, 0.42)',
    // Cards: white 56 % with a white line and a soft shadow, blurred
    'glass-bg': 'rgba(255, 255, 255, 0.56)',
    card: 'rgba(255, 255, 255, 0.5)',
    'glass-border': 'rgba(255, 255, 255, 0.52)',
    'glass-hi': 'rgba(255, 255, 255, 0.6)',
    'glass-shadow': '0 14px 30px rgba(170, 170, 170, 0.24)',
    'glass-blur': '22px',
    // Second buttons, fields and tiles on a card: white 72 %
    'strong-bg': 'rgba(255, 255, 255, 0.72)',
    'strong-border': 'rgba(255, 255, 255, 0.6)',
    'strong-hi': 'transparent',
    'strong-shadow': '0 14px 30px rgba(120, 110, 100, 0.18)',
    'strong-blur': '26px',
    // What floats (dock, top bar, windows, sheets): the page's own bg one step lighter, blur 26 (floatsOf)
    ...floatsOf(PLAIN.light.bg),
    divider: 'rgba(17, 17, 17, 0.08)',
    'row-line': 'rgba(17, 17, 17, 0.06)',
    track: 'rgba(17, 17, 17, 0.06)',
    'icon-bg': 'rgba(255, 255, 255, 0.72)',
    'chip-bg': 'rgba(17, 17, 17, 0.06)',
    'field-bg': 'rgba(255, 255, 255, 0.78)',
    'hover-bg': 'rgba(255, 255, 255, 0.5)',
    'pill-off-fg': '#5F5C63',
    'pill-off-bg': 'rgba(17, 17, 17, 0.06)',
    // Selected: a black capsule, white text
    'seg-on-bg': '#111111',
    'seg-on-fg': '#FFFFFF',
    'seg-off-fg': '#5F5C63',
    'seg-shadow': '0 4px 12px rgba(0, 0, 0, 0.14)',
    'ink-bg': '#111111',
    'ink-hi': '#2A2A2A',
    'radio-on-bg': '#111111',
    'label-bg': 'rgba(255, 255, 255, 0.72)',
    'label-border': 'rgba(255, 255, 255, 0.6)',
    orbit: 'rgba(17, 17, 17, 0.14)',
    // An app window's sheet, the stage that shows a widget, and the desk's dots (a touch darker over a gradient)
    'widget-bg': '#FFFFFF',
    'stage-bg': '#FDFCFC',
    'stage-dot': '#E4E0DB',
    'desk-dot': 'rgba(17, 17, 17, 0.12)',
};

const GLASS_DARK: Palette = {
    ...MINIMAL.palette.dark,
    bg: PLAIN.dark.bg,
    aurora: PLAIN.dark.aurora,
    text: '#F5F3F7',
    sub: '#A9A5AF',
    mute: 'rgba(245, 243, 247, 0.42)',
    'glass-bg': 'rgba(255, 255, 255, 0.07)',
    card: 'rgba(255, 255, 255, 0.08)',
    'glass-border': 'rgba(255, 255, 255, 0.1)',
    'glass-hi': 'rgba(255, 255, 255, 0.06)',
    'glass-shadow': '0 18px 40px rgba(0, 0, 0, 0.35)',
    'glass-blur': '22px',
    'strong-bg': 'rgba(255, 255, 255, 0.11)',
    'strong-border': 'rgba(255, 255, 255, 0.12)',
    'strong-hi': 'transparent',
    'strong-shadow': '0 18px 40px rgba(0, 0, 0, 0.4)',
    'strong-blur': '26px',
    ...floatsOf(PLAIN.dark.bg),
    divider: 'rgba(255, 255, 255, 0.1)',
    'row-line': 'rgba(255, 255, 255, 0.07)',
    track: 'rgba(255, 255, 255, 0.07)',
    'icon-bg': 'rgba(255, 255, 255, 0.11)',
    'chip-bg': 'rgba(255, 255, 255, 0.08)',
    'field-bg': 'rgba(255, 255, 255, 0.08)',
    'hover-bg': 'rgba(255, 255, 255, 0.06)',
    'pill-off-fg': '#A9A5AF',
    'pill-off-bg': 'rgba(255, 255, 255, 0.08)',
    // Selected: a light capsule, dark text
    'seg-on-bg': '#F5F3F7',
    'seg-on-fg': '#111111',
    'seg-off-fg': '#A9A5AF',
    'seg-shadow': '0 4px 12px rgba(0, 0, 0, 0.4)',
    'ink-bg': '#F5F3F7',
    'ink-hi': '#FFFFFF',
    'ink-fg': '#111111',
    'radio-on-bg': '#F5F3F7',
    'radio-on-fg': '#111111',
    'label-bg': 'rgba(255, 255, 255, 0.11)',
    'label-border': 'rgba(255, 255, 255, 0.12)',
    orbit: 'rgba(255, 255, 255, 0.16)',
    'on-badge': '#111111',
    'widget-bg': '#201F1D',
    'stage-bg': '#11100F',
    'stage-dot': '#2A2826',
    'desk-dot': 'rgba(255, 255, 255, 0.1)',
};

/**
 * «Стекло» (owner, 06.12.2026): the default theme. Frosted cards and floating sheets over a soft gradient with
 * colored blobs, a black capsule for what is selected (light in the dark mode), Inter 700 headings. Five backgrounds
 * to pick, each mode on its own. The material stays «Минимал» underneath: glass is a second layer of rules
 * (ui/glass-material.css), so screens are not redrawn and «Минимал» keeps its look.
 */
export const GLASS: Theme = {
    id: 'glass',
    title: 'Стекло',
    about: 'Матовые карточки на мягком градиенте',
    modes: { dark: 'Тёмный', light: 'Светлый' },
    look: 'minimal',
    material: 'glass',
    layout: 'desk',
    density: 1,
    font: MINIMAL.font,
    radius: { panel: 22, large: 24, bar: 32 },
    palette: { light: GLASS_LIGHT, dark: GLASS_DARK },
    backgrounds: GLASS_BACKGROUNDS,
    defaultBackground: GLASS_DEFAULT_BACKGROUND,
};

/** Тема, которая стоит, пока человек не выбрал другую, и на которую пульт откатывается, если выбранной нет. */
export const DEFAULT_THEME = GLASS;

/** Значение для CSS: тема — чужие данные (плагин), поэтому `;`, `{`, `}` и `<` не пропускаем — правило не сломать. */
const safe = (value: string): string => value.replace(/[;{}<]/g, '');

/** Объявления темы в одном режиме: color-scheme, палитра, шрифт, плотность и скругления — всё CSS-токенами. */
export function themeDeclarations(theme: Theme, mode: Mode, background?: string | null): string {
    const picked = theme.backgrounds ? backgroundOf(theme, mode, background) : null;
    const tokens: Record<string, string> = {
        ...theme.palette[mode],
        ...(picked ? picked[mode] : {}),
        // What floats takes the tint of the background picked, as the themes of three colours do (D4 of chat-look).
        ...(picked && theme.material === 'glass' ? floatsOf(picked[mode].bg) : {}),
        font: theme.font,
        density: String(theme.density),
        'r-panel': `${theme.radius.panel}px`,
        'r-panel-desk': `${theme.radius.large}px`,
        'r-bar': `${theme.radius.bar}px`,
    };
    // The colours of data, made from the mode's own (data-colors.ts): `series-1…6`, `tone-up/down/flat`.
    Object.assign(tokens, dataTokensOf(tokens));
    const lines = Object.entries(tokens)
        .filter(([name]) => /^[a-z][a-z0-9-]*$/.test(name))
        .map(([name, value]) => `--${name}: ${safe(value)};`);
    return [`color-scheme: ${mode};`, ...lines].join(' ');
}

/** The three colours of a theme's mode as `#rrggbb`, its picked background laid in: what a widget's builder is told. */
export function threeColors(theme: Theme, mode: Mode, background?: string | null): { accent: string; bg: string; text: string } {
    const picked = theme.backgrounds ? backgroundOf(theme, mode, background) : null;
    const tokens: Record<string, string> = { ...theme.palette[mode], ...(picked ? picked[mode] : {}) };
    const ground = mode === 'light' ? '#ffffff' : '#000000';
    const bg = solidOver(tokens.bg, ground) ?? ground;
    const text = solidOver(tokens.text, bg) ?? (mode === 'light' ? '#000000' : '#ffffff');
    // Keys in the order the gateway keeps them (theme.ts compares what it wrote with what it reads back).
    return { accent: solidOver(tokens.accent, bg) ?? text, bg, text };
}

/**
 * Тема по умолчанию для index.html — до загрузки скриптов, чтобы первая отрисовка была в цвет: тёмный режим на
 * :root, светлый — по data-theme. Выбранная тема (theme.ts) перекрывает её правилом посильнее.
 */
export function bootCss(theme: Theme): string {
    return `:root { ${themeDeclarations(theme, 'dark')} }\n:root[data-theme='light'] { ${themeDeclarations(theme, 'light')} }`;
}

/**
 * Что знать загрузчику в index.html о теме по умолчанию: её id, режим, если он у неё свой, и материал — атрибутами
 * на <style id="theme-boot">. Значения проверены здесь, в разметку они попадают как есть.
 */
export function bootAttributes(theme: Theme): string {
    const mode = theme.defaultMode ? ` data-mode="${theme.defaultMode}"` : '';
    const material = theme.material === 'glass' ? ' data-material="glass"' : '';
    return `data-id="${theme.id.replace(/[^a-z0-9-]/g, '')}" data-look="minimal"${material}${mode}`;
}

/** Правило выбранной темы: специфичнее bootCss, поэтому побеждает его независимо от порядка в документе. */
export function activeCss(theme: Theme, mode: Mode, background?: string | null): string {
    return `html:root[data-theme] { ${themeDeclarations(theme, mode, background)} }`;
}

const isRecord = (value: unknown): value is Record<string, unknown> => !!value && typeof value === 'object' && !Array.isArray(value);

/** Только строковые токены с именами из строчных букв, цифр и «-» — остальное тема-пакет не приносит. */
function paletteOf(value: unknown): Palette {
    const palette: Palette = {};
    if (!isRecord(value)) return palette;
    for (const [token, tokenValue] of Object.entries(value)) {
        if (/^[a-z][a-z0-9-]*$/.test(token) && typeof tokenValue === 'string') palette[token] = tokenValue;
    }
    return palette;
}

const clamp = (value: unknown, min: number, max: number, fallback: number): number =>
    typeof value === 'number' && Number.isFinite(value) ? Math.min(max, Math.max(min, value)) : fallback;

const isMode = (value: unknown): value is Mode => value === 'dark' || value === 'light';

/** Три цвета режима: все три — `#rrggbb`, иначе их нет. */
function anchorsOf(value: unknown): Anchors | null {
    if (!isRecord(value)) return null;
    const { bg, text, accent } = value;
    return isHex(bg) && isHex(text) && isHex(accent) ? { bg, text, accent } : null;
}

/** Фон режима: `{ scene }` — один слой, `{ layers: [...] }` — до трёх; незнакомые сцены отброшены. */
function backdropOf(value: unknown): Backdrop | null {
    if (!isRecord(value)) return null;
    const given = Array.isArray(value.layers) ? value.layers : typeof value.scene === 'string' ? [{ scene: value.scene, opacity: value.opacity }] : [];
    const layers: BackdropLayer[] = [];
    for (const layer of given) {
        if (!isRecord(layer) || typeof layer.scene !== 'string' || !(SCENES as string[]).includes(layer.scene)) continue;
        layers.push({ scene: layer.scene as SceneName, opacity: clamp(layer.opacity, 0.1, 1, 1) });
        if (layers.length === 3) break;
    }
    const colors = Array.isArray(value.colors) ? value.colors.filter(isHex).slice(0, 3) : [];
    if (layers.length === 0 && colors.length === 0) return null;
    return { layers, ...(colors.length > 0 ? { colors } : {}), dim: clamp(value.dim, 0, 0.8, 0) };
}

/**
 * Тема из пакета (kind: theme или плагин с contributes.themes) — чужие данные, поэтому каждое поле проверяется, а чего
 * нет, берётся у «Минимала». Палитра режима — три цвета (`colors`), достроенные до всех токенов, а без них — «Минимал»
 * того же режима; `palette` темы ложится поверх. Материал — «Минимал»; с `"material": "glass"` тема на стекле:
 * основа — «Стекло», поверхности из трёх цветов прозрачные, фон — градиент (theme-colors.ts). Вид — только известный: 'sidebar' или
 * стол (THEMES.md). Фон (`backdrop`) — один на оба режима или свой у каждого (`{ dark, light }`).
 */
export function normalizeTheme(raw: unknown): Theme | null {
    if (!isRecord(raw)) return null;
    const id = typeof raw.id === 'string' && /^[a-z0-9-]{1,40}$/.test(raw.id) ? raw.id : null;
    const title = typeof raw.title === 'string' ? raw.title.trim().slice(0, 40) : '';
    const rawColors = isRecord(raw.colors) ? raw.colors : {};
    const colors: Partial<Record<Mode, Anchors>> = {};
    for (const mode of ['dark', 'light'] as const) {
        const anchors = anchorsOf(rawColors[mode]);
        if (anchors) colors[mode] = anchors;
    }
    if (!id || !title || (!isRecord(raw.palette) && !colors.dark && !colors.light)) return null;
    // «material»: «glass» — a theme made on glass (owner 06.12: new voice themes are glass, those made before stay flat).
    const glass = raw.material === 'glass';
    const base = glass ? GLASS : MINIMAL;
    const rawPalette = isRecord(raw.palette) ? raw.palette : {};
    const modes = isRecord(raw.modes) ? raw.modes : {};
    const notes = isRecord(raw.modeNotes) ? raw.modeNotes : {};
    const radius = isRecord(raw.radius) ? raw.radius : {};
    const modeNotes: Partial<Record<Mode, string>> = {};
    for (const mode of ['dark', 'light'] as const) if (typeof notes[mode] === 'string') modeNotes[mode] = (notes[mode] as string).slice(0, 160);
    const rawBackdrop = isRecord(raw.backdrop) ? raw.backdrop : null;
    const backdrop: Partial<Record<Mode, Backdrop>> = {};
    for (const mode of ['dark', 'light'] as const) {
        const own = rawBackdrop && ('dark' in rawBackdrop || 'light' in rawBackdrop) ? rawBackdrop[mode] : rawBackdrop;
        const found = backdropOf(own);
        if (found) backdrop[mode] = found;
    }
    const paletteFor = (mode: Mode): Palette => {
        const anchors = colors[mode];
        // Цвета смысла — у «Минимала» того же света, что фон: светлый фон в тёмном режиме — светлые.
        const meaning = MINIMAL.palette[anchors && isLight(anchors.bg) ? 'light' : anchors ? 'dark' : mode];
        // On glass the backdrop's own colors become the gradient under the glass; its scenes stay on top of it.
        const derived = !anchors
            ? base.palette[mode]
            : glass
              ? glassPaletteFromAnchors(anchors, meaning, backdrop[mode]?.colors)
              : paletteFromAnchors(anchors, meaning);
        return { ...derived, ...paletteOf(rawPalette[mode]) };
    };
    return {
        id,
        title,
        about: typeof raw.about === 'string' ? raw.about.slice(0, 120) : '',
        modes: {
            dark: typeof modes.dark === 'string' ? modes.dark.slice(0, 20) : base.modes.dark,
            light: typeof modes.light === 'string' ? modes.light.slice(0, 20) : base.modes.light,
        },
        modeNotes,
        defaultMode: isMode(raw.defaultMode) ? raw.defaultMode : undefined,
        look: 'minimal',
        ...(glass ? { material: 'glass' as const } : {}),
        palette: { dark: paletteFor('dark'), light: paletteFor('light') },
        layout: raw.layout === 'sidebar' ? 'sidebar' : 'desk',
        density: clamp(raw.density, 0.8, 1.5, 1),
        font: typeof raw.font === 'string' && raw.font.trim() ? raw.font.slice(0, 200) : base.font,
        radius: {
            panel: clamp(radius.panel, 0, 48, base.radius.panel),
            large: clamp(radius.large, 0, 56, base.radius.large),
            bar: clamp(radius.bar, 0, 48, base.radius.bar),
        },
        ...(colors.dark || colors.light ? { colors } : {}),
        ...(backdrop.dark || backdrop.light ? { backdrop } : {}),
    };
}
