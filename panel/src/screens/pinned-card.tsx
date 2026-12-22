// Agents' cards on the desk (docs/plans/widgets-apps.md, §9 and stage 4). «Поставить на стол» in «⋯» of an agent's
// work in the chat pins its card: in a project's chat on that project's desk, else on the person's. The card itself
// carries no button (the stage's hand check of 11.12, finding 9), so a work that made an app shows one «Поставить на
// стол», the hub's answer. The gateway keeps the card under its own id and adds `pinned.<id>` to the desk's layout; the
// panel puts the key there too, the way a widget from «Примерка» lands, so it shows at once at the «Новый виджет»
// place. On the desk the kit draws it: its taps do nothing, no app stands behind it. Its title is the card's, and the
// line beside it names the agent. The agent may update it (`card_update`): the live event `desk.card` names the card,
// and the desk reads it again. «Убрать со стола» takes it off and deletes it. A card that is gone (404) leaves its
// place free; one refused (403) draws nothing.

import type { FunctionComponent } from 'preact';
import { useEffect, useState } from 'preact/hooks';

import { ApiError, PinnedCardView, api, problemOf } from '../api';
import { CardView, drawable, type CardData } from '../cards/card';
import { tr } from '../i18n';
import { usePanel } from '../shell/context';
import { noteCardParts } from '../shell/desk-order';
import { agentNameOf, pinDeskOf, pinnedIdOf, pinnedIdsOf, pinnedKey } from '../shell/pinned-model';
import type { DeskActions, DeskKey, DeskLayout, DeskWidget } from '../shell/widgets';
import { deskActions } from '../shell/widgets';

type Entry =
    | { state: 'loading' }
    | { state: 'ok'; view: PinnedCardView }
    /** Deleted (404): its place is freed. */
    | { state: 'gone' }
    /** Not for this person (403): nothing is drawn. */
    | { state: 'refused' }
    /** Not read (no link, the gateway busy): the last card read, if any, with what went wrong. */
    | { state: 'failed'; problem: string; view?: PinnedCardView };

const entries = new Map<string, Entry>();
/** The newest read of each card: an older answer that comes later is dropped. */
const reads = new Map<string, number>();
let readCount = 0;
const listeners = new Set<() => void>();

/** Work systems' titles by id, for the line naming the agent: read once, when the first pinned card shows. */
let agents: Map<string, string> | null = null;

function notify(): void {
    for (const listener of [...listeners]) listener();
}

function read(id: string): void {
    const seq = ++readCount;
    reads.set(id, seq);
    if (!entries.has(id)) entries.set(id, { state: 'loading' });
    api.deskCard(id).then(
        (view) => {
            if (reads.get(id) !== seq) return;
            entries.set(id, { state: 'ok', view });
            notify();
        },
        (error: unknown) => {
            if (reads.get(id) !== seq) return;
            const status = error instanceof ApiError ? error.status : 0;
            const before = entries.get(id);
            const view = before?.state === 'ok' || before?.state === 'failed' ? before.view : undefined;
            entries.set(id, status === 404 ? { state: 'gone' } : status === 403 ? { state: 'refused' } : { state: 'failed', problem: problemOf(error), view });
            notify();
        },
    );
    if (!agents) {
        agents = new Map();
        api.workSystems()
            .then((answer) => {
                agents = new Map(answer.systems.map((system) => [system.id, system.title]));
                notify();
            })
            .catch(() => undefined);
    }
}

/**
 * The live channel (app.tsx): `desk.card` names a pinned card the agent updated or that was deleted, and the card is
 * read again where this panel shows it. After `hello` (the channel opened again) every card shown is read again.
 */
export function notePinnedCard(name: string, subject?: string | null): void {
    if (name === 'desk.card') {
        if (subject && entries.has(subject)) read(subject);
        return;
    }
    if (name === 'hello') for (const id of [...entries.keys()]) read(id);
}

function useEntries(): void {
    const [, rerender] = useState(0);
    useEffect(() => {
        const update = () => rerender((n) => n + 1);
        listeners.add(update);
        return () => {
            listeners.delete(update);
        };
    }, []);
}

/** The card's body on the desk: the kit draws its parts, and its taps do nothing. */
const noTap = (): void => undefined;

