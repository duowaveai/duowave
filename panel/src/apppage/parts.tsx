// The parts an app's page is laid out of (docs/plans/app-windows.md): the picture, the head with the one button that
// fills up, the strip of facts, the lines, the phrases, what is folded. Each kind of thing puts its own page together of
// them (app.tsx, character.tsx, word.tsx, set.tsx, connection.tsx). Styles: kit/areas/app-page.css.

import type { ComponentChildren } from 'preact';
import { useEffect, useState } from 'preact/hooks';

import type { PackageKind } from '../api';
import { tr } from '../i18n';
import { KAgent, KCharacter, KCheck, KChevron, KChevronDown, KCopy, KPalette, KPlay, KStop, KWave, type KIcon } from '../kit/icons';
import { Button, IconButton, RowGroup, StatusDot, type ButtonKind, type Tone } from '../kit/parts';
import { api } from '../api';
import { useAudio } from '../audio';
import { appIconOf } from '../ui/app-icon';
import { BuiltinGlyph, hasBuiltinLogo } from '../ui/builtin-logos';
import { copyText } from '../ui/copy';
import { useMedia } from '../ui/media';

// ─── The picture ─────────────────────────────────────────────

/** The picture in the head of a page, pixels. */
const HEAD = 104;

/** The glyph of what has no picture of its own. */
const GLYPHS: Partial<Record<PackageKind | 'word', KIcon>> = { character: KCharacter, theme: KPalette, agent: KAgent, word: KWave };

/**
 * An app's picture: its own, else the drawn icon of a built-in app, else the icon of its window or its kind, else its
 * first letter. A character's is round. Without a size it is the head's: the page's styles know a phone from a desk.
 */
export function Picture({ id, title, image, kind, size }: { id: string; title: string; image?: string | null; kind?: PackageKind | 'word' | null; size?: number }) {
    const { src } = useMedia(image);
    const Glyph = appIconOf(id) ?? (kind ? GLYPHS[kind] : undefined);
    return (
        <span class={`k-ap-ico${kind === 'character' ? ' is-round' : ''}${src ? ' is-full' : ''}`} style={size ? { '--s': `${size}px` } : undefined} aria-hidden="true">
            {src ? (
                <img src={src} alt="" />
            ) : hasBuiltinLogo(id) ? (
                <BuiltinGlyph id={id} size={size ?? HEAD} />
            ) : Glyph ? (
                <Glyph size={size ?? HEAD} />
            ) : (
                <span class="k-ap-ico-letter">{title.trim().slice(0, 1).toUpperCase()}</span>
            )}
        </span>
    );
}

// ─── The head ────────────────────────────────────────────────

/** The picture, the name, one line, and under them the button with a short word beside it. */
export function Hero({ picture, title, line, children }: { picture: ComponentChildren; title: string; line?: string | null; children: ComponentChildren }) {
    return (
        <header class="k-ap-hero">
            {picture}
            <div class="k-ap-hero-main">
                <h2 class="k-ap-name">{title}</h2>
                {line && <p class="k-ap-tagline">{line}</p>}
                <div class="k-ap-act">{children}</div>
            </div>
        </header>
    );
}

/** The one button of the whole way. While the app is on its way it fills up and says the percent. */
export function Go({ label, title, percent, kind = 'dark', busy, disabled, onClick }: { label: string; title: string; percent?: number; kind?: ButtonKind; busy?: boolean; disabled?: boolean; onClick?: () => void }) {
    if (percent !== undefined) {
        const words = tr.appPage.percent(percent);
        return (
            <span class="k-btn k-ap-go is-run" style={{ '--p': `${percent}%` }} role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent} aria-label={tr.appPage.going(title, percent)}>
                <span aria-hidden="true">{words}</span>
                <i aria-hidden="true">{words}</i>
            </span>
        );
    }
    return (
        <Button class="k-ap-go" kind={kind} busy={busy} disabled={disabled || busy} onClick={onClick}>
            <span>{label}</span>
        </Button>
    );
}

/** What stands beside the button: how the app is, in a word or in two lines, with a dot or the tick of the end. */
export function Beside({ tone, tick, title, children }: { tone?: Tone | null; tick?: boolean; title?: string; children?: ComponentChildren }) {
    return (
        <span class="k-ap-under" role={tick || tone === 'danger' ? 'status' : undefined}>
            {tick ? <Tick /> : tone && <StatusDot tone={tone} />}
            {title ? (
                <span class="k-ap-two">
                    <b>{title}</b>
                    {children && <small>{children}</small>}
                </span>
            ) : (
                children && <span>{children}</span>
            )}
        </span>
    );
}

