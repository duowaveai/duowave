// «Просятся в дом» (docs/plans/home-setup-flow.md, stage 2; the board PhonePair of the canvas «Онбординг»): the hub's
// card with every open request — who asks, the code big, «Разрешить» and «Это не я». An admin sees it over every place
// of the panel; on «Добавить устройство» a computer's code stands in its step instead (docs/plans/one-interface.md,
// stage 8). The code is the one the speaker said or the hub's window showed: the person checks it and lets it in,
// nothing to type.

import { useState } from 'preact/hooks';

import { problemOf } from '../api';
import { answerJoin, codePairs, useHomeJoins } from '../home-join';
import { tr } from '../i18n';
import { Button, Card, CardActions, CardHead, Note } from '../kit/parts';
import { usePanel } from '../shell/context';
import { clock } from '../time';
import '../kit/areas/set-home.css';

export function JoinRequests() {
    const panel = usePanel();
    const all = useHomeJoins();
    const [busy, setBusy] = useState<string | null>(null);
    const [error, setError] = useState<string | null>(null);
    // «Добавить устройство» shows a computer's code in its own step: not twice.
    const adding = panel.link.section === 'settings' && panel.link.tab === 'devices' && panel.link.item === 'add';
    const requests = adding ? all.filter((request) => request.kind !== 'turbo') : all;
    if (requests.length === 0) return null;
    const t = tr.devices;
    const answer = async (id: string, allow: boolean): Promise<void> => {
        setBusy(id);
        setError(null);
        try {
            await answerJoin(id, allow);
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(null);
        }
    };
    return (
        <>
            {requests.map((request) => {
                // By the panel's language, not the browser's: «22:58», not «10:58 PM».
                const until = clock(request.expiresAt);
                return (
                    <Card key={request.id} label={t.joinTitle}>
                        <CardHead title={request.kind === 'ear' ? t.joinEar(request.name) : t.joinTurbo(request.name)} sub={t.joinFrom(request.source, until)} />
                        {request.code && (
                            // DESIGN.md «figure»: the number big, digits of one width.
                            <span class="k-set-home-figure" role="img" aria-label={`${t.joinCodeLabel}: ${request.code.split('').join(' ')}`}>
                                {codePairs(request.code)}
                            </span>
                        )}
                        <p class="k-sub">{request.kind === 'ear' ? `${t.joinEarWarn} ${t.joinHint}` : t.joinHint}</p>
                        <CardActions>
                            <Button kind="dark" busy={busy === request.id} disabled={busy !== null} onClick={() => void answer(request.id, true)}>
                                {t.joinAllow}
                            </Button>
                            <Button kind="ghost" disabled={busy !== null} onClick={() => void answer(request.id, false)}>
                                {t.joinDeny}
                            </Button>
                        </CardActions>
                    </Card>
                );
            })}
            {error && <Note tone="danger">{error}</Note>}
        </>
    );
}
