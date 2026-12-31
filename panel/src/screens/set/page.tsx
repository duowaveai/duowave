// The shape of every settings page (docs/plans/settings-simple.md): the big light title, one line under it, then sections
// of rows, and «Дополнительно» at the bottom (kit/more.tsx). A page whose every setting is shared by all devices says so
// beside its title (docs/plans/hub-and-devices.md, rule 2), «Возможности» and the pages of them that they are this
// computer's; a page with parts of both kinds says it part by part.

import type { ComponentChildren } from 'preact';

import { tr } from '../../i18n';
import { PageHead } from '../../kit/parts';
import { SCREEN_NAME } from '../../voice/touch';
import type { SetPageId } from './pages';
import { Where } from './where';

/** A page's own name, the same in every language: a brand. The owner, 21.12: «Управление экраном» is ScreenWave in the
 * menu, on the site and in the videos, and inside its page it is told in plain words. The menu and the page's title say
 * the name; the page's own words in `tr.one.pages` stand above the title as what it is. */
const NAMES: Partial<Record<SetPageId, string>> = { touch: SCREEN_NAME };

/** Pages shared by all devices from the first row to the last. */
const SHARED: SetPageId[] = ['persona', 'thinking', 'memory', 'agent', 'access', 'privacy'];

/** Pages of the computer the panel is open on, from the first row to the last. */
const OWN: SetPageId[] = ['features', 'dictation', 'meetings', 'touch'];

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
    const at = SHARED.includes(id) ? 'all' : OWN.includes(id) ? 'here' : undefined;
    return (
        <div class="k-page">
            {title ? (
                <PageHead title={title} lead={lead} end={end} />
            ) : (
                <PageHead title={name ?? text.title} kicker={name && text.title} lead={lead ?? text.lead} end={end} where={at && <Where at={at} />} />
            )}
            {children}
        </div>
    );
}