export function Tick({ small }: { small?: boolean }) {
    return (
        <i class={`k-ap-tick${small ? ' is-sm' : ''}`} aria-hidden="true">
            <KCheck size={small ? 12 : 14} />
        </i>
    );
}

// ─── What matters ────────────────────────────────────────────

export interface Fact {
    icon: KIcon;
    name: string;
    value: string;
}

/** The strip of the main facts, as in a phone's store: three or four of them. */
export function Facts({ facts }: { facts: Fact[] }) {
    if (facts.length === 0) return null;
    return (
        <dl class="k-ap-facts" style={{ '--n': String(facts.length) }}>
            {facts.map(({ icon: Icon, name, value }) => (
                <div key={name}>
                    <dt>{name}</dt>
                    <dd>
                        <Icon size={20} />
                        <span>{value}</span>
                    </dd>
                </div>
            ))}
        </dl>
    );
}

/** A part of the page with its caption. `grow`: it came to the page just now. */
export function Part({ title, grow, children }: { title?: string; grow?: boolean; children: ComponentChildren }) {
    return (
        <section class={`k-section${grow ? ' k-ap-grow' : ''}`}>
            {title && (
                <div class="k-section-head">
                    <h3 class="k-section-title">{title}</h3>
                </div>
            )}
            {children}
        </section>
    );
}

/** A line with a small picture, a name and a sentence. `warn`: it changes the decision and stands on a warm ground. */
export function Line({ icon: Icon, picture, title, sub, warn, end, onClick }: { icon?: KIcon; picture?: ComponentChildren; title: ComponentChildren; sub?: ComponentChildren; warn?: boolean; end?: ComponentChildren; onClick?: () => void }) {
    const body = (
        <>
            {picture ? <span class="k-ap-line-i is-pic">{picture}</span> : Icon && <span class="k-ap-line-i">{<Icon size={18} />}</span>}
            <span class="k-row-main">
                <span class="k-row-t">{title}</span>
                {sub && <span class="k-row-s">{sub}</span>}
            </span>
            {end && <span class="k-ap-line-end">{end}</span>}
            {onClick && <KChevron size={16} class="k-row-chev" />}
        </>
    );
    const cls = `k-row k-ap-line${warn ? ' is-warn' : ''}${onClick ? ' k-row-link' : ''}`;
    return onClick ? (
        <button type="button" class={cls} onClick={onClick}>
            {body}
        </button>
    ) : (
        <div class={cls}>{body}</div>
    );
}

/** «Выключить», «Удалить»: the quiet rows at the end of a page. */
export function ActRow({ icon: Icon, title, danger, disabled, onClick }: { icon: KIcon; title: string; danger?: boolean; disabled?: boolean; onClick: () => void }) {
    return (
        <button type="button" class={`k-row k-row-link k-ap-act-row${danger ? ' is-danger' : ''}`} disabled={disabled} onClick={onClick}>
            <Icon size={18} />
            <span class="k-row-main">
                <span class="k-row-t">{title}</span>
            </span>
        </button>
    );
}

/** So many phrases stand at once, the rest behind «Ещё N». */
const PHRASES = 3;

/** What to say, as it is said. */
export function Phrases({ title, phrases }: { title: string; phrases: string[] }) {
    const [all, setAll] = useState(false);
    if (phrases.length === 0) return null;
    // One phrase behind «Ещё 1» is shown itself.
    const few = !all && phrases.length > PHRASES + 1;
    return (
        <Part title={title}>
            <ul class="k-ap-say">
                {(few ? phrases.slice(0, PHRASES) : phrases).map((phrase) => (
                    <li key={phrase}>{phrase}</li>
                ))}
                {few && (
                    <li class="is-more">
                        <button type="button" onClick={() => setAll(true)}>
                            {tr.appPage.sayMore(phrases.length - PHRASES)}
                        </button>
                    </li>
                )}
            </ul>
        </Part>
    );
}

/** The page asks for something: it stands first, in a warm frame. `calm`: only tells. */
export function Call({ title, text, calm, children }: { title: string; text?: ComponentChildren; calm?: boolean; children?: ComponentChildren }) {
    return (
        <section class={`k-ap-call${calm ? ' is-calm' : ''}`}>
            <h3>{title}</h3>
            {text && <p>{text}</p>}
            {children}
        </section>
    );
}

