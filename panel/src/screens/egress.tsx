// «Выход в интернет», the VPN (docs/plans/own-server.md, stage 3; the owner's sample of 16.11 is a phone VPN: «Главная ·
// Локации · Настройки»), laid out with the kit of the one interface (docs/plans/one-interface.md, stage 8). One place
// for the whole VPN: the gateway decides who goes through a server (src/egress), the «VPN» app keeps the
// subscriptions and the servers (its functions are called through api.callPackage). Tabs (`?tab=` in the address picks
// one):
// - «Главная»: the big state with «Выкл · Вкл», the line of who goes through the server now, the chosen location and
//   «Автолокация», «Недавние»;
// - «Локации»: search, the order, every server of every subscription with its flag, country and city, signal bars
//   from the delay and a tick on the chosen one;
// - «Настройки»: «Открывать напрямую то, что работает из страны дома», «Режим VPN для DuoWave» (a window: all, all but
//   the chosen, only the chosen, with the list of those who go online in DuoWave), «Если VPN не отвечает» for all, the
//   home country (a window), own addresses;
// - «Подписки»: the subscriptions and links, each opens its window (check, refresh, rename, remove), «Добавить
//   подписку» is a window too; the protocols.
// The page head and «‹ Приватность» are drawn by the settings page (screens/set/privacy.tsx): the screen starts with
// its tabs. The former shell (a Turbo's own panel) shows the same screen in its section window. Countries come from
// `Intl.DisplayNames`, flags are emoji. The panel never sees links and keys: the app gives only names, countries, the
// delay and the subscription's host. What the kit has no part for is in kit/areas/set-home-vpn.css.

import type { ComponentChildren } from 'preact';
import { useCallback, useEffect, useMemo, useState } from 'preact/hooks';

import { EgressConnection, EgressOnDownAll, EgressPick, EgressRow, EgressView, api, can, problemOf } from '../api';
import { useNarrow } from '../chat/state';
import { countryName, flagOf } from '../country';
import { formatList, tr, useLanguage } from '../i18n';
import { KCheck, KChevron, KPlus, KShield, KSparkle } from '../kit/icons';
import {
    Button,
    CardActions,
    Chip,
    Chips,
    DangerRow,
    Empty,
    Field,
    Input,
    Note,
    Row,
    RowGroup,
    SearchField,
    Section,
    Segments,
    Select,
    SkeletonRows,
    State,
    StatusDot,
    TextArea,
    Toggle,
    type Tone,
} from '../kit/parts';
import { useUid } from '../kit/uid';
import { usePanel } from '../shell/context';
import { ask } from '../ui/confirm';
import { SaveBar, Sheet, WinSection } from '../ui/sheet';
import '../kit/areas/set-home-vpn.css';

type Tab = 'home' | 'places' | 'settings' | 'subs';

/** Приложение «VPN» каталога (пакет `own-server` до случайных id): к нему идут вызовы, пока шлюз не назвал своё. */
const VPN_APP = 'p-2a4594f148e9';
/** Как часто экран перечитывает VPN, пока открыт; чаще — пока подписка читается или подключение запускается. */
const REFRESH_MS = 5_000;
const BUSY_MS = 1_500;
/** Сколько имён в строке «Через сервер: …», остальное — «ещё N». */
const NAMES_SHOWN = 4;
/** «Недавние» — последние выбранные руками серверы, в этом браузере. */
const RECENT_KEY = 'vpn-recent';
const RECENT_MAX = 3;

/** Протоколы программы «VPN»: имена одни на всех языках. */
const PROTOCOLS = ['VLESS + Reality', 'VLESS + XHTTP', 'Hysteria 2', 'TUIC v5', 'Shadowsocks 2022', 'Trojan', 'AnyTLS', 'WireGuard'];

/** Страны ISO 3166-1 для «Страны дома». */
const COUNTRIES =
    'AD AE AF AG AI AL AM AO AQ AR AS AT AU AW AX AZ BA BB BD BE BF BG BH BI BJ BL BM BN BO BQ BR BS BT BW BY BZ CA CC CD CF CG CH CI CK CL CM CN CO CR CU CV CW CX CY CZ DE DJ DK DM DO DZ EC EE EG EH ER ES ET FI FJ FK FM FO FR GA GB GD GE GF GG GH GI GL GM GN GP GQ GR GS GT GU GW GY HK HN HR HT HU ID IE IL IM IN IO IQ IR IS IT JE JM JO JP KE KG KH KI KM KN KP KR KW KY KZ LA LB LC LI LK LR LS LT LU LV LY MA MC MD ME MF MG MH MK ML MM MN MO MP MQ MR MS MT MU MV MW MX MY MZ NA NC NE NF NG NI NL NO NP NR NU NZ OM PA PE PF PG PH PK PL PM PN PR PS PT PW PY QA RE RO RS RU RW SA SB SC SD SE SG SH SI SJ SK SL SM SN SO SR SS ST SV SX SY SZ TC TD TF TG TH TJ TK TL TM TN TO TR TT TV TW TZ UA UG UM US UY UZ VA VC VE VG VI VN VU WF WS YE YT ZA ZM ZW'.split(
        ' ',
    );

// ─── Данные приложения «VPN» (его /call/status) ──────────────────────────────────────

interface VpnServer {
    name: string;
    country?: string | null;
    delayMs?: number | null;
    up?: boolean | null;
}

interface VpnConnection {
    id: string;
    name: string;
    country?: string | null;
    state: 'up' | 'down' | 'starting';
    mode: 'auto' | 'manual';
    choice?: string | null;
    current?: string | null;
    servers: VpnServer[];
    subscription?: { host: string; updatedAt?: number | null; reading?: boolean; error?: string | null } | null;
    skipped: Array<{ scheme: string; reason: string }>;
}

interface VpnStatus {
    connections: VpnConnection[];
    max?: number;
}

interface Recent {
    connection: string;
    name: string;
}

/** Код страны из флага в начале имени сервера: «🇳🇱 Амстердам» → NL. */
function flagCode(name: string): string | null {
    const found = name.match(/^(\p{Regional_Indicator})(\p{Regional_Indicator})/u);
    if (!found) return null;
    return String.fromCharCode(...[found[1], found[2]].map((part) => (part.codePointAt(0) ?? 0) - 0x1f1e6 + 65));
}

function withoutFlag(name: string): string {
    return name.replace(/^\p{Regional_Indicator}{2}\s*/u, '').trim();
}

/** Страна и город сервера: «Казахстан» и «Алматы»; город, что совпал со страной, не повторяется. */
function placeOf(server: VpnServer, connection: VpnConnection | undefined, locale: string): { code: string | null; country: string; city: string } {
    const code = (server.country ?? flagCode(server.name) ?? connection?.country ?? null)?.toUpperCase() ?? null;
    const city = withoutFlag(server.name);
    const country = code ? countryName(code, locale) : '';
    if (!country) return { code, country: city, city: '' };
    if (!city || city.toLowerCase() === country.toLowerCase()) return { code, country, city: '' };
    return { code, country, city };
}

