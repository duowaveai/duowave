// Where the hub is and «Сделать хабом» (docs/plans/self-host.md, stage 2: 2.3, 2.4). «Где хаб» sits under the
// regulator «Что может уходить из дома», which holds the hub's place; «Сделать хабом» sits in a Turbo's window: an admin
// at home moves the hub there by its whole snapshot, sees it go piece by piece and can stop it before the commit.

import { useEffect, useState } from 'preact/hooks';

import { api, can, problemOf } from '../api';
import type { HelperView, HubMoveView, HubPlace, HubView } from '../api';
import { tr } from '../i18n';
import { ChoiceGroup, ChoiceRow } from '../kit/areas/set-home';
import { Button, Note, Row, Section } from '../kit/parts';
import { ask } from '../ui/confirm';

const PLACES: HubPlace[] = ['home', 'own', 'cloud'];

const RUNNING = ['asking', 'packing', 'sending', 'committing', 'committed'];

/** The move runs: the view is asked again until it ends. */
function running(move: HubMoveView | null | undefined): boolean {
    return !!move && RUNNING.includes(move.stage);
}

/** The hub's view, asked again every second and a half while a move runs; null — not read, or an older hub. */
export function useHub(): [HubView | null, (view: HubView) => void] {
    const [view, setView] = useState<HubView | null>(null);
    const moving = running(view?.move);
    useEffect(() => {
        let alive = true;
        const read = (): void => {
            api.hub().then(
                (next) => alive && setView(next),
                () => undefined,
            );
        };
        read();
        const timer = moving ? window.setInterval(read, 1500) : undefined;
        return () => {
            alive = false;
            if (timer) window.clearInterval(timer);
        };
    }, [moving]);
    return [view, setView];
}

function placeTitle(place: HubPlace): string {
    const t = tr.helpers;
    return place === 'home' ? t.hubHome : place === 'own' ? t.hubOwn : t.hubCloud;
}

function placeLine(place: HubPlace): string {
    const t = tr.helpers;
    return place === 'home' ? t.hubHomeLine : place === 'own' ? t.hubOwnLine : t.hubCloudLine;
}

/** «Остаться хабом здесь» after a commit the new hub did not follow: asked first, the view back. */
async function stayHere(setView: (view: HubView) => void): Promise<void> {
    const t = tr.helpers;
    if (!(await ask({ title: t.moveStayAsk, text: t.moveStayText, ok: t.moveStayOk, danger: true }))) return;
    setView(await api.stayHub());
}

