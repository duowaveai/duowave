// The DuoWave app on a phone shows this panel in its tab «Пульт» and says so before any code of the page
// (`window.duowaveApp`, the phone apps' docs/plans/panel-in-app.md). The address does not tell it: on an iPhone the panel
// stands under the app's own scheme, on Android at an https address.

declare global {
    interface Window {
        duowaveApp?: { platform: string; version: string };
    }
}

/** The panel stands in the DuoWave app of a phone, not in a browser. */
export const inPhoneApp = (): boolean => window.duowaveApp !== undefined;