/** The country and the city in one line: «Нидерланды, Амстердам». */
function placeLine(place: { country: string; city: string }): string {
    return place.city ? `${place.country}, ${place.city}` : place.country;
}

/** Полоски сигнала по задержке: 3 — до 120 мс, 2 — до 250, 1 — дольше, 0 — не мерили; null — не отвечает. */
function barsOf(server: VpnServer): number | null {
    if (server.up === false) return null;
    if (typeof server.delayMs !== 'number') return 0;
    return server.delayMs <= 120 ? 3 : server.delayMs <= 250 ? 2 : 1;
}

function readRecent(): Recent[] {
    try {
        const raw = JSON.parse(localStorage.getItem(RECENT_KEY) ?? '[]') as unknown;
        return Array.isArray(raw) ? (raw as Recent[]).filter((one) => one && typeof one.name === 'string').slice(0, RECENT_MAX) : [];
    } catch {
        return [];
    }
}

function rememberRecent(entry: Recent): Recent[] {
    const next = [entry, ...readRecent().filter((one) => !(one.connection === entry.connection && one.name === entry.name))].slice(0, RECENT_MAX);
    try {
        localStorage.setItem(RECENT_KEY, JSON.stringify(next));
    } catch {
        // без памяти браузера — без «Недавних»
    }
    return next;
}

/** Слова программы из отказа: шлюз заворачивает их в «…{"error":"…"}». */
function errorText(error: unknown): string {
    const message = problemOf(error);
    const found = message.match(/"error"\s*:\s*"((?:[^"\\]|\\.)*)"/);
    if (!found) return message;
    try {
        return JSON.parse(`"${found[1]}"`) as string;
    } catch {
        return found[1];
    }
}

function names(list: string[]): string {
    const shown = list.slice(0, NAMES_SHOWN);
    if (list.length > NAMES_SHOWN) shown.push(tr.egress.andMore(list.length - NAMES_SHOWN));
    return formatList(shown);
}

function connectionLabel(connection: EgressConnection | VpnConnection | undefined, id: string): string {
    if (!connection) return id;
    return `${flagOf(connection.country ?? null)} ${connection.name}`.trim();
}

/** Строка «отмечена» в списке «Режима VPN для DuoWave». */
function isChosen(view: EgressView, row: EgressRow): boolean {
    if (view.pick === 'except') return row.route === 'direct';
    if (view.pick === 'only') return row.route !== 'auto' && row.route !== 'direct';
    return false;
}

/** A subscription's words for its row and its window: the facts in one line, the state and its dot. */
function connectionFacts(connection: VpnConnection, locale: string): { meta: string; state: string; tone: Tone } {
    const sub = connection.subscription;
    const when = sub?.updatedAt ? new Intl.DateTimeFormat(locale, { dateStyle: 'short', timeStyle: 'short' }).format(new Date(sub.updatedAt * 1000)) : null;
    const reading = !!sub?.reading && connection.servers.length === 0;
    const state = reading ? 'starting' : connection.state;
    return {
        meta: [tr.egress.servers(connection.servers.length), sub ? tr.egress.subHost(sub.host) : null, when ? tr.egress.updated(when) : null].filter(Boolean).join(' · '),
        state: reading ? tr.egress.connReading : state === 'up' ? tr.egress.connUp : state === 'down' ? tr.egress.connDown : tr.egress.connStarting,
        tone: state === 'up' ? 'ok' : state === 'down' ? 'danger' : 'run',
    };
}

// ─── Parts of this screen (kit/areas/set-home-vpn.css) ───────────────────────────────

/** The power mark of the chosen half of «Выкл · Вкл», drawn as the kit's icons (24 × 24, stroke 1.75). */
function PowerIcon() {
    return (
        <svg aria-hidden="true" width={18} height={18} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">
            <path d="M12 3v8" />
            <path d="M6.3 7.3a8 8 0 1 0 11.4 0" />
        </svg>
    );
}

/** A small tick for a cell of the mode's mark. */
function CellTick() {
    return (
        <svg aria-hidden="true" width={10} height={10} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3.5" stroke-linecap="round" stroke-linejoin="round">
            <path d="M5 12.5l4.5 4.5L19 7.5" />
        </svg>
    );
}

/** Signal bars: how many count, or null when the server does not answer. */
function Bars({ level }: { level: number | null }) {
    return (
        <span class={`k-set-home-vpn-bars${level === null ? ' is-dead' : ''}`} aria-hidden="true">
            {[1, 2, 3].map((step) => (
                <span key={step} class={`k-set-home-vpn-bar${level !== null && level >= step ? ' is-on' : ''}`} />
            ))}
        </span>
    );
}

/** A flag in the round place of a row's icon; without a country, a shield. `large` fills a window's head. */
function Flag({ code, large }: { code: string | null; large?: boolean }) {
    return (
        <span class={`k-set-home-vpn-flag${large ? ' is-lg' : ''}`} aria-hidden="true">
            {code ? flagOf(code) : <KShield size={16} />}
        </span>
    );
}

/** «Автолокация»: a spark in the same round place as a flag. */
function AutoMark() {
    return (
        <span class="k-set-home-vpn-flag" aria-hidden="true">
            <KSparkle size={16} />
        </span>
    );
}

/** The chosen one of a list: a tick, and the word for screen readers. */
function Picked() {
    return (
        <>
            <KCheck size={18} />
            <span class="k-hide">{tr.egress.chosenMark}</span>
        </>
    );
}

/** One of a few choices as a row of the kit, with a round mark on the right: the kit's rows have no radio. */
function ChoiceRow({
    checked,
    onPick,
    disabled,
    icon,
    title,
    sub,
    badge,
    compact,
}: {
    checked: boolean;
    onPick: () => void;
    disabled?: boolean;
    icon?: ComponentChildren;
    title: ComponentChildren;
    sub?: ComponentChildren;
    badge?: ComponentChildren;
    compact?: boolean;
}) {
    return (
        <button
            type="button"
            role="radio"
            aria-checked={checked}
            class={`k-row k-row-link k-set-home-vpn-choice${compact ? ' is-compact' : ''}`}
            disabled={disabled}
            onClick={onPick}
        >
            {icon}
            <span class="k-row-main">
                <span class="k-row-t">{title}</span>
                {sub && <span class="k-row-s">{sub}</span>}
            </span>
            {badge && <span class="k-row-value">{badge}</span>}
            <span class="k-set-home-vpn-radio" aria-hidden="true">
                {checked && <KCheck size={14} />}
            </span>
        </button>
    );
}

/** A note with its words and a button under them: no app, no yes, the home country. */
function ActionNote({ tone, action, children }: { tone?: 'warn'; action: ComponentChildren; children: ComponentChildren }) {
    return (
        <Note tone={tone}>
            <div class="k-set-home-vpn-note">
                <p>{children}</p>
                {action}
            </div>
        </Note>
    );
}

// ─── Состояние экрана ──────────────────────────────────────────────────────────────