function PinnedBody({ id }: { id: string }) {
    useEntries();
    const entry = entries.get(id) ?? { state: 'loading' as const };
    const view = entry.state === 'ok' || entry.state === 'failed' ? entry.view : undefined;
    const parts = view?.card as CardData | undefined;
    const partsKey = parts ? Object.keys(parts).join() : '';
    // Its kind for «Расставить заново» (shell/desk-order.ts), as an app's card tells it.
    useEffect(() => {
        if (parts) noteCardParts(pinnedKey(id), Object.keys(parts));
    }, [id, partsKey]);
    if (entry.state === 'loading') return <p class="k-small">{tr.cards.loading}</p>;
    return (
        <div class="k-cards-app">
            {parts && drawable(parts) && <CardView app="client" card={parts} tap={noTap} />}
            {entry.state === 'failed' && (
                <p class="k-small k-cards-error" role="alert">
                    {entry.problem}
                </p>
            )}
        </div>
    );
}

/** One component per card: the desk keeps it mounted while the layout and the card change. */
const bodies = new Map<string, FunctionComponent<Record<string, unknown>>>();

function bodyOf(id: string): FunctionComponent<Record<string, unknown>> {
    let body = bodies.get(id);
    if (!body) {
        body = () => <PinnedBody id={id} />;
        body.displayName = `pinned:${id}`;
        bodies.set(id, body);
    }
    return body;
}

/** A card as a desk widget; none, it is deleted or not for this person. */
function widgetOf(id: string): DeskWidget | null {
    const entry = entries.get(id);
    if (entry?.state === 'gone' || entry?.state === 'refused') return null;
    const view = entry?.state === 'ok' || entry?.state === 'failed' ? entry.view : undefined;
    return {
        id,
        key: pinnedKey(id),
        plugin: 'pinned',
        // An agent's card: wide on the grid, any of the four (docs/plans/desk-widgets.md, «Grid and sizes»).
        size: 'wide',
        sizes: ['small', 'wide', 'tall', 'large'],
        initial: false,
        title: view?.title || tr.desk.pinnedTitle,
        source: view ? agentNameOf(view.agent, agents ?? new Map()) : undefined,
        Component: bodyOf(id),
    };
}

/**
 * One pinned card by its widget key, whatever desk it is on, for the computer's desktop (float/): its widget, or null for
 * a card that is deleted or not for this person. Undefined: the key is not a pinned card's.
 */
export function usePinnedWidget(key: string): DeskWidget | null | undefined {
    useEntries();
    const id = pinnedIdOf(key);
    useEffect(() => {
        if (id && !entries.has(id)) read(id);
    }, [id]);
    return id ? widgetOf(id) : undefined;
}

/**
 * The pinned cards of a desk as its widgets, and the desk's actions with «Убрать со стола» that deletes such a card.
 * A card that is gone leaves the layout; one refused stays in it and draws nothing.
 */
export function usePinnedWidgets(desk: DeskKey, layout: DeskLayout, actions: DeskActions): { widgets: DeskWidget[]; actions: DeskActions } {
    useEntries();
    const ids = pinnedIdsOf(layout);
    useEffect(() => {
        for (const id of ids) if (!entries.has(id)) read(id);
    }, [ids.join()]);
    const gone = ids.filter((id) => entries.get(id)?.state === 'gone');
    useEffect(() => {
        for (const id of gone) actions.forget(pinnedKey(id));
    }, [desk, gone.join()]);
    const widgets = ids.map(widgetOf).filter((widget): widget is DeskWidget => !!widget);
    return {
        widgets,
        actions: {
            ...actions,
            hide: (key) => {
                const id = pinnedIdOf(key);
                if (!id) return actions.hide(key);
                // Off the desk and deleted: a pinned card cannot come back from «+».
                actions.forget(key);
                entries.set(id, { state: 'gone' });
                notify();
                api.removeDeskCard(id).catch((error: unknown) => {
                    if (!(error instanceof ApiError && error.status === 404)) console.error('Panel: the pinned card was not deleted', error);
                });
            },
        },
    };
}

/**
 * «Поставить на стол» of an agent's card: the card's parts as they are now, with the agent's id, go on the desk of the
 * chat's project (else the person's). The gateway puts it on that desk's layout; the panel too, at once, at the «Новый
 * виджет» place.
 */
export function pinToDesk({ card, title, agent, work, project }: { card: Record<string, unknown>; title?: string; agent: string; work?: string; project?: string }): Promise<void> {
    const desk = pinDeskOf(project);
    return api.pinDeskCard({ card, title, agent, desk, from: work }).then(({ id, key }) => {
        deskActions(desk).land(pinnedIdOf(key) ? key : pinnedKey(id));
    });
}

/** A card pinned: the line says so, with a way to that desk. */
export function PinnedNote({ project }: { project?: string }) {
    const panel = usePanel();
    return (
        <p class="k-small" role="status">
            {tr.chat.pinnedOnDesk}{' '}
            <button type="button" class="k-link k-small k-link-button" onClick={() => (project ? panel.go('apps', 'desk', project) : panel.go('home'))}>
                {tr.chat.openDesk}
            </button>
        </p>
    );
}
