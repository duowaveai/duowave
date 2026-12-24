// The addresses of the apps' pages (docs/plans/app-places.md, «Reserved addresses»). An app names its pages itself, and a
// name may be taken: by the panel's own place, by an old name that leads to one (links.ts), or by another app. Such a page
// lives at `app-<package>`; the taken name keeps leading where it led. No DOM: addresses.test.ts runs this module.

/**
 * Names that are not an app's to take: the panel's own places (builtin.tsx), its windows with an address, and the former
 * names links.ts still leads somewhere. scripts/panel-check.ts holds this list to both files.
 */
export const RESERVED: ReadonlySet<string> = new Set([
    'chat',
    'tasks',
    'desk',
    'home',
    'apps',
    'settings',
    'folders',
    'fitting',
    'widget',
    'cube',
    'onboarding',
    'projects',
    'works',
    'mind',
    'brain',
    'models',
    'voice',
    'character',
    'house',
    'plugins',
    'packages',
    'skills',
    'magicplace',
    'workshop',
    'journal',
    'egress',
]);

/**
 * The address of each of an app's pages, in their order: the name the page has when it is free, else one made of the
 * package's id. A page whose own name is free never loses it to another page of the same app.
 */
export function addressesOf(app: string, pages: string[], taken: (name: string) => boolean): string[] {
    const mine = new Set<string>();
    const free = (name: string): boolean => !RESERVED.has(name) && !mine.has(name) && !taken(name);
    const take = (name: string): string => {
        mine.add(name);
        return name;
    };
    const own = pages.map((page) => (free(page) ? take(page) : null));
    return own.map((address, at) => address ?? take([`app-${app}`, `app-${app}-${pages[at]}`].find(free) ?? `app-${app}-${pages[at]}-${at}`));
}
