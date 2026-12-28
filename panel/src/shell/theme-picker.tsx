// «Вид пульта» (Настройки → Оформление): вид, режим и тема в этом браузере (docs/plans/desk.md). Вид — стол и док или
// боковая панель — схемой раскладки; режим — сегментом; тема — встроенный «Минимал» и темы пакетов, которые его
// перекрашивают. Администратор может сделать свою тему на основе выбранной — черновиком в «Плагины» → «Мастерская».

import { can, sessionStore } from '../api';
import { KCheck } from '../kit/icons';
import { Row } from '../kit/parts';
import { usePanel } from './context';
import { type ModePick, useTheme } from './theme';
import { GLASS, MINIMAL } from './themes';
import type { Mode, Theme, ThemeBackground } from './themes';
import { tr } from '../i18n';

/** Схема темы её цветами: стол с колонкой и доком снизу. */
function ViewGlyph({ theme, mode }: { theme: Theme; mode: Mode }) {
    const tone = theme.palette[mode];
    const card = { fill: tone['glass-bg'], stroke: tone['glass-border'] };
    const sheet = { fill: tone['strong-bg'], stroke: tone['strong-border'] };
    return (
        <svg class="theme-glyph" width="52" height="40" viewBox="0 0 52 40" aria-hidden="true">
            <rect x="0.5" y="0.5" width="51" height="39" rx="10" fill={tone.bg} stroke={tone['glass-border']} />
            <rect x="4" y="6" width="11" height="8" rx="2.5" {...card} />
            <rect x="4" y="16" width="11" height="8" rx="2.5" {...card} />
            <rect x="37" y="6" width="11" height="8" rx="2.5" {...card} />
            <circle cx="26" cy="15" r="6.5" fill="none" stroke={tone.orbit ?? tone['glass-border']} />
            <circle cx="26" cy="15" r="2.6" fill={tone['bar-off']} />
            <rect x="12" y="29.5" width="28" height="7" rx="3.5" {...sheet} />
            <circle cx="26" cy="33" r="2.4" fill={tone.accent} />
        </svg>
    );
}

// Встроенная тема лежит в themes.ts по-русски (файл читает и vite.config.ts): на язык пульта её подписи переводятся здесь,
// по совпадению с исходными; темы пакетов и производные от неё со своими подписями остаются как есть.
const themeTitle = (theme: Theme): string =>
    theme.title === MINIMAL.title ? tr.shell.themeMinimalTitle : theme.title === GLASS.title ? tr.shell.themeGlassTitle : theme.title;
const themeAbout = (theme: Theme): string =>
    theme.about === MINIMAL.about ? tr.shell.themeMinimalAbout : theme.about === GLASS.about ? tr.shell.themeGlassAbout : theme.about;

/** Names of the backgrounds of «Стекло» in the panel's language; a theme's own background keeps its title. */
const BACKGROUND_NAMES: Record<string, () => string> = {
    plain: () => tr.shell.bgPlain,
    lilac: () => tr.shell.bgLilac,
    dawn: () => tr.shell.bgDawn,
    mint: () => tr.shell.bgMint,
    sky: () => tr.shell.bgSky,
    sand: () => tr.shell.bgSand,
};
const backgroundName = (entry: ThemeBackground): string => BACKGROUND_NAMES[entry.id]?.() ?? entry.title;

/** «Фон»: a swatch of each background in the mode shown now; the other mode keeps its own. */
function BackgroundRow({ theme, mode, value, onPick }: { theme: Theme; mode: Mode; value: string | null; onPick: (id: string) => void }) {
    const list = theme.backgrounds ?? [];
    return (
        <div class="theme-bg">
            <span class="theme-bg-label">{tr.shell.backgroundLabel}</span>
            <div class="theme-bg-list" role="radiogroup" aria-label={tr.shell.backgroundLabel}>
                {list.map((entry) => (
                    <button
                        key={entry.id}
                        type="button"
                        role="radio"
                        aria-checked={entry.id === value}
                        class="theme-bg-swatch"
                        title={backgroundName(entry)}
                        onClick={() => onPick(entry.id)}
                    >
                        <span class="theme-bg-chip" style={{ backgroundColor: entry[mode].bg, backgroundImage: entry[mode].aurora }} aria-hidden="true" />
                        <span class="theme-bg-name">{backgroundName(entry)}</span>
                    </button>
                ))}
            </div>
        </div>
    );
}