interface Vpn {
    view: EgressView;
    status: VpnStatus | null;
    statusProblem: string | null;
    busy: boolean;
    change: (work: () => Promise<EgressView | void>) => Promise<void>;
    call: <T = unknown>(fn: string, input?: unknown) => Promise<T>;
    reload: () => void;
    mayEdit: boolean;
    /**
     * Приложение VPN стоит, но выключено (его выключил надзор или человек): подключения и подписки на месте, только
     * программа не идёт. Окно говорит «VPN выключен» и включает его, а не «Нет подписки» (проверка начисто 18.11, п. 18).
     */
    appOff: boolean;
}

function useVpn(): { vpn: Vpn | null; problem: string | null; setProblem: (text: string | null) => void } {
    const [view, setView] = useState<EgressView | null>(null);
    const [status, setStatus] = useState<VpnStatus | null>(null);
    const [statusProblem, setStatusProblem] = useState<string | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const [appOff, setAppOff] = useState(false);
    const [tick, setTick] = useState(0);
    const reload = useCallback(() => setTick((now) => now + 1), []);
    useEffect(() => {
        let alive = true;
        api.egress().then(
            (answer) => {
                if (!alive) return;
                setView(answer);
                if (answer.app)
                    api.callPackage<VpnStatus>(answer.app, 'status').then(
                        (next) => {
                            if (!alive) return;
                            setStatus(next);
                            setStatusProblem(null);
                            setAppOff(false);
                        },
                        (error) => {
                            if (!alive) return;
                            setStatusProblem(errorText(error));
                            // Не ответило — выключено ли оно: тогда это не «нет подписки», а «VPN выключен».
                            api.packages().then(
                                (list) => alive && setAppOff(list.packages.find((entry) => entry.id === answer.app)?.enabled === false),
                                () => undefined,
                            );
                        },
                    );
                else setStatus(null);
            },
            (error) => alive && setProblem(problemOf(error)),
        );
        return () => {
            alive = false;
        };
    }, [tick]);
    const starting = (status?.connections ?? []).some((one) => one.state === 'starting' || one.subscription?.reading);
    useEffect(() => {
        const timer = window.setInterval(reload, starting ? BUSY_MS : REFRESH_MS);
        return () => window.clearInterval(timer);
    }, [reload, starting]);
    const change = useCallback(
        async (work: () => Promise<EgressView | void>) => {
            setBusy(true);
            setProblem(null);
            try {
                const answer = await work();
                if (answer) setView(answer);
            } catch (error) {
                setProblem(errorText(error));
            } finally {
                setBusy(false);
                reload();
            }
        },
        [reload],
    );
    const app = view?.app ?? null;
    const call = useCallback(<T,>(fn: string, input: unknown = {}) => api.callPackage<T>(app ?? VPN_APP, fn, input), [app]);
    if (!view) return { vpn: null, problem, setProblem };
    return { vpn: { view, status, statusProblem, busy, change, call, reload, mayEdit: can('settings.edit'), appOff }, problem, setProblem };
}

/** Подключение, через которое идут «все»: выбранное, иначе первое, что отвечает. */
function mainConnection(vpn: Vpn): VpnConnection | undefined {
    const list = vpn.status?.connections ?? [];
    return list.find((one) => one.id === vpn.view.preferred) ?? list.find((one) => one.state === 'up') ?? list[0];
}

// ─── Главная ─────────────────────────────────────────────────────────────────────

function HomeTab({ vpn, go }: { vpn: Vpn; go: (tab: Tab) => void }) {
    const locale = useLanguage();
    const panel = usePanel();
    const heading = useUid();
    const { view } = vpn;
    const connections = vpn.status?.connections ?? [];
    const main = mainConnection(vpn);
    const [recent, setRecent] = useState<Recent[]>(readRecent);
    const down = view.on && view.rows.some((row) => row.decision.kind === 'down');
    const through = view.rows.filter((row) => row.decision.kind === 'via' || row.decision.kind === 'down');
    const state = !view.anyReported && connections.length === 0 ? 'none' : !view.on ? 'off' : down ? 'down' : 'on';
    const hint =
        state === 'none'
            ? tr.egress.hintNone
            : state === 'off'
              ? tr.egress.hintOff
              : state === 'down'
                ? view.onDownAll === 'wait'
                    ? tr.egress.hintDownWait
                    : view.onDownAll === 'direct'
                      ? tr.egress.hintDownDirect
                      : tr.egress.hintDownSafe
                : through.length
                  ? tr.egress.hintVia(names(through.map((row) => row.name)))
                  : tr.egress.hintNothing;
    const current = main?.current ? main.servers.find((one) => one.name === main.current) ?? { name: main.current } : undefined;
    const place = current ? placeOf(current, main, locale) : null;
    const auto = !main || main.mode === 'auto';
    const chosenCount = view.rows.filter((row) => isChosen(view, row)).length;
    const home = view.home && view.home !== 'none' ? countryName(view.home, locale) : null;
    const pickServer = (entry: Recent) =>
        vpn.change(async () => {
            await vpn.call('select', { connection: entry.connection, name: entry.name });
            setRecent(rememberRecent(entry));
            if (connections.length > 1 && view.preferred !== entry.connection) return api.setEgress({ preferred: entry.connection });
        });
    const pickAuto = () =>
        vpn.change(async () => {
            for (const one of connections) if (one.mode !== 'auto') await vpn.call('select', { connection: one.id, name: 'auto' });
            if (view.preferred) return api.setEgress({ preferred: null });
        });
    const tone: Tone = state === 'on' ? 'ok' : state === 'down' ? 'danger' : 'off';
    const line =
        view.pick === 'only'
            ? tr.egress.onlyLine(chosenCount)
            : view.pick === 'except'
              ? tr.egress.exceptLine(chosenCount)
              : view.homeDirect
                ? home && view.home
                    ? tr.egress.homeDirectLine(`${flagOf(view.home)} ${home}`)
                    : tr.egress.homeDirectLineNoCountry
                : tr.egress.pickAllSub;
    const recentRows = connections.length
        ? recent.flatMap((entry) => {
              const connection = connections.find((one) => one.id === entry.connection);
              const server = connection?.servers.find((one) => one.name === entry.name);
              return connection && server ? [{ entry, connection, server }] : [];
          })
        : [];
    return (
        <>
            {!view.app && (
                <ActionNote action={<Button onClick={() => panel.go('magicplace', 'store', VPN_APP)}>{tr.egress.openCatalog}</Button>}>{tr.egress.noApp}</ActionNote>
            )}
            {view.app && !view.anyReported && connections.length > 0 && (
                <ActionNote tone="warn" action={<Button onClick={() => panel.go('skills', 'installed', view.app ?? undefined)}>{tr.egress.openApp}</Button>}>
                    {tr.egress.noYes}
                </ActionNote>
            )}
            {view.app && connections.length > 0 && !view.home && view.homeDirect && view.pick !== 'only' && (
                <ActionNote tone="warn" action={<Button onClick={() => go('settings')}>{tr.egress.homeAskAction}</Button>}>
                    <strong>{tr.egress.homeAsk}</strong> {tr.egress.homeAskAbout}
                </ActionNote>
            )}
            <section class="k-set-home-vpn-hero" aria-labelledby={heading}>
                <h2 class="k-set-home-vpn-state" id={heading}>
                    {state === 'none' ? tr.egress.stateNone : state === 'off' ? tr.egress.stateOff : state === 'down' ? tr.egress.stateDown : tr.egress.stateOn}
                </h2>
                <p class="k-set-home-vpn-hint">
                    <StatusDot tone={tone} />
                    <span class="k-set-home-vpn-hint-text">{hint}</span>
                </p>
                <div class="k-set-home-vpn-power" role="radiogroup" aria-label={tr.egress.switchLabel} aria-busy={vpn.busy}>
                    <button
                        type="button"
                        role="radio"
                        class="k-set-home-vpn-power-item"
                        aria-checked={!view.on}
                        disabled={!vpn.mayEdit || vpn.busy}
                        onClick={() => view.on && void vpn.change(() => api.setEgress({ on: false }))}
                    >
                        {!view.on && <PowerIcon />}
                        {tr.egress.switchOff}
                    </button>
                    <button
                        type="button"
                        role="radio"
                        class="k-set-home-vpn-power-item is-on"
                        aria-checked={view.on}
                        disabled={!vpn.mayEdit || vpn.busy || (!view.on && connections.length === 0)}
                        onClick={() => !view.on && void vpn.change(() => api.setEgress({ on: true }))}
                    >
                        {view.on && <PowerIcon />}
                        {tr.egress.switchOn}
                    </button>
                </div>
                {view.on && (
                    <button type="button" class="k-set-home-vpn-link" onClick={() => go('settings')}>
                        <span>{line}</span>
                        <KChevron size={16} />
                    </button>
                )}
            </section>
            {connections.length === 0 ? (
                <Section label={tr.egress.placeNone} group>
                    <Row icon={<Flag code={null} />} title={tr.egress.placeNone} sub={tr.egress.placeNoneSub} onClick={() => go('subs')} disabled={!view.app} />
                </Section>
            ) : (
                <Section title={state === 'on' ? tr.egress.placeConnected : tr.egress.placeChosen} group>
                    <Row
                        icon={<Flag code={place?.code ?? null} />}
                        title={auto ? tr.egress.placeAuto : place?.country || (main?.choice ? withoutFlag(main.choice) : tr.egress.placeChosen)}
                        sub={auto ? (place ? tr.egress.placeAutoNow(placeLine(place)) : undefined) : place?.city || undefined}
                        onClick={() => go('places')}
                    />
                    {!auto && (
                        <Row
                            icon={<AutoMark />}
                            title={tr.egress.autoTitle}
                            sub={tr.egress.autoSub}
                            value={<Chip>{tr.egress.autoBadge}</Chip>}
                            chevron={false}
                            disabled={!vpn.mayEdit || vpn.busy}
                            onClick={() => void pickAuto()}
                        />
                    )}
                </Section>
            )}
            {recentRows.length > 0 && (
                <Section title={tr.egress.recent} group>
                    {recentRows.map(({ entry, connection, server }) => {
                        const where = placeOf(server, connection, locale);
                        return (
                            <Row
                                key={`${entry.connection}/${entry.name}`}
                                icon={<Flag code={where.code} />}
                                title={where.country}
                                sub={where.city || undefined}
                                end={<Bars level={barsOf(server)} />}
                                chevron={false}
                                disabled={!vpn.mayEdit || vpn.busy}
                                onClick={() => void pickServer(entry)}
                            />
                        );
                    })}
                </Section>
            )}
        </>
    );
}

