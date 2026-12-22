// What a widget on the computer's desktop is now (float/page.tsx draws it, float/list.tsx names it): the widget itself, or
// why there is none. Its window stays open whatever happens to the widget, so the answer is never «nothing»: an app
// still loading, turned off or deleted, a card that is gone, a hub that does not answer.

import { useEffect, useState } from 'preact/hooks';

import { tr } from '../i18n';
import { onParts, partStateOf } from '../plugins/loader';
import { usePinnedWidget } from '../screens/pinned-card';
import { usePanel } from '../shell/context';
import { deskKeyOf } from '../shell/desk-repair';
import { type DeskWidget, useWidgets } from '../shell/widgets';

export type Missing = 'reading' | 'away' | 'app_off' | 'card_gone' | 'not_shown';

export function useScreenWidget(key: string): { widget: DeskWidget | null; missing: Missing | null } {
    const panel = usePanel();
    const role = panel.role.role;
    const contributed = useWidgets(role, panel.health, deskKeyOf(role));
    // An agent's card pinned to the desk is a widget of its own, not of a plugin.
    const pinned = usePinnedWidget(key);
    const [, again] = useState(0);
    useEffect(() => onParts(() => again((n) => n + 1)), []);
    const widget = pinned ?? contributed.find((entry) => entry.key === key) ?? null;
    if (widget) return { widget, missing: null };
    if (pinned === null) return { widget, missing: 'card_gone' };
    const part = partStateOf(key);
    return { widget, missing: part === 'here' ? 'not_shown' : part === 'off' ? 'app_off' : part };
}

/** Why it is not shown, in words; none while its app loads. */
export function missingWords(missing: Missing | null): string | null {
    if (missing === 'away') return tr.ui.screenAway;
    if (missing === 'app_off') return tr.ui.screenAppOff;
    if (missing === 'card_gone') return tr.ui.screenCardGone;
    return missing === 'not_shown' ? tr.ui.screenNotShown : null;
}
