// Карточки приложений (docs/plans/bus.md, «Пульт»; детали — gateway/src/bus/cards.rs): функция приложения отдаёт
// данные — число с изменением, подпись, линию, столбики, плитки, картинку, 3D-модель, часы, кольца с отсчётом, доли, строки,
// полоску, поле, кнопки, выбор, переключатель, — а пульт рисует их своими деталями. Кода приложения в пульте нет:
// карточка безопасна, легка и одинакова на столе, в телефоне и в чате. Нажатие зовёт функцию приложения (из его
// contributes.panel.calls) и получает новую карточку — или карточка перечитывается.
// The parts are drawn with the kit of the one interface (docs/plans/one-interface.md, stage 3; boards `Main`,
// `PcDesk`): the main button is dark, a choice is chips, the switch and the field are the kit's.
// Two parts came with the agents' cards (docs/plans/own-agent/result-cards.md, «New card parts»): `items`, things in
// rows with a picture, a link to their site and one button, and `file`, a file of the home's folders (file-part.tsx).
// The parts themselves are drawn by parts.tsx, shared with the window SDK; here the panel adds the card's look, its
// pictures (media.tsx) and the call to the app.

import { useEffect, useMemo, useState } from 'preact/hooks';

import { ApiError, CardSpec, problemOf } from '../api';
import { tr } from '../i18n';
import { usePluginVersion } from '../plugins/versions';
import { noteCardParts } from '../shell/desk-order';
import { useApi } from '../sdk';
import { useWidgetRefused } from '../ui/widget';
import { useOnComputer } from '../voice-input';
import { addressed } from '../words';
import { inkOf, LookLayers, lookOf, usePaint } from './look';
import { panelMedia } from './media';
import { CardData, CardMediaContext, CardParts, Tap, cardOf } from './parts';

export { cardOf, drawable, type CardData, type Tap } from './parts';

/**
 * Карточка в словах режима (words.ts, `addressed`): в режиме «Микрофон» её подсказки обращаются к ДиВи, а не к
 * Алисе. Что карточка передаёт обратно приложению (`tap`, `with`, `submit`, `id`), картинки и значения-метки (`tone`,
 * `kind`) не трогаются.
 */
function addressedCard(card: CardData): CardData {
    const walk = (value: unknown): unknown => {
        if (typeof value === 'string') return addressed(value);
        if (Array.isArray(value)) return value.map(walk);
        if (!value || typeof value !== 'object') return value;
        return Object.fromEntries(Object.entries(value).map(([key, inner]) => [key, KEEP.includes(key) ? inner : walk(inner)]));
    };
    return walk(card) as CardData;
}

const KEEP = ['tap', 'with', 'submit', 'id', 'picture', 'model3d', 'look', 'link', 'file', 'tone', 'kind'];

/** Карточка по её данным; `tap` — нажатие кнопки, строки, поля, выбора, переключателя. */
export function CardView({ app, card, tap, busy = false }: { app: string; card: CardData; tap: Tap; busy?: boolean }) {
    const lookKey = JSON.stringify(card.look ?? null);
    const look = useMemo(() => lookOf(card.look), [lookKey]);
    // В рамке стола вид красит весь виджет; без рамки (черновик, чат) — свою коробку.
    const framed = usePaint(app, look);
    // A painted card writes light or dark whatever the panel's theme, framed or not.
    const ink = look ? inkOf(look).ink : null;
    const content = (
        <CardMediaContext.Provider value={panelMedia(app)}>
            <CardParts card={card} tap={tap} busy={busy} ink={ink} />
        </CardMediaContext.Provider>
    );
    if (!look || framed) return content;
    return (
        <div class="k-cards-painted">
            <LookLayers app={app} look={look} />
            <div class="k-cards-painted-body">{content}</div>
        </div>
    );
}

/** A card without its `look`: the person picked it «просто, в теме» (`plain` on the card's spec, «Примерка»). */
export function plainCard(card: CardData): CardData {
    if (card.look === undefined) return card;
    const { look: _look, ...rest } = card;
    return rest;
}

/** Не чаще: перечитывать карточку по своему таймеру. */
const MIN_REFRESH_S = 10;

/** Карточка приложения на столе: зовёт его функцию за данными, перечитывает с переменами его пакета и по таймеру. */
export function AppCard({ app, spec }: { app: string; spec: CardSpec }) {
    const { call } = useApi(app);
    const version = usePluginVersion(app);
    const [card, setCard] = useState<CardData | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const [nonce, setNonce] = useState(0);
    // Refused to this person (403, docs/plans/widgets-apps.md, §8): outside the app's audience. Nothing is drawn, no
    // error line, and the desk leaves the place empty.
    const [refused, setRefused] = useState(false);
    useWidgetRefused(refused);
    const computer = useOnComputer();
    const plain = spec.plain === true;
    const shown = useMemo(() => {
        if (!card) return null;
        const drawn = plain ? plainCard(card) : card;
        return computer ? addressedCard(drawn) : drawn;
    }, [card, computer, plain]);
    useEffect(() => {
        let alive = true;
        call(spec.function, {})
            .then((answer) => {
                if (!alive) return;
                const next = cardOf(answer);
                setRefused(false);
                setCard(next);
                setError(next ? null : tr.cards.notACard(spec.function));
                // Its kind for «Расставить заново» (shell/desk-order.ts): by the parts it draws, no extra request.
                if (next) noteCardParts(`package.${app}.card.${spec.id}`, Object.keys(next));
            })
            .catch((e) => {
                if (!alive) return;
                if (e instanceof ApiError && e.status === 403) setRefused(true);
                else setError(problemOf(e));
            });
        return () => {
            alive = false;
        };
    }, [app, spec.function, version, nonce, call]);
    const every = spec.refreshS ? Math.max(MIN_REFRESH_S, spec.refreshS) : 0;
    useEffect(() => {
        if (!every) return;
        const timer = window.setInterval(() => {
            if (document.visibilityState === 'visible') setNonce((n) => n + 1);
        }, every * 1000);
        return () => window.clearInterval(timer);
    }, [every]);
    const tap = useMemo<Tap>(
        () => (fn, input = {}) => {
            setBusy(true);
            setError(null);
            call(fn, input)
                .then((answer) => {
                    const next = cardOf(answer);
                    if (next) setCard(next);
                    else setNonce((n) => n + 1);
                })
                .catch((e) => {
                    if (e instanceof ApiError && e.status === 403) setRefused(true);
                    else setError(problemOf(e));
                })
                .finally(() => setBusy(false));
        },
        [call],
    );
    if (refused) return null;
    if (!card && !error) return <p class="k-small">{tr.cards.loading}</p>;
    return (
        <div class="k-cards-app">
            {shown && <CardView app={app} card={shown} tap={tap} busy={busy} />}
            {error && (
                <p class="k-small k-cards-error" role="alert">
                    {error}
                </p>
            )}
        </div>
    );
}