/** A command or an address with its button to copy. */
export function CopyLine({ text, label }: { text: string; label: string }) {
    const [copied, setCopied] = useState(false);
    useEffect(() => setCopied(false), [text]);
    return (
        <div class="k-ap-copy">
            <code>{text}</code>
            <IconButton
                icon={copied ? KCheck : KCopy}
                kind="plain"
                size={16}
                label={copied ? tr.connect.copied : label}
                onClick={() => void copyText(text).then((done) => setCopied(done !== false))}
            />
        </div>
    );
}

/** The samples of a voice: heard before anything is put in. One sounds at a time. */
export function Samples({ id, urls, title }: { id: string; urls: string[]; title: string }) {
    const audio = useAudio();
    if (urls.length === 0) return null;
    return (
        <Part title={tr.appPage.listen}>
            <div class="k-chips">
                {urls.map((url, at) => {
                    const key = `media:${id}:${url}`;
                    const playing = audio.playing === key;
                    return (
                        <Button key={url} kind="outline" size="sm" icon={playing ? <KStop size={13} /> : <KPlay size={13} />} aria-pressed={playing} aria-label={tr.catalog.phraseLabel(title, at + 1)} onClick={() => void audio.toggle(key, () => api.media(url))}>
                            {tr.catalog.phrase(at + 1)}
                        </Button>
                    );
                })}
            </div>
        </Part>
    );
}

// ─── What is folded ──────────────────────────────────────────

/** Which folds of a page stand open; `show` opens one and brings it into sight. */
export interface FoldState {
    isOpen: (id: string) => boolean;
    turn: (id: string) => void;
    show: (id: string) => void;
}

const foldId = (id: string): string => `k-ap-fold-${id}`;

export function useFolds(): FoldState {
    const [open, setOpen] = useState<string[]>([]);
    const [asked, setAsked] = useState<string | null>(null);
    useEffect(() => {
        if (!asked) return;
        const calm = matchMedia('(prefers-reduced-motion: reduce)').matches;
        document.getElementById(foldId(asked))?.scrollIntoView({ block: 'start', behavior: calm ? 'auto' : 'smooth' });
        setAsked(null);
    }, [asked]);
    return {
        isOpen: (id) => open.includes(id),
        turn: (id) => setOpen((all) => (all.includes(id) ? all.filter((one) => one !== id) : [...all, id])),
        show: (id) => {
            setOpen((all) => (all.includes(id) ? all : [...all, id]));
            setAsked(id);
        },
    };
}

/** One of the folds at the end of a page. What is inside is read only when it is opened. */
export function Fold({ folds, id, icon: Icon, title, sub, children }: { folds: FoldState; id: string; icon: KIcon; title: string; sub?: ComponentChildren; children: ComponentChildren }) {
    const open = folds.isOpen(id);
    return (
        <details class="k-ap-fold" id={foldId(id)} open={open}>
            <summary
                class="k-row"
                onClick={(event) => {
                    event.preventDefault();
                    folds.turn(id);
                }}
            >
                <span class="k-ap-line-i">
                    <Icon size={18} />
                </span>
                <span class="k-row-main">
                    <span class="k-row-t">{title}</span>
                    {sub && <span class="k-row-s">{sub}</span>}
                </span>
                <KChevronDown size={16} class="k-ap-chev" />
            </summary>
            {open && <div class="k-ap-fold-in">{children}</div>}
        </details>
    );
}

/** The folds stand in one group; none of them, no group. */
export function Folds({ children }: { children: ComponentChildren }) {
    return <RowGroup>{children}</RowGroup>;
}

export interface TableRow {
    name: string;
    value: ComponentChildren;
    sub?: ComponentChildren;
}

/** «О приложении»: the version, the author, the licence and the rest nobody needs before the press. */
export function Table({ rows }: { rows: Array<TableRow | null | false | undefined | ''> }) {
    return (
        <dl class="k-ap-table">
            {rows.map(
                (row) =>
                    row && (
                        <div key={row.name}>
                            <dt>{row.name}</dt>
                            <dd>
                                {row.value}
                                {row.sub && <small>{row.sub}</small>}
                            </dd>
                        </div>
                    ),
            )}
        </dl>
    );
}

/** Words of the code (a right, a host, a tool) under their caption. */
export function Codes({ title, codes }: { title: string; codes: readonly string[] }) {
    if (codes.length === 0) return null;
    return (
        <div class="k-ap-raw">
            <p>{title}</p>
            <div class="k-ap-codes">
                {codes.map((code) => (
                    <code key={code}>{code}</code>
                ))}
            </div>
        </div>
    );
}