/** The desk in a theme's colours, wide: the picture of «Вид» on «Приложение». */
function DeskPicture({ theme, mode }: { theme: Theme; mode: Mode }) {
    const tone = theme.palette[mode];
    const card = { fill: tone['glass-bg'], stroke: tone['glass-border'] };
    return (
        <svg width="196" height="92" viewBox="0 0 196 92" aria-hidden="true">
            <rect width="196" height="92" fill={tone.bg} />
            <rect x="12" y="12" width="38" height="24" rx="7" {...card} />
            <rect x="12" y="42" width="38" height="24" rx="7" {...card} />
            <rect x="146" y="12" width="38" height="24" rx="7" {...card} />
            <circle cx="98" cy="34" r="17" fill="none" stroke={tone.orbit ?? tone['glass-border']} stroke-width="1.5" />
            <circle cx="98" cy="34" r="7" fill={tone['bar-off']} />
            <rect x="54" y="68" width="88" height="16" rx="8" fill={tone['strong-bg']} stroke={tone['strong-border']} />
            <circle cx="98" cy="76" r="4.5" fill={tone.accent} />
        </svg>
    );
}

/** «Вид»: as the system, light, dark, each as a picture of the desk in the chosen theme. */
export function ModePictures() {
    const { theme, pick, setMode } = useTheme();
    const picks: Array<{ id: ModePick; title: string; halves: Mode[] }> = [
        { id: 'auto', title: tr.shell.modeAuto, halves: ['light', 'dark'] },
        { id: 'light', title: modeName(theme, 'light'), halves: ['light'] },
        { id: 'dark', title: modeName(theme, 'dark'), halves: ['dark'] },
    ];
    return (
        <div class="k-look-modes" role="radiogroup" aria-label={tr.shell.modeLabel}>
            {picks.map((entry) => (
                <button key={entry.id} type="button" role="radio" aria-checked={pick === entry.id} class="k-look-mode" onClick={() => setMode(entry.id)}>
                    <span class={`k-look-pic${entry.halves.length > 1 ? ' is-split' : ''}`}>
                        {entry.halves.map((mode) => (
                            <span key={mode}>
                                <DeskPicture theme={theme} mode={mode} />
                            </span>
                        ))}
                    </span>
                    <span class="k-look-name">{entry.title}</span>
                </button>
            ))}
        </div>
    );
}

/** «Фон» of the mode shown now, when the theme has a choice of them. */
export function Backgrounds() {
    const { theme, mode, background, setBackground } = useTheme();
    if (!theme.backgrounds || theme.backgrounds.length < 2) return null;
    return <BackgroundRow theme={theme} mode={mode} value={background} onPick={(id) => setBackground(mode, id)} />;
}

/** The themes and one's own from the chosen one: rows of the fold. */
export function ThemeRows() {
    const panel = usePanel();
    const { theme, mode, themes, setTheme } = useTheme();
    return (
        <>
            {themes.length > 1 && (
                <div role="radiogroup" aria-label={tr.shell.themePanelLabel}>
                    {themes.map((entry) => (
                        <ThemeRow key={entry.id} on={entry.id === theme.id} onPick={() => setTheme(entry.id)} glyph={<ViewGlyph theme={entry} mode={mode} />} title={themeTitle(entry)} about={themeAbout(entry)} />
                    ))}
                </div>
            )}
            {isAdmin() && <Row title={tr.shell.makeOwnTheme} sub={tr.shell.makeOwnThemeAbout(themeTitle(theme))} onClick={() => panel.go('skills', 'workshop', undefined, { new: 'theme', base: theme.id })} />}
        </>
    );
}

const modeName = (theme: Theme, mode: Mode): string =>
    theme.modes[mode] === MINIMAL.modes[mode] ? (mode === 'dark' ? tr.shell.themeMinimalDark : tr.shell.themeMinimalLight) : theme.modes[mode];

const isAdmin = (): boolean => can('plugins.manage') && sessionStore.get()?.role === 'admin';

/** A theme to pick: its picture in its own colours, its name and line, the dark check when chosen. */
function ThemeRow({ on, onPick, glyph, title, about }: { on: boolean; onPick: () => void; glyph: preact.ComponentChildren; title: string; about: string }) {
    return (
        <button type="button" role="radio" aria-checked={on} class="k-row k-row-link" onClick={onPick}>
            {glyph}
            <span class="k-row-main">
                <span class="k-row-t">{title}</span>
                <span class="k-row-s">{about}</span>
            </span>
            <span class="k-row-end" aria-hidden="true">
                {on && <KCheck size={18} />}
            </span>
        </button>
    );
}

