// The shape of every settings page (docs/plans/settings-simple.md): the big light title, one line under it, then sections
// of rows, and «Дополнительно» at the bottom (kit/more.tsx).

import type { ComponentChildren } from 'preact';

import { tr } from '../../i18n';
import { PageHead } from '../../kit/parts';
import { SCREEN_NAME } from '../../voice/touch';
import type { SetPageId } from './pages';

/** A page's own name, the same in every language: a brand. The owner, 21.12: «Управление экраном» is ScreenWave in the
 * menu, on the site and in the videos, and inside its page it is told in plain words. The menu and the page's title say
 * the name; the page's own words in `tr.one.pages` stand above the title as what it is. */
const NAMES: Partial<Record<SetPageId, string>> = { touch: SCREEN_NAME };

/** What the menu of «Настройки» and the page's head call a page. */
export const pageTitle = (id: SetPageId): string => NAMES[id] ?? tr.one.pages[id].title;

/** `title` — a page inside this one («Всё, что ДиВи знает» of «Память») goes by its own name. */
export function SetPage({
    id,
    title,
    lead,
    end,
    children,
}: {
    id: SetPageId;
    title?: ComponentChildren;
    lead?: ComponentChildren;
    end?: ComponentChildren;
    children: ComponentChildren;
}) {
    const text = tr.one.pages[id];
    const name = NAMES[id];
    return (
        <div class="k-page">
            {title ? (
                <PageHead title={title} lead={lead} end={end} />
            ) : (
                <PageHead title={name ?? text.title} kicker={name && text.title} lead={lead ?? text.lead} end={end} />
            )}
            {children}
        </div>
    );
}
