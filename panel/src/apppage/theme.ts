// A theme on its page (docs/plans/app-windows.md): which theme of the panel a package brings, whether it is on the panel
// now, and the press that puts it on. Installing a theme puts it on at once (magicplace/plan.ts).

import { useEffect, useState } from 'preact/hooks';

import { themeIdOf } from '../magicplace/plan';
import { setTheme, useTheme } from '../shell/theme';
import type { PageModel } from './model';

export interface PageTheme {
    /** The panel wears it now. */
    worn: boolean;
    /** Puts it on; null while it is not known which one. */
    wear: (() => void) | null;
}

export function useThemeOf(page: PageModel): PageTheme {
    const on = page.kind === 'theme' && page.here && !page.station;
    const [id, setId] = useState<string | null>(null);
    const current = useTheme();
    useEffect(() => {
        if (!on) return;
        let alive = true;
        void themeIdOf(page.id)
            .then((found) => alive && setId(found))
            .catch(() => undefined);
        return () => {
            alive = false;
        };
    }, [on, page.id, page.view?.version]);
    return { worn: !!id && current.theme.id === id, wear: id ? () => setTheme(id) : null };
}
