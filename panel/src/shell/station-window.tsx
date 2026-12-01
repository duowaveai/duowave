// A speaker's or a hub's panel through this computer (`?via=`, via.ts) that refused this computer: the window says why
// (docs/plans/desk.md, stage 4). The rest of the former speaker window (the frame on the helper's desk, the strip over
// it) went away with the devices round (docs/plans/one-interface-devices.md, stage D7): a second computer shows the
// whole home in the one shell.

import { useEffect, useState } from 'preact/hooks';

import { viaRefusal } from '../api';
import { tr } from '../i18n';

const refusals = () => ({
    'signed-out': {
        title: tr.shell.refusalSignedOutTitle,
        text: tr.shell.refusalSignedOutText,
    },
    pair: {
        title: tr.shell.refusalPairTitle,
        text: tr.shell.refusalPairText,
    },
    setup: {
        title: tr.shell.refusalSetupTitle,
        text: tr.shell.refusalSetupText,
    },
    other: {
        title: tr.shell.refusalOtherTitle,
        text: tr.shell.refusalOtherText,
    },
});

/**
 * Окно колонки, которое не пустили (docs/plans/desk.md, этап 4). Вход здесь не спрашивается: он у пульта компьютера, а
 * пароль колонки окну ни к чему. Окно говорит, в чём дело: кончился вход компьютера или колонка не узнала ключ пары.
 */
export function ViaRefused({ setup, top = false }: { setup: boolean; top?: boolean }) {
    const [why, setWhy] = useState<{ kind: keyof ReturnType<typeof refusals>; message?: string } | null>(setup ? { kind: 'setup' } : null);
    useEffect(() => {
        if (setup) return;
        let alive = true;
        void viaRefusal().then((found) => alive && setWhy(found));
        return () => {
            alive = false;
        };
    }, [setup]);
    const said = why && refusals()[why.kind];
    return (
        <div class="station-window">
            <div class="station-window-body">
                <section class="card glass flex flex-col gap-10" role="alert">
                    {said ? (
                        <>
                            <h2 class="t-title-xs m-0">{said.title}</h2>
                            <p class="t-caption m-0">{why?.message ?? said.text}</p>
                            <div class="flex gap-8 flex-wrap">
                                <button class="w-btn" onClick={() => location.reload()}>
                                    {tr.shell.tryAgain}
                                </button>
                                {/* Во всё окно (этап 4) — путь в пульт самого компьютера: войти, связать заново. */}
                                {top && (
                                    <button class="w-btn" onClick={() => location.replace(`${location.pathname}?local${location.hash}`)}>
                                        {tr.shell.openComputerPanel}
                                    </button>
                                )}
                            </div>
                        </>
                    ) : (
                        <p class="t-caption m-0">{tr.shell.refusedWhy}</p>
                    )}
                </section>
            </div>
        </div>
    );
}
