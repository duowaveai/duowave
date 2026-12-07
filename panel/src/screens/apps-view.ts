// Which view of «Приложения» the address names (screens/apps.tsx): «Стол · Список · Каталог», and the pages that open
// deeper than them (the Workshop, an app's tab), which are no view and no desk.

export type AppsView = 'desk' | 'list' | 'catalog';

export const VIEWS: AppsView[] = ['desk', 'list', 'catalog'];

/** Tabs that open deeper than the three views: «‹ Приложения» back to the list. */
export const DEEPER = ['workshop', 'ext'] as const;

export const isAppsView = (tab: string | undefined): tab is AppsView => VIEWS.includes(tab as AppsView);

/** The view of «Приложения» in the address; the desk when none. */
export function appsViewOf(tab: string | undefined): AppsView {
    return isAppsView(tab) ? tab : 'desk';
}

/**
 * Whether «Приложения» shows the desk now: the desk keeps its own scroll and is the place the voice knows. A deeper
 * page is not the desk: it scrolls in the page's body (owner 08.12: the Workshop did not scroll at all).
 */
export function appsShowsDesk(tab: string | undefined): boolean {
    return !(DEEPER as readonly string[]).includes(tab ?? '') && appsViewOf(tab) === 'desk';
}