/** «Где хаб»: the place, chosen by an admin; a hub the regulator would not let be where it is says so. */
export function HubPlaceSection() {
    const t = tr.helpers;
    const [view, setView] = useHub();
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    if (!view) return null;
    const manage = can('users.manage');
    const stay = async (): Promise<void> => {
        setBusy(true);
        setError(null);
        try {
            await stayHere(setView);
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    // The copies moves left here: removed on an admin's word, after the question.
    const removeKept = async (): Promise<void> => {
        if (!(await ask({ title: t.keptAsk, text: t.keptText, ok: t.keptOk, danger: true }))) return;
        setBusy(true);
        setError(null);
        try {
            setView(await api.removeHubKept());
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    const pick = async (place: HubPlace): Promise<void> => {
        setBusy(true);
        setError(null);
        try {
            setView(await api.setHubPlace(place));
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    return (
        <Section title={t.hubTitle}>
            <ChoiceGroup label={t.hubTitle}>
                {PLACES.map((place) => (
                    <ChoiceRow
                        key={place}
                        checked={view.place === place}
                        disabled={!manage || busy || view.paused}
                        title={placeTitle(place)}
                        sub={placeLine(place)}
                        onPick={() => view.place !== place && void pick(place)}
                    />
                ))}
            </ChoiceGroup>
            {!view.lets && <Note tone="warn">{t.hubNotLet}</Note>}
            {view.hubOnStation != null && manage && <Note>{t.hubOnStation(view.hubOnStation)}</Note>}
            {view.paused && <Note>{t.hubPaused}</Note>}
            {view.canStay && manage && (
                <Row
                    title={t.moveStay}
                    sub={t.moveStayLine}
                    end={
                        <Button size="sm" busy={busy} onClick={() => void stay()}>
                            {t.moveStayOk}
                        </Button>
                    }
                />
            )}
            {manage && !!view.kept?.count && (
                <Row
                    title={t.keptTitle}
                    sub={t.keptLine(view.kept.count, view.kept.size)}
                    end={
                        <Button size="sm" busy={busy} disabled={view.paused} onClick={() => void removeKept()}>
                            {t.keptOk}
                        </Button>
                    }
                />
            )}
            {error && <Note tone="danger">{error}</Note>}
            {!manage && <p class="k-sub">{t.hubAdminOnly}</p>}
        </Section>
    );
}

/** How the move stands, in a person's words. */
function moveLine(move: HubMoveView): string {
    const t = tr.helpers;
    switch (move.stage) {
        case 'asking':
            return t.moveAsking;
        case 'packing':
            return t.movePacking;
        case 'sending':
            return t.moveSending(move.sent, move.count);
        case 'committing':
            return t.moveCommitting;
        case 'committed':
            return t.moveCommitted;
        case 'aborted':
            return t.moveAborted;
        default:
            return move.why ? t.moveFailed(move.why) : t.moveFailedPlain;
    }
}

/**
 * «Сделать хабом» in a Turbo's window: for an admin, when this hub can move and the Turbo is one it may go to (on the
 * line over the link, new enough, somewhere the regulator lets the hub be); the move's line while it runs and after.
 */
export function TurboHubRow({ helper }: { helper: HelperView }) {
    const t = tr.helpers;
    const [view, setView] = useHub();
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    if (!view || !can('users.manage')) return null;
    const move = view.move && view.move.helper === helper.id ? view.move : null;
    const offered = view.canMove && view.candidates.includes(helper.id) && !running(view.move);
    // A Turbo that would refuse the hub while «Помогать хабу» is off there: what to switch on, no button.
    const helpOff = view.canMove && !!view.helpOff?.includes(helper.id) && !running(view.move);
    // A Турбо that only helps this home and keeps one of its own: why the hub never moves there, and what to do.
    const otherHome = view.canMove && !!view.otherHome?.includes(helper.id) && !running(view.move);
    if (!offered && !move) {
        if (helpOff) return <Row title={t.makeHub} sub={t.makeHubHelpOff} />;
        return otherHome ? <Row title={t.makeHub} sub={t.makeHubOtherHome} /> : null;
    }
    const run = async (): Promise<void> => {
        // The stations whose voice comes here stay with this computer: said first, above what the move does. What is
        // said or done while the home moves stays here (owner 14.12): said last, right above the button.
        const stations = view.stations ?? [];
        const alice = stations.filter((station) => station.alice).map((station) => station.name);
        const quiet = stations.filter((station) => !station.alice).map((station) => station.name);
        const text = [
            alice.length > 0 && t.makeHubAlice(alice),
            quiet.length > 0 && t.makeHubQuiet(quiet),
            t.makeHubText,
            t.makeHubMeanwhile(stations.length > 0),
        ]
            .filter((part): part is string => Boolean(part))
            .join('\n\n');
        if (!(await ask({ title: t.makeHubAsk(helper.name), text, ok: t.makeHubOk }))) return;
        setBusy(true);
        setError(null);
        try {
            setView(await api.moveHub(helper.id));
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    const abort = async (): Promise<void> => {
        setBusy(true);
        setError(null);
        try {
            setView(await api.abortHubMove());
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    const stay = async (): Promise<void> => {
        setBusy(true);
        setError(null);
        try {
            await stayHere(setView);
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    const stoppable = !!move && ['asking', 'packing', 'sending'].includes(move.stage);
    const stayable = !!move && move.stage === 'committed' && !!view.canStay;
    const failed = move?.stage === 'failed';
    return (
        <>
            <Row
                title={t.makeHub}
                sub={
                    move ? (
                        <span class={failed ? 'k-set-home-warn' : undefined} role={failed ? 'alert' : 'status'}>
                            {stayable ? t.moveStayLine : moveLine(move)}
                        </span>
                    ) : (
                        t.makeHubSub
                    )
                }
                end={
                    stoppable ? (
                        <Button size="sm" busy={busy} onClick={() => void abort()}>
                            {t.moveAbort}
                        </Button>
                    ) : stayable ? (
                        <Button size="sm" busy={busy} onClick={() => void stay()}>
                            {t.moveStay}
                        </Button>
                    ) : offered ? (
                        <Button size="sm" busy={busy} onClick={() => void run()}>
                            {t.makeHub}
                        </Button>
                    ) : undefined
                }
            />
            {error && <Note tone="danger">{error}</Note>}
        </>
    );
}