// ─── Локации ─────────────────────────────────────────────────────────────────────

type Order = 'speed' | 'name';

function PlacesTab({ vpn, go }: { vpn: Vpn; go: (tab: Tab) => void }) {
    const locale = useLanguage();
    const [query, setQuery] = useState('');
    const [sort, setSort] = useState<Order>('speed');
    const connections = vpn.status?.connections ?? [];
    const main = mainConnection(vpn);
    const auto = !main || main.mode === 'auto';
    const many = connections.length > 1;
    const all = useMemo(
        () =>
            connections.flatMap((connection) =>
                connection.servers.map((server) => ({ connection, server, place: placeOf(server, connection, locale) })),
            ),
        [connections, locale],
    );
    const needle = query.trim().toLocaleLowerCase(locale);
    const shown = all
        .filter((one) => !needle || `${one.place.country} ${one.place.city} ${one.server.name} ${one.connection.name}`.toLocaleLowerCase(locale).includes(needle))
        .sort((a, b) => {
            if (sort === 'name') return `${a.place.country} ${a.place.city}`.localeCompare(`${b.place.country} ${b.place.city}`, locale);
            const delay = (one: VpnServer) => (one.up === false ? 1e9 : typeof one.delayMs === 'number' ? one.delayMs : 1e8);
            return delay(a.server) - delay(b.server);
        });
    const best = all.filter((one) => one.server.up !== false && typeof one.server.delayMs === 'number').sort((a, b) => (a.server.delayMs ?? 0) - (b.server.delayMs ?? 0))[0];
    const pick = (connection: VpnConnection, server: VpnServer) =>
        vpn.change(async () => {
            await vpn.call('select', { connection: connection.id, name: server.name });
            rememberRecent({ connection: connection.id, name: server.name });
            if (many && vpn.view.preferred !== connection.id) return api.setEgress({ preferred: connection.id });
        });
    const pickAuto = () =>
        vpn.change(async () => {
            for (const one of connections) if (one.mode !== 'auto') await vpn.call('select', { connection: one.id, name: 'auto' });
            if (vpn.view.preferred) return api.setEgress({ preferred: null });
        });
    if (connections.length === 0)
        return (
            <Empty
                title={tr.egress.placesEmpty}
                text={tr.egress.placesEmptyAbout}
                action={vpn.view.app && vpn.mayEdit ? <Button onClick={() => go('subs')}>{tr.egress.add}</Button> : undefined}
            />
        );
    return (
        <>
            <div class="k-set-home-vpn-tools">
                <div class="k-set-home-vpn-grow">
                    <SearchField value={query} onInput={setQuery} placeholder={tr.egress.placesSearch} />
                </div>
                <Segments<Order>
                    role="group"
                    size="sm"
                    label={tr.egress.sortLabel}
                    value={sort}
                    onChange={setSort}
                    items={[
                        { id: 'speed', label: tr.egress.sortSpeed },
                        { id: 'name', label: tr.egress.sortName },
                    ]}
                />
            </div>
            {needle && shown.length === 0 ? (
                <p class="k-sub k-set-home-vpn-about" role="status">
                    {tr.egress.nothingFound}
                </p>
            ) : (
                <RowGroup label={tr.egress.tabPlaces}>
                    {!needle && (
                        <Row
                            icon={<AutoMark />}
                            title={
                                <>
                                    {tr.egress.autoTitle}
                                    {auto && <span class="k-hide"> {tr.egress.chosenMark}</span>}
                                </>
                            }
                            sub={tr.egress.autoSub}
                            value={<Chip>{tr.egress.autoBadge}</Chip>}
                            end={
                                <>
                                    {auto && <KCheck size={18} />}
                                    <Bars level={best ? barsOf(best.server) : 0} />
                                </>
                            }
                            chevron={false}
                            disabled={!vpn.mayEdit || vpn.busy}
                            onClick={() => void pickAuto()}
                        />
                    )}
                    {shown.map(({ connection, server, place }) => {
                        const chosen = !auto && connection.id === main?.id && connection.mode === 'manual' && connection.choice === server.name;
                        const dead = server.up === false;
                        return (
                            <Row
                                key={`${connection.id}/${server.name}`}
                                icon={<Flag code={place.code} />}
                                title={
                                    <>
                                        <span class={dead ? 'k-set-home-vpn-dead' : undefined}>{place.country}</span>
                                        {chosen && <span class="k-hide"> {tr.egress.chosenMark}</span>}
                                    </>
                                }
                                sub={
                                    [place.city || null, many ? connection.name : null, dead ? tr.egress.deadServer : typeof server.delayMs === 'number' ? tr.egress.ms(server.delayMs) : null]
                                        .filter(Boolean)
                                        .join(' · ') || undefined
                                }
                                end={
                                    <>
                                        {chosen && <KCheck size={18} />}
                                        <Bars level={barsOf(server)} />
                                    </>
                                }
                                chevron={false}
                                disabled={!vpn.mayEdit || vpn.busy}
                                onClick={() => void pick(connection, server)}
                            />
                        );
                    })}
                </RowGroup>
            )}
        </>
    );
}

