// The two switches of the DuoWave app (docs/plans/simpler-hub.md, stage 4), «Не давать засыпать» and «Запускать при входе».
// One hook for each, read by this computer's page and the desk widget; in a browser outside the app there are none
// (`managed: false`), and an older gateway without the route shows none.

import { useEffect, useState } from 'preact/hooks';

import { api, ownApi, problemOf } from '../api';

export interface AppSwitch {
    /** The app manages it here: the row is shown. */
    shown: boolean;
    on: boolean;
    busy: boolean;
    /** The gateway's words when the last change failed. */
    problem: string | null;
    set: (on: boolean) => void;
}

function useAppSwitch(read: () => Promise<{ managed: boolean } & Record<string, unknown>>, write: (on: boolean) => Promise<{ managed: boolean } & Record<string, unknown>>, field: 'keepAwake' | 'autostart', missing: boolean): AppSwitch {
    const [state, setState] = useState<({ managed: boolean } & Record<string, unknown>) | null>(null);
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    useEffect(() => {
        let alive = true;
        read().then(
            (fresh) => alive && setState(fresh),
            () => alive && setState({ managed: false }),
        );
        return () => {
            alive = false;
        };
    }, []);
    const value = state?.[field];
    return {
        shown: !!state?.managed,
        // Keep-awake is on unless it says off; start at login is off unless it says on.
        on: missing ? value !== false : value === true,
        busy,
        problem,
        set: (on) => {
            setBusy(true);
            setProblem(null);
            write(on)
                .then(setState, (e) => setProblem(problemOf(e)))
                .finally(() => setBusy(false));
        },
    };
}

/** «Не давать засыпать» of this computer: asked of its own gateway in every window. `hub` asks the home's hub instead. */
export function useKeepAwake(hub = false): AppSwitch {
    const src = hub ? api : ownApi;
    return useAppSwitch(
        () => src.desktopAwake(),
        (on) => src.setDesktopAwake(on),
        'keepAwake',
        true,
    );
}

/** «Запускать при входе»: the login item of the app on this computer, `hub` for the one the hub runs in. */
export function useLaunchAtLogin(hub = false): AppSwitch {
    const src = hub ? api : ownApi;
    return useAppSwitch(
        () => src.desktopAutostart(),
        (on) => src.setDesktopAutostart(on),
        'autostart',
        false,
    );
}
