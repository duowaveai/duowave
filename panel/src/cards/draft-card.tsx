// Карточка черновика (docs/plugins/cards.md): первая из `contributes.panel.cards` его манифеста, данные — из
// песочницы мастерской (на примере, как плитка и «Примерка»). Рисует пульт, кода черновика в пульте нет — показ не
// спрашивает «да». Нажатия зовут функции черновика там же.
// «Примерка» draws the same card twice when it has its own look (screens/fitting.tsx): the hook and the box are shared.

import type { ComponentChildren } from 'preact';
import { useEffect, useMemo, useState } from 'preact/hooks';

import { CardSpec, DraftTrying, api, problemOf } from '../api';
import type { SlotContribution } from '../shell/slot';
import { CardData, CardView, Tap, cardOf, plainCard } from './card';
import { tr } from '../i18n';
import { useWidgetSize, WidgetSkeleton } from '../ui/widget';

async function callDraft(id: string, fn: string, input: unknown, trying: DraftTrying): Promise<unknown> {
    const report = await api.runDraft(id, fn, input, trying);
    if (!report.ok) throw new Error(report.error ?? tr.cards.fnFailed(fn));
    return report.result;
}

/** Карточки черновика по его манифесту; нет манифеста или карточек — пусто. */
export async function draftCards(id: string): Promise<CardSpec[]> {
    try {
        const manifest = JSON.parse((await api.readDraftFile(id, 'manifest.json')).content);
        const cards = manifest?.contributes?.panel?.cards;
        return Array.isArray(cards) ? cards.filter((card: CardSpec) => card && typeof card.id === 'string' && typeof card.function === 'string') : [];
    } catch {
        return [];
    }
}

/** A draft's first card as the desk would get it: its spec, the card its function gave, and taps on it. */
export interface DraftCard {
    /** undefined: still reading the manifest; null: the draft has no card. */
    spec: CardSpec | null | undefined;
    card: CardData | null;
    error: string | null;
    busy: boolean;
    tap: Tap;
}

/**
 * The draft's first card, read again with `nonce`. `trying`: on the example and with the plain settings; `onWidget`:
 * the desk's contribution it makes (its id goes on the desk). Read again, the card shown stays until the new one comes.
 */
export function useDraftCard(id: string, nonce: number, trying?: DraftTrying, onWidget?: (contribution: SlotContribution) => void): DraftCard {
    const [spec, setSpec] = useState<CardSpec | null | undefined>(undefined);
    const [card, setCard] = useState<CardData | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const settings = JSON.stringify(trying?.settings ?? {});
    const how = useMemo<DraftTrying>(() => ({ example: trying?.example ?? true, settings: trying?.settings }), [trying?.example, settings]);
    // Another draft: nothing of the one before.
    useEffect(() => {
        setSpec(undefined);
        setCard(null);
    }, [id]);
    useEffect(() => {
        let alive = true;
        setError(null);
        void (async () => {
            const found = (await draftCards(id))[0] ?? null;
            if (!alive) return;
            setSpec(found);
            if (!found) {
                setCard(null);
                return;
            }
            // All four sizes, as the desk takes a card (plugins/loader.ts). The size «Примерка» marks: the card's own (an
            // old `large` is wide), else wide (docs/plans/desk-widgets.md, «Примерка»).
            onWidget?.({
                id: `card.${found.id}`,
                title: found.title,
                size: found.size === 'large' ? 'wide' : (found.size ?? 'wide'),
                sizes: ['small', 'wide', 'tall', 'large'],
                Component: () => null,
            });
            try {
                const next = cardOf(await callDraft(id, found.function, {}, how));
                if (!alive) return;
                setCard(next);
                if (!next) setError(tr.cards.notACard(found.function));
            } catch (e) {
                if (alive) setError(e instanceof Error && !('status' in e) ? e.message : problemOf(e));
            }
        })();
        return () => {
            alive = false;
        };
    }, [id, nonce, how]);
    const tap = (fn: string, input: unknown = {}): void => {
        setBusy(true);
        setError(null);
        callDraft(id, fn, input, how)
            .then((answer) => {
                const next = cardOf(answer);
                if (next) setCard(next);
            })
            .catch((e) => setError(e instanceof Error ? e.message : problemOf(e)))
            .finally(() => setBusy(false));
    };
    return { spec, card, error, busy, tap };
}

/**
 * The card of a draft in its box: the card, «загружаю», or what went wrong. `desk`: its look as the desk draws it, a sky
 * or a picture only (docs/plans/desk-widgets.md, decision 7).
 */
export function DraftCardBox({ id, card, error, busy, tap, desk = false }: { id: string; card: CardData | null; error: string | null; busy: boolean; tap: Tap; desk?: boolean }) {
    // In a size's box («Примерка»): a skeleton while it reads, as on the desk.
    const boxed = useWidgetSize() !== null;
    return (
        <div class="k-cards-app">
            {card ? <CardView app={id} card={card} tap={tap} busy={busy} desk={desk} /> : !error && (boxed ? <WidgetSkeleton /> : <p class="k-small">{tr.cards.loading}</p>)}
            {error && (
                <p class="k-small k-cards-error" role="alert">
                    {error}
                </p>
            )}
        </div>
    );
}

/**
 * Карточка черновика, как она встанет на стол (с `plain` в её описании — без своего вида). `nonce` — показать заново
 * после правки; `trying` — на примере и с обычными настройками; `onWidget` — какой вклад стола из неё выйдет (его id
 * ставится на стол); `fallback` — что показать, если карточек у черновика нет (фразы навыка).
 */
export function DraftCardPreview({
    id,
    nonce,
    trying,
    onWidget,
    fallback,
}: {
    id: string;
    nonce: number;
    trying?: DraftTrying;
    onWidget?: (contribution: SlotContribution) => void;
    fallback?: ComponentChildren;
}) {
    const { spec, card, error, busy, tap } = useDraftCard(id, nonce, trying, onWidget);
    if (spec === undefined) return <p class="k-small">{tr.cards.loadingCard}</p>;
    if (spec === null) return <>{fallback ?? null}</>;
    return <DraftCardBox id={id} card={card && spec.plain ? plainCard(card) : card} error={error} busy={busy} tap={tap} />;
}
