// One row of a work in the character's panel: «Идёт», «Готово сегодня» and «История». Drawn as Muse draws its list
// (owner 01.12): an icon of what kind of thing it is with a small mark of how it ended, the name, a line or two of what
// came of it, the time under them, and the buttons, if any, under the words — never at the side.

import type { ComponentChildren } from 'preact';

import type { ClientCardView, WorkView } from '../api';
import { Mark } from '../kit/frame';
import { KAgent, KApps, KCheck, KClock, KCode, KDownload, KFolder, KPlug, KSparkle, KWave, type KIcon } from '../kit/icons';
import { Progress } from '../kit/parts';
import { BrandMark } from '../ui/brand';
import '../kit/areas/face.css';

/** How a row's thing stands: the mark on its icon. */
export type RowMark = 'done' | 'failed' | null;

/** A row that is not a work of the hub, for its icon: an install, the voice being set up, the workshop's job. */
export type RowKind = 'install' | 'voice' | 'app';

/** The icon of a work: the system that does it (Claude Code, an agent), else what it makes (an app, a task, a folder). */
export function WorkIcon({ work, from, kind }: { work?: WorkView; from?: ClientCardView['from']; kind?: RowKind }) {
    if (kind === 'install') return <Glyph icon={KDownload} />;
    if (kind === 'voice') return <Glyph icon={KWave} />;
    if (kind === 'app') return <Glyph icon={KApps} />;
    // A timer of the computer (stage 6 of docs/plans/agent-first-decisions.md).
    if (from?.kind === 'timer') return <Glyph icon={KClock} />;
    const system = work?.system ?? from?.system;
    switch (system) {
        case 'claude-code':
            return <BrandMark id="claude" size={20} />;
        case 'codex':
            return <BrandMark id="openai" size={20} />;
        case 'duowave':
            return <Mark size={26} />;
        case 'agent':
        case 'hermes':
            return <Glyph icon={KAgent} />;
        case undefined:
            break;
        default:
            return <Glyph icon={KCode} />;
    }
    switch (work?.kind) {
        case 'app':
            return <Glyph icon={KApps} />;
        case 'tool':
            return <Glyph icon={KPlug} />;
        case 'folder':
            return <Glyph icon={KFolder} />;
        case 'system':
            return <Glyph icon={KCode} />;
        case 'task':
            return <Glyph icon={KSparkle} />;
    }
    if (from?.kind === 'app') return <Glyph icon={KApps} />;
    return <Mark size={26} />;
}

function Glyph({ icon: Icon }: { icon: KIcon }) {
    return <Icon size={20} />;
}

/** How a work ended, as the mark on its icon. */
export function markOf(state: string | undefined): RowMark {
    if (state === 'failed' || state === 'interrupted') return 'failed';
    if (state === 'done' || state === 'ready') return 'done';
    return null;
}

/**
 * The row. The words open the thing when `onOpen` is given; `meta` stands under them (the time, how long it runs);
 * `share` draws the progress; `actions` are small buttons under all of it.
 */
export function WorkRow({
    icon,
    mark,
    title,
    sub,
    meta,
    share,
    warn,
    actions,
    onOpen,
    label,
}: {
    icon: ComponentChildren;
    mark?: RowMark;
    title: string;
    sub?: string | null;
    meta?: string | null;
    share?: number;
    warn?: boolean;
    actions?: ComponentChildren;
    onOpen?: () => void;
    /** What a screen reader says for the words, when they open something. */
    label?: string;
}) {
    const words = (
        <>
            <span class="k-face-row-title">{title}</span>
            {sub && <span class={`k-face-row-sub${warn ? ' k-face-trouble' : ''}`}>{sub}</span>}
            {meta && <span class="k-face-row-meta k-num">{meta}</span>}
        </>
    );
    return (
        <div class={`k-face-row${onOpen ? ' is-link' : ''}`}>
            <span class="k-face-row-icon" aria-hidden="true">
                {icon}
                {mark && <span class={`k-face-row-mark is-${mark}`}>{mark === 'done' ? <KCheck size={10} /> : '!'}</span>}
            </span>
            <div class="k-face-row-body">
                {onOpen ? (
                    <button type="button" class="k-face-row-words" aria-label={label} onClick={onOpen}>
                        {words}
                    </button>
                ) : (
                    <div class="k-face-row-words">{words}</div>
                )}
                {share !== undefined && <Progress value={share} label={title} />}
                {actions && <div class="k-face-row-actions">{actions}</div>}
            </div>
        </div>
    );
}