// ─── Настройки ───────────────────────────────────────────────────────────────────

const PICKS: Array<{ id: EgressPick; title: () => string; sub: () => string }> = [
    { id: 'all', title: () => tr.egress.pickAll, sub: () => tr.egress.pickAllSub },
    { id: 'except', title: () => tr.egress.pickExcept, sub: () => tr.egress.pickExceptSub },
    { id: 'only', title: () => tr.egress.pickOnly, sub: () => tr.egress.pickOnlySub },
];

/** Значок режима: четыре клетки — залитые идут через VPN, с галочкой — выбранные. */
function PickIcon({ id }: { id: EgressPick }) {
    const cell = (index: number): 'fill' | 'tick' | 'empty' => {
        if (id === 'all') return 'fill';
        if (id === 'except') return index === 0 ? 'tick' : 'fill';
        return index < 2 ? 'tick' : 'empty';
    };
    return (
        <span class="k-set-home-vpn-cells" aria-hidden="true">
            {[0, 1, 2, 3].map((index) => (
                <span key={index} class={`k-set-home-vpn-cell is-${cell(index)}`}>
                    {cell(index) === 'tick' && <CellTick />}
                </span>
            ))}
        </span>
    );
}

/** «Режим VPN для DuoWave»: a window over the settings, with the three modes and the rows one ticks. */
function PickSheet({ vpn, problem, onClose }: { vpn: Vpn; problem: string | null; onClose: () => void }) {
    const locale = useLanguage();
    const { view } = vpn;
    const [query, setQuery] = useState('');
    const many = view.connections.length > 1;
    const rows = view.rows;
    const chosen = rows.filter((row) => isChosen(view, row));
    const listOff = view.pick === 'all';
    const needle = listOff ? '' : query.trim().toLocaleLowerCase(locale);
    const shown = rows.filter((row) => !needle || `${row.name} ${tr.egress.sections[row.section] ?? ''} ${row.hosts.join(' ')}`.toLocaleLowerCase(locale).includes(needle));
    const tick = (row: EgressRow) => {
        const on = isChosen(view, row);
        const route = on ? 'auto' : view.pick === 'except' ? 'direct' : 'server';
        void vpn.change(() => api.setEgressRow(row.id, { route }));
    };
    return (
        <Sheet title={tr.egress.pickTitle} onClose={onClose}>
            {problem && <Note tone="danger">{problem}</Note>}
            <div class="k-group" role="radiogroup" aria-label={tr.egress.pickTitle}>
                {PICKS.map((pick) => (
                    <ChoiceRow
                        key={pick.id}
                        checked={view.pick === pick.id}
                        disabled={!vpn.mayEdit || vpn.busy}
                        icon={<PickIcon id={pick.id} />}
                        title={pick.title()}
                        sub={pick.sub()}
                        onPick={() => view.pick !== pick.id && void vpn.change(() => api.setEgress({ pick: pick.id }))}
                    />
                ))}
            </div>
            <WinSection title={tr.egress.chosenHead(listOff ? 0 : chosen.length, rows.length)}>
                {listOff ? (
                    <p class="k-sub k-set-home-vpn-about">{tr.egress.pickAllNote}</p>
                ) : (
                    <SearchField value={query} onInput={setQuery} placeholder={tr.egress.rowsSearch} />
                )}
                {shown.length === 0 ? (
                    <p class="k-sub k-set-home-vpn-about" role="status">
                        {tr.egress.nothingFound}
                    </p>
                ) : (
                    <RowGroup label={tr.egress.pickTitle}>
                        {shown.map((row) => {
                            const on = !listOff && isChosen(view, row);
                            const goesVia = view.pick === 'only' && on;
                            const section = tr.egress.sections[row.section];
                            return (
                                <div key={row.id} class={`k-set-home-vpn-pick${listOff ? ' is-off' : ''}`}>
                                    <label class="k-row k-set-home-vpn-check">
                                        <span class="k-row-main">
                                            <span class="k-row-t">
                                                {row.name}
                                                {row.new && (
                                                    <>
                                                        {' '}
                                                        <Chip>{tr.egress.isNew}</Chip>
                                                    </>
                                                )}
                                            </span>
                                            {section && section !== row.name && <span class="k-row-s">{section}</span>}
                                        </span>
                                        <input
                                            type="checkbox"
                                            class="k-set-home-vpn-box"
                                            checked={on}
                                            disabled={listOff || !vpn.mayEdit || vpn.busy}
                                            onChange={() => tick(row)}
                                        />
                                    </label>
                                    {goesVia && many && (
                                        <div class="k-set-home-vpn-via">
                                            <Select
                                                value={row.route === 'server' ? 'server' : row.route}
                                                disabled={!vpn.mayEdit || vpn.busy}
                                                aria-label={row.name}
                                                onChange={(event) => void vpn.change(() => api.setEgressRow(row.id, { route: event.currentTarget.value }))}
                                            >
                                                <option value="server">{tr.egress.viaChosen}</option>
                                                {view.connections.map((connection) => (
                                                    <option key={connection.id} value={connection.id}>
                                                        {tr.egress.viaConnection(connectionLabel(connection, connection.id))}
                                                    </option>
                                                ))}
                                            </Select>
                                        </div>
                                    )}
                                </div>
                            );
                        })}
                    </RowGroup>
                )}
            </WinSection>
        </Sheet>
    );
}

