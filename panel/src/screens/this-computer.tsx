// «Этот Mac» (docs/plans/simpler-hub.md, stage 4): the two switches of the DuoWave app, «Не давать засыпать» and
// «Запускать при входе». One hook for each, read by «Дом», the hub's window, this computer's window and the desk widget;
// in a browser outside the app there are none (`managed: false`), and an older gateway without the route shows none.

import { useEffect, useState } from 'preact/hooks';

import { api, can, ownApi, problemOf } from '../api';
import { tr } from '../i18n';
import { Note, Row, Section, Toggle } from '../kit/parts';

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

/** «Не давать засыпать». `own` asks this computer's own gateway (a Turbo's window), not the home's. */
export function useKeepAwake(own = false): AppSwitch {
    const src = own ? ownApi : api;
    return useAppSwitch(
        () => src.desktopAwake(),
        (on) => src.setDesktopAwake(on),
        'keepAwake',
        true,
    );
}

/** «Запускать при входе»: the app's own login item. */
export function useLaunchAtLogin(): AppSwitch {
    return useAppSwitch(
        () => api.desktopAutostart(),
        (on) => api.setDesktopAutostart(on),
        'autostart',
        false,
    );
}

/** «Этот Mac» or «Этот компьютер»: the name of the computer the panel is open on. */
export function thisComputerTitle(): string {
    const mac = typeof navigator !== 'undefined' && /Mac/i.test(navigator.platform || navigator.userAgent);
    return mac ? tr.hub.thisMac : tr.one.thisComputer;
}

/** The section of «Дом»: both switches, where the app runs the hub; nothing in a browser. */
export function ThisComputerSection() {
    const t = tr.setMain;
    const awake = useKeepAwake();
    const login = useLaunchAtLogin();
    if (!awake.shown && !login.shown) return null;
    const problem = awake.problem ?? login.problem;
    return (
        <Section title={thisComputerTitle()} group>
            {awake.shown && (
                <Row
                    title={t.keepAwake}
                    sub={t.keepAwakeSub}
                    end={<Toggle checked={awake.on} label={t.keepAwake} busy={awake.busy} disabled={!can('settings.edit')} onChange={awake.set} />}
                />
            )}
            {login.shown && (
                <Row
                    title={t.launchAtLogin}
                    sub={t.launchAtLoginSub}
                    end={<Toggle checked={login.on} label={t.launchAtLogin} busy={login.busy} disabled={!can('settings.edit')} onChange={login.set} />}
                />
            )}
            {problem && <Note tone="danger">{problem}</Note>}
        </Section>
    );
}
