// The DuoWave app on a phone shows this panel in its tab «Пульт» and says so before any code of the page
// (`window.duowaveApp`, the phone apps' docs/plans/panel-in-app.md). The address does not tell it: on an iPhone the panel
// stands under the app's own scheme, on Android at an https address.

declare global {
    interface Window {
        duowaveApp?: { platform: string; version: string; openTask?: (task: string) => void };
    }
}

/** The panel stands in the DuoWave app of a phone, not in a browser. */
export const inPhoneApp = (): boolean => window.duowaveApp !== undefined;

/**
 * Opens a task on the app's own screen, where the phone can ask for the face, the finger or its code: this page cannot
 * (docs/plans/phone-yes.md, section 6). False: there is no such app around it.
 */
export function openTaskInApp(task: string | undefined): boolean {
    const open = window.duowaveApp?.openTask;
    if (!task || !open) return false;
    open(task);
    return true;
}