/** «Страна дома»: the row with the country and «Сменить», which opens the list of countries in a window. */
function HomeCountry({ vpn, problem }: { vpn: Vpn; problem: string | null }) {
    const locale = useLanguage();
    const [picking, setPicking] = useState(false);
    const [query, setQuery] = useState('');
    const may = can('plugins.manage') && !!vpn.view.app;
    const all = useMemo(() => COUNTRIES.map((code) => ({ code, name: countryName(code, locale) })).sort((a, b) => a.name.localeCompare(b.name, locale)), [locale]);
    const needle = query.trim().toLocaleLowerCase(locale);
    const shown = needle ? all.filter((one) => one.name.toLocaleLowerCase(locale).includes(needle) || one.code.toLowerCase() === needle) : all;
    const home = vpn.view.home;
    const close = () => {
        setPicking(false);
        setQuery('');
    };
    const save = (code: string) =>
        vpn.change(async () => {
            await api.setPackageSettings(vpn.view.app ?? VPN_APP, { homeCountry: code });
            close();
        });
    return (
        <>
            <Section title={tr.egress.homeGroup} group>
                <Row
                    icon={<Flag code={home && home !== 'none' ? home : null} />}
                    title={home && home !== 'none' ? countryName(home, locale) : home === 'none' ? tr.egress.homeWontSay : tr.egress.homeNone}
                    sub={tr.egress.homeAbout}
                    end={may ? <Button onClick={() => setPicking(true)}>{tr.egress.homeChange}</Button> : undefined}
                />
            </Section>
            {picking && (
                <Sheet title={tr.egress.homeGroup} onClose={close}>
                    <SearchField value={query} onInput={setQuery} placeholder={tr.egress.homeSearch} autoFocus />
                    {problem && <Note tone="danger">{problem}</Note>}
                    {needle && shown.length === 0 ? (
                        <p class="k-sub k-set-home-vpn-about" role="status">
                            {tr.egress.homeNothing}
                        </p>
                    ) : (
                        <RowGroup label={tr.egress.homeGroup}>
                            {!needle && (
                                <Row
                                    compact
                                    icon={<Flag code={null} />}
                                    title={tr.egress.homeWontSay}
                                    end={home === 'none' ? <Picked /> : undefined}
                                    chevron={false}
                                    disabled={vpn.busy}
                                    onClick={() => void save('none')}
                                />
                            )}
                            {shown.map((one) => (
                                <Row
                                    key={one.code}
                                    compact
                                    icon={<Flag code={one.code} />}
                                    title={one.name}
                                    end={home === one.code ? <Picked /> : undefined}
                                    chevron={false}
                                    disabled={vpn.busy}
                                    onClick={() => void save(one.code)}
                                />
                            ))}
                        </RowGroup>
                    )}
                </Sheet>
            )}
        </>
    );
}

function CustomHosts({ vpn }: { vpn: Vpn }) {
    const [text, setText] = useState('');
    const { view } = vpn;
    const add = (): void => {
        const host = text.trim();
        if (!host) return;
        void vpn.change(() => api.setEgressCustom([...view.custom, host]));
        setText('');
    };
    return (
        <Section title={tr.egress.ownGroup}>
            <p class="k-sub k-set-home-vpn-about">{tr.egress.customAbout}</p>
            {vpn.mayEdit && (
                <div class="k-set-home-vpn-add">
                    <div class="k-set-home-vpn-grow">
                        <Field label={tr.egress.customLabel}>
                            {(id) => (
                                <Input
                                    id={id}
                                    value={text}
                                    placeholder={tr.egress.customPlaceholder}
                                    autocomplete="off"
                                    spellcheck={false}
                                    onInput={(event) => setText(event.currentTarget.value)}
                                    onKeyDown={(event) => event.key === 'Enter' && add()}
                                />
                            )}
                        </Field>
                    </div>
                    <Button disabled={!text.trim()} onClick={add}>
                        {tr.egress.customAdd}
                    </Button>
                </div>
            )}
            {view.custom.length === 0 ? (
                <p class="k-sub k-set-home-vpn-about">{tr.egress.customEmpty}</p>
            ) : (
                <RowGroup label={tr.egress.ownGroup}>
                    {view.custom.map((host) => (
                        <Row
                            key={host}
                            compact
                            title={host}
                            end={
                                vpn.mayEdit ? (
                                    <Button size="sm" aria-label={tr.egress.customRemoveOf(host)} onClick={() => void vpn.change(() => api.setEgressCustom(view.custom.filter((one) => one !== host)))}>
                                        {tr.egress.customRemove}
                                    </Button>
                                ) : undefined
                            }
                        />
                    ))}
                </RowGroup>
            )}
        </Section>
    );
}

const ON_DOWN: Array<{ id: EgressOnDownAll; label: () => string; about: () => string }> = [
    { id: 'safe', label: () => tr.egress.onDownSafe, about: () => tr.egress.onDownSafeAbout },
    { id: 'wait', label: () => tr.egress.onDownWait, about: () => tr.egress.onDownWaitAbout },
    { id: 'direct', label: () => tr.egress.onDownDirect, about: () => tr.egress.onDownDirectAbout },
];

function SettingsTab({ vpn, problem }: { vpn: Vpn; problem: string | null }) {
    const locale = useLanguage();
    const [picking, setPicking] = useState(false);
    const { view } = vpn;
    const home = view.home && view.home !== 'none' ? `${flagOf(view.home)} ${countryName(view.home, locale)}` : null;
    const chosen = view.rows.filter((row) => isChosen(view, row)).length;
    const pickName = view.pick === 'all' ? tr.egress.pickAll : view.pick === 'except' ? tr.egress.pickExcept : tr.egress.pickOnly;
    const onDown = ON_DOWN.find((one) => one.id === view.onDownAll) ?? ON_DOWN[0];
    return (
        <>
            <Section title={tr.egress.whoGroup} group>
                <Row
                    title={tr.egress.homeDirect}
                    sub={view.pick === 'only' ? tr.egress.homeDirectOnly : home ? tr.egress.homeDirectSub(home) : tr.egress.homeDirectNoCountry}
                    end={
                        <Toggle
                            checked={view.homeDirect}
                            label={tr.egress.homeDirect}
                            disabled={!vpn.mayEdit || vpn.busy || view.pick === 'only'}
                            onChange={(on) => void vpn.change(() => api.setEgress({ homeDirect: on }))}
                        />
                    }
                />
                <Row title={tr.egress.pickTitle} sub={pickName} value={view.pick !== 'all' ? tr.egress.chosenCount(chosen) : undefined} onClick={() => setPicking(true)} />
            </Section>
            <Section title={tr.egress.onDownGroup}>
                <div class="k-group" role="radiogroup" aria-label={tr.egress.onDownGroup}>
                    {ON_DOWN.map((one) => (
                        <ChoiceRow
                            key={one.id}
                            compact
                            checked={view.onDownAll === one.id}
                            disabled={!vpn.mayEdit || vpn.busy}
                            title={one.label()}
                            badge={one.id === 'safe' ? <Chip>{tr.egress.autoBadge}</Chip> : undefined}
                            onPick={() => view.onDownAll !== one.id && void vpn.change(() => api.setEgress({ onDownAll: one.id }))}
                        />
                    ))}
                </div>
                <Note tone={onDown.id === 'direct' ? 'warn' : undefined}>{onDown.about()}</Note>
            </Section>
            <HomeCountry vpn={vpn} problem={problem} />
            <CustomHosts vpn={vpn} />
            <p class="k-sub k-set-home-vpn-about">{tr.egress.always}</p>
            {picking && <PickSheet vpn={vpn} problem={problem} onClose={() => setPicking(false)} />}
        </>
    );
}

