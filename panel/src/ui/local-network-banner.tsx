import { useEffect, useState } from 'preact/hooks';

import { api, problemOf } from '../api';
import { tr } from '../i18n';

/**
 * The line under the character when macOS keeps DuoWave off the home network (no «Локальная сеть»): the home's other
 * devices can't see this computer (finding 3 of the step 11 check). It was a wide card over the chat; the owner's hand
 * check 01.12 asked for three things: only when the home has another device (a computer alone needs no home network),
 * one quiet line like «Мак спит», and gone at once after allowing. So it shows only with another device (the caller
 * says), the press opens the settings with the guide beside them, and when the window comes back it asks the system
 * again («Разрешения», `GET /api/v1/permissions` probes the network) and hides as soon as the answer is «allowed».
 */
export function LocalNetworkLine({ blocked }: { blocked: boolean }) {
    const [cleared, setCleared] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    useEffect(() => {
        if (!blocked) {
            setCleared(false);
            return;
        }
        const check = () => {
            if (document.visibilityState !== 'visible') return;
            api.permissions()
                .then((view) => {
                    if (view.items.some((row) => row.item === 'localNetwork' && row.state === 'granted')) setCleared(true);
                })
                .catch(() => undefined);
        };
        window.addEventListener('focus', check);
        document.addEventListener('visibilitychange', check);
        return () => {
            window.removeEventListener('focus', check);
            document.removeEventListener('visibilitychange', check);
        };
    }, [blocked]);
    if (!blocked || cleared) return null;
    const open = () => {
        setProblem(null);
        api.openPermission('localNetwork', true).catch((error: unknown) => setProblem(problemOf(error)));
    };
    return (
        <button type="button" class="k-dev-line" title={problem ?? tr.ui.localNetworkAbout} onClick={open}>
            <span class="k-dot is-warn" aria-hidden="true" />
            {/* Opening failed (from a phone the settings open only on the computer itself): the line says why. */}
            {problem ? <span role="alert">{problem}</span> : tr.ui.localNetworkLine}
            {!problem && <span class="k-dev-line-act">{tr.ui.localNetworkAllow}</span>}
        </button>
    );
}