// ─── Подписки ────────────────────────────────────────────────────────────────────

/** «Новая подписка»: a window with the name, what to paste, and «Добавить». */
function AddSheet({ vpn, onClose }: { vpn: Vpn; onClose: () => void }) {
    const [name, setName] = useState('');
    const [source, setSource] = useState('');
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const save = async () => {
        setBusy(true);
        setError(null);
        try {
            await vpn.call('add', { name: name.trim(), source });
            onClose();
            vpn.reload();
        } catch (problem) {
            setError(errorText(problem));
        } finally {
            setBusy(false);
        }
    };
    return (
        <Sheet
            title={tr.egress.addTitle}
            onClose={onClose}
            dismissable={!busy}
            footer={
                <Button kind="dark" busy={busy} disabled={!source.trim()} onClick={() => void save()}>
                    {tr.egress.save}
                </Button>
            }
        >
            <Field label={tr.egress.name}>
                {(id) => (
                    <Input id={id} type="text" value={name} placeholder={tr.egress.namePlaceholder} maxLength={60} data-autofocus onInput={(event) => setName(event.currentTarget.value)} />
                )}
            </Field>
            <Field label={tr.egress.source}>
                {(id) => (
                    <TextArea
                        id={id}
                        class="k-set-home-vpn-mono"
                        rows={5}
                        value={source}
                        spellcheck={false}
                        autocomplete="off"
                        placeholder={tr.egress.sourcePlaceholder}
                        onInput={(event) => setSource(event.currentTarget.value)}
                    />
                )}
            </Field>
            <Note>
                <div class="k-set-home-vpn-note">
                    <p>{tr.egress.addWhat}</p>
                    <ul class="k-set-home-vpn-list">
                        <li>{tr.egress.addSub}</li>
                        <li>{tr.egress.addLinks}</li>
                        <li>{tr.egress.addWg}</li>
                    </ul>
                    <p class="k-sub">{tr.egress.addPrivate}</p>
                </div>
            </Note>
            {error && <Note tone="danger">{error}</Note>}
        </Sheet>
    );
}

/** A subscription's window: what it is, «Проверить», «Обновить подписку», its name, «Удалить подписку». */
function ConnectionSheet({ vpn, connection, onClose }: { vpn: Vpn; connection: VpnConnection; onClose: () => void }) {
    const locale = useLanguage();
    const [note, setNote] = useState<{ error: boolean; text: string } | null>(null);
    const [busy, setBusy] = useState<string | null>(null);
    const [newName, setNewName] = useState(connection.name);
    // The name just saved: the save bar does not come back while the next status still has the old one.
    const [saved, setSaved] = useState<string | null>(null);
    const run = async (what: string, work: () => Promise<void>) => {
        setBusy(what);
        setNote(null);
        try {
            await work();
        } catch (error) {
            setNote({ error: true, text: tr.egress.failed(errorText(error)) });
        } finally {
            setBusy(null);
            vpn.reload();
        }
    };
    const sub = connection.subscription;
    const facts = connectionFacts(connection, locale);
    const renamed = newName.trim();
    const dirty = newName !== connection.name && newName !== saved;
    const rename = () => {
        if (!renamed || renamed === connection.name || busy !== null) return;
        void run('rename', () =>
            vpn.call('rename', { connection: connection.id, name: renamed }).then(() => {
                setNewName(renamed);
                setSaved(renamed);
            }),
        );
    };
    const check = () =>
        void run('check', async () => {
            const answer = await vpn.call<{ pending?: boolean; country?: string; delayMs?: number }>('check', { connection: connection.id });
            if (answer?.pending) setNote({ error: false, text: tr.egress.checkPending });
            else if (answer?.country) setNote({ error: false, text: tr.egress.checked(`${flagOf(answer.country)} ${countryName(answer.country, locale)}`, answer.delayMs ?? 0) });
        });
    const remove = () =>
        void ask({ title: tr.egress.removeAsk(connection.name), text: tr.egress.removeText, ok: tr.egress.remove, danger: true }).then((yes) => {
            if (yes) void run('remove', () => vpn.call('remove', { connection: connection.id }).then(() => onClose()));
        });
    return (
        <Sheet
            title={connection.name || connection.id}
            icon={<Flag code={connection.country ?? null} large />}
            about={facts.meta}
            meta={<State tone={facts.tone}>{facts.state}</State>}
            onClose={onClose}
            footer={
                vpn.mayEdit && (dirty || busy === 'rename') ? (
                    <SaveBar
                        dirty={dirty}
                        busy={busy === 'rename'}
                        what={tr.egress.renameWhat}
                        canSave={!!renamed && renamed !== connection.name && busy === null}
                        onRevert={() => setNewName(connection.name)}
                        onSave={rename}
                    />
                ) : undefined
            }
        >
            {sub?.error && <Note tone="warn">{`${tr.egress.subHost(sub.host)}: ${sub.error}`}</Note>}
            {connection.skipped.length > 0 && (
                <Note tone="warn">
                    <div class="k-set-home-vpn-note">
                        <p>{tr.egress.skipped(connection.skipped.length)}</p>
                        <ul class="k-set-home-vpn-list">
                            {connection.skipped.slice(0, 5).map((one, at) => (
                                <li key={at}>{`${one.scheme}: ${one.reason}`}</li>
                            ))}
                        </ul>
                    </div>
                </Note>
            )}
            {note &&
                (note.error ? (
                    <Note tone="danger">{note.text}</Note>
                ) : (
                    <p class="k-sub" role="status">
                        {note.text}
                    </p>
                ))}
            {vpn.mayEdit && (
                <>
                    <CardActions>
                        <Button busy={busy === 'check'} disabled={busy !== null || connection.servers.length === 0} onClick={check}>
                            {tr.egress.check}
                        </Button>
                        {sub && (
                            <Button
                                busy={busy === 'refresh' || !!sub.reading}
                                disabled={busy !== null}
                                onClick={() => void run('refresh', () => vpn.call('refresh', { connection: connection.id }))}
                            >
                                {tr.egress.refresh}
                            </Button>
                        )}
                    </CardActions>
                    <Field label={tr.egress.name}>
                        {(id) => (
                            <Input
                                id={id}
                                type="text"
                                value={newName}
                                maxLength={60}
                                onInput={(event) => setNewName(event.currentTarget.value)}
                                onKeyDown={(event) => event.key === 'Enter' && rename()}
                            />
                        )}
                    </Field>
                    <WinSection title={tr.ui.danger} group>
                        <DangerRow disabled={busy !== null} onClick={remove}>
                            {tr.egress.removeTitle}
                        </DangerRow>
                    </WinSection>
                </>
            )}
        </Sheet>
    );
}

function SubsTab({ vpn }: { vpn: Vpn }) {
    const locale = useLanguage();
    const panel = usePanel();
    const [adding, setAdding] = useState(false);
    const [open, setOpen] = useState<string | null>(null);
    const connections = vpn.status?.connections ?? [];
    const full = connections.length >= (vpn.status?.max ?? 8);
    const opened = open ? connections.find((one) => one.id === open) : undefined;
    // A removed subscription's window goes with it.
    useEffect(() => {
        if (open && vpn.status && !opened) setOpen(null);
    }, [open, vpn.status, opened]);
    if (!vpn.view.app)
        return <ActionNote action={<Button onClick={() => panel.go('magicplace', 'store', VPN_APP)}>{tr.egress.openCatalog}</Button>}>{tr.egress.noApp}</ActionNote>;
    return (
        <>
            {vpn.statusProblem && <Note tone="danger">{vpn.statusProblem}</Note>}
            {connections.length > 0 && (
                <Section title={tr.egress.subscriptions} group>
                    {connections.map((connection) => {
                        const facts = connectionFacts(connection, locale);
                        return (
                            <Row
                                key={connection.id}
                                icon={<Flag code={connection.country ?? null} />}
                                title={connection.name || connection.id}
                                sub={facts.meta}
                                value={<State tone={facts.tone}>{facts.state}</State>}
                                onClick={() => setOpen(connection.id)}
                            />
                        );
                    })}
                </Section>
            )}
            {vpn.mayEdit && (
                <div>
                    <Button kind="dark" icon={<KPlus size={18} />} disabled={!vpn.status || full} onClick={() => setAdding(true)}>
                        {tr.egress.add}
                    </Button>
                </div>
            )}
            <Section title={tr.egress.aboutTitle}>
                <p class="k-sub k-set-home-vpn-about">{tr.egress.subsIntro}</p>
                <Chips label={tr.egress.protocols}>
                    {PROTOCOLS.map((name) => (
                        <Chip key={name} tone="outline">
                            {name}
                        </Chip>
                    ))}
                </Chips>
                <p class="k-sub k-set-home-vpn-about">{tr.egress.subscriptionsAbout}</p>
            </Section>
            {opened && <ConnectionSheet key={opened.id} vpn={vpn} connection={opened} onClose={() => setOpen(null)} />}
            {adding && <AddSheet vpn={vpn} onClose={() => setAdding(false)} />}
        </>
    );
}

// ─── Экран ───────────────────────────────────────────────────────────────────────

/**
 * «Выход в интернет»: the page «Настройки» → «Приватность» → «Выход в интернет» under its head, a section of the
 * former shell, and the place the «VPN» app and its widget lead to. It starts with its tabs.
 */
export function EgressScreen() {
    const { vpn, problem } = useVpn();
    const small = useNarrow();
    const [tab, setTab] = useState<Tab>(() => {
        const asked = new URLSearchParams(location.hash.split('?')[1] ?? '').get('tab');
        return asked === 'places' || asked === 'settings' || asked === 'subs' ? asked : 'home';
    });
    useEffect(() => {
        if (vpn?.view.rows.some((row) => row.new)) void api.egressSeen().catch(() => undefined);
        // Один раз за открытие: «новое» увидено.
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [!!vpn]);
    if (!vpn) return problem ? <Note tone="danger">{problem}</Note> : <SkeletonRows rows={3} label={tr.egress.loading} />;
    if (vpn.appOff) return <AppOff vpn={vpn} problem={problem} />;
    return (
        <div class="k-page">
            <Segments<Tab>
                fill={small}
                label={tr.egress.tabs}
                value={tab}
                onChange={setTab}
                items={[
                    { id: 'home', label: tr.egress.tabHome },
                    { id: 'places', label: tr.egress.tabPlaces },
                    { id: 'settings', label: tr.egress.tabSettings },
                    { id: 'subs', label: tr.egress.tabSubs },
                ]}
            />
            {problem && <Note tone="danger">{problem}</Note>}
            {tab === 'home' && <HomeTab vpn={vpn} go={setTab} />}
            {tab === 'places' && <PlacesTab vpn={vpn} go={setTab} />}
            {tab === 'settings' && <SettingsTab vpn={vpn} problem={problem} />}
            {tab === 'subs' && <SubsTab vpn={vpn} />}
        </div>
    );
}

/**
 * Приложение VPN выключено: одна карточка — «VPN выключен», подписки на месте, одна кнопка включает приложение. Без
 * вкладок: без программы ни места, ни подписки не поменять, а «Нет подписки» пугало, будто подписка пропала.
 */
function AppOff({ vpn, problem }: { vpn: Vpn; problem: string | null }) {
    const heading = useUid();
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const may = can('plugins.manage');
    const on = async (): Promise<void> => {
        if (!vpn.view.app) return;
        setBusy(true);
        setError(null);
        try {
            await api.enablePackage(vpn.view.app);
            vpn.reload();
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    return (
        <section class="k-set-home-vpn-hero" aria-labelledby={heading} aria-live="polite">
            <h2 class="k-set-home-vpn-state" id={heading}>
                {tr.egress.appOffTitle}
            </h2>
            <p class="k-set-home-vpn-hint">{tr.egress.appOffAbout}</p>
            {may ? (
                <Button kind="dark" busy={busy} onClick={() => void on()}>
                    {tr.egress.appOffTurnOn}
                </Button>
            ) : (
                <p class="k-set-home-vpn-hint">{tr.egress.appOffAdmin}</p>
            )}
            {(error ?? problem) && <Note tone="danger">{error ?? problem}</Note>}
        </section>
    );
}

/** Строка у колонки: «VPN: 🇳🇱 модели · 🇷🇺 Алиса» / «VPN не отвечает»; нет подключений — ничего. */
export function useEgressLine(): string | null {
    const [view, setView] = useState<EgressView | null>(null);
    useEffect(() => {
        if (!can('connectors.view')) return;
        let alive = true;
        const read = (): void => {
            api.egress().then(
                (answer) => alive && setView(answer),
                () => undefined,
            );
        };
        read();
        const timer = window.setInterval(read, 30_000);
        return () => {
            alive = false;
            window.clearInterval(timer);
        };
    }, []);
    if (!view || !view.anyReported || view.mode === 'off') return null;
    if (view.rows.some((row) => row.decision.kind === 'down')) return tr.egress.vpnDown;
    const parts: string[] = [];
    for (const connection of view.connections) {
        const through = view.rows.filter((row) => row.decision.kind === 'via' && row.decision.connection === connection.id);
        if (!through.length) continue;
        const brain = through.some((row) => row.section === 'brain');
        const alice = through.some((row) => row.section === 'alice');
        const what = [brain ? tr.egress.sections.brain : null, alice ? tr.egress.sections.alice : null].filter(Boolean).join(', ') || formatList(through.slice(0, 2).map((row) => row.name));
        parts.push(`${flagOf(connection.country)} ${what}`.trim());
    }
    return parts.length ? tr.egress.vpnLine(parts.join(' · ')) : null;
}
