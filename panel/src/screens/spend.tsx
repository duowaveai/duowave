// «Расход» (docs/plans/router-and-works.md, «Устройство: пульт», этап 6б; docs/plans/one-interface.md, stage 6): its own
// page under «Модель», `#/settings/model/spend`, laid out with the kit. The home's spend in one place: the talk, the
// workshop, the memory and the apps.
//
// On top: today, the week or the month, dollars and tokens side by side, how many deals ran at home (free), by a plan
// (what a key would have cost) and without a price. Below: by days, by seats, by models (a tap opens the model's price:
// write one by hand or return the snapshot's) and the deals themselves with their reason. All from stage 1's API:
// `/api/v1/router/stats` in one request by days, seats, providers, models and the way of paying, `/api/v1/router/deals`,
// `/api/v1/router/prices`. The gateway sums days in UTC and so they are shown. Dollars are an estimate (decision 12).
//
// The words of a deal (seat, reason, outcome, money) and the deal's row live here: the tab «Сделки» of a work
// (screens/work.tsx) and the journal of requests (screens/journal.tsx) take them.

import { useState } from 'preact/hooks';

import { DealSums, ModelDeal, ModelPrice, PriceNow, PriceWrite, RouterStats, api, problemOf } from '../api';
import { formatDate, formatNumber, tr } from '../i18n';
import { Back } from '../kit/frame';
import { KCheck, type KIcon } from '../kit/icons';
import { Button, ChipButton, Chips, Field, Input, Note, PageHead, Row, RowGroup, Section, Segments, SkeletonRows, Tile } from '../kit/parts';
import { More } from '../kit/more';
import { useUid } from '../kit/uid';
import { usePoll } from '../poll';
import { usePanel } from '../shell/context';
import { Sheet, WinRow, WinSection } from '../ui/sheet';
import { dollars, gatewayNow, placeWord, tokensShort } from './works';
import '../kit/areas/set-main.css';
// The one rule of the former look «Работы» still uses (`.sp-link`): it goes with that screen's rebuild.
import '../ui/spend.css';

// The board draws the spend's row with bars, and the kit has no such icon.
const KBars: KIcon = ({ size = 18, class: cls }) => (
    <svg aria-hidden="true" class={cls} width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">
        <path d="M5 20V10M12 20V4M19 20v-7" />
    </svg>
);

// ─── The words of a deal ─────────────────────────────────────────────────────────────────────────────────────────

export function seatWord(seat: string): string {
    switch (seat) {
        case 'fast':
            return tr.router.seatFast;
        case 'smart':
            return tr.router.seatSmart;
        case 'backup':
            return tr.router.seatBackup;
        case 'workshop':
            return tr.router.seatWorkshop;
        case 'memory':
            return tr.router.seatMemory;
        case 'app':
            return tr.router.seatApp;
        case 'background':
            return tr.router.seatBackground;
        case 'worker':
            return tr.router.seatWorker;
        case 'agent':
            return tr.router.seatAgent;
        case 'sense':
            return tr.router.seatSense;
        case 'touch':
            return tr.router.seatTouch;
        default:
            return seat;
    }
}

export function reasonWord(reason: string): string {
    switch (reason) {
        case 'seat':
            return tr.router.reasonSeat;
        case 'backup':
            return tr.router.reasonBackup;
        case 'sight':
            return tr.router.reasonSight;
        case 'rule:command':
            return tr.router.reasonCommand;
        case 'rule:hard':
            return tr.router.reasonHard;
        case 'rule:short':
            return tr.router.reasonShort;
        case 'budget:cheaper':
            return tr.router.reasonCheaper;
        default:
            // A rule of the router's table: `table:<rule>`.
            return reason.startsWith('table:') ? tr.router.reasonTable(reason.slice('table:'.length)) : reason;
    }
}

/** Seconds as people read them: «2», «3,5». */
function seconds(ms: number): string {
    return formatNumber(ms / 1000, { maximumFractionDigits: 1 });
}

/** How a deal ended, in words; a stopped one says after how long (the judge's time ran out: «через 2 с»). */
export function outcomeWord(outcome: string, ms?: number): string | null {
    switch (outcome) {
        case 'failed':
            return tr.router.outcomeFailed;
        case 'cut':
            return tr.router.outcomeCut;
        case 'stopped':
            return ms ? tr.router.outcomeStoppedAfter(seconds(ms)) : tr.router.outcomeStopped;
        case 'limit':
            return tr.router.outcomeLimit;
        case 'budget':
            return tr.router.outcomeBudget;
        default:
            return null;
    }
}

/** Money in words: at home «дома, бесплатно», by a plan «≈ $…, по подписке», no price «без цены». */
export interface Money {
    main: string;
    sub?: string;
    /** Plain dollars by a key: not a word. */
    plain?: boolean;
}

export function moneyOf(usdMicro: number | null | undefined, billing: string | undefined): Money {
    if (billing === 'local') return { main: tr.router.moneyHome, sub: tr.router.moneyFree };
    if (billing === 'plan') {
        return usdMicro === null || usdMicro === undefined ? { main: tr.router.moneyPlan } : { main: tr.router.moneyPlanUsd(dollars(usdMicro)), sub: tr.router.moneyPlan };
    }
    // An agent of a card pays from its own account: its dollars are its own estimate, without a price «цена неизвестна».
    if (billing === 'agent') {
        return usdMicro === null || usdMicro === undefined ? { main: tr.router.moneyAgentNone } : { main: dollars(usdMicro), sub: tr.router.priceFromAgent };
    }
    // The account at DuoWave pays: the dollars are what its cloud counted off the budget, at its own price.
    if (billing === 'duowave') {
        return usdMicro === null || usdMicro === undefined ? { main: tr.router.moneyBudget } : { main: dollars(usdMicro), sub: tr.router.moneyBudget };
    }
    if (usdMicro === null || usdMicro === undefined) return { main: tr.router.noPrice };
    return { main: dollars(usdMicro), plain: true };
}

/** Money of a sum: one way of paying — its words; mixed — the dollars and how many deals have no price. */
function moneyOfSums(sums: DealSums, billing: string | null): Money {
    if (billing === 'local') return moneyOf(0, 'local');
    const priced = sums.deals - sums.unpriced;
    const money = moneyOf(priced > 0 ? sums.usdMicro : null, billing ?? 'key');
    if (billing !== 'plan' && sums.unpriced > 0 && priced > 0) return { ...money, sub: tr.router.moneyUnpriced(sums.unpriced) };
    return money;
}

function MoneyCell({ money }: { money: Money }) {
    return (
        <span class={`k-set-main-money${money.plain ? '' : ' is-word'}`}>
            <span class="k-set-main-money-main">{money.main}</span>
            {money.sub && <span class="k-set-main-money-sub">{money.sub}</span>}
        </span>
    );
}

/**
 * The money of several deals in one line: all free — «бесплатно»; all by a plan — «≈ $… по подписке»; else dollars
 * marked «оценка».
 */
export function dealsMoney(deals: ModelDeal[]): string {
    const usd = deals.reduce((sum, deal) => sum + (deal.usdMicro ?? 0), 0);
    const priced = deals.every((deal) => deal.usdMicro !== null);
    if (usd === 0 && priced) return tr.router.moneyFree;
    if (deals.length > 0 && deals.every((deal) => deal.billing === 'plan')) return `${tr.router.moneyPlanUsd(dollars(usd))} ${tr.router.moneyPlan}`;
    return `${dollars(usd)} · ${tr.router.estimate}`;
}

const allTokens = (tokens: DealSums['tokens']): number => tokens.input + tokens.output + tokens.cacheRead + tokens.cacheWrite;

/** The gateway's time (ms) by the browser's clock: today «14:05», earlier «15 нояб., 14:05». */
function dealTime(ms: number, skew: number, withDay: boolean): string {
    const at = ms - skew;
    return withDay ? formatDate(at, { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' }) : formatDate(at, { hour: '2-digit', minute: '2-digit' });
}

/**
 * A deal as a row of the kit: the time in place of the icon, the model and its seat, the reason, where it thinks and the
 * tokens under them, the money on the right. Put it in a `RowGroup`.
 */
export function DealRow({ deal, skew, withDay = false, onWork }: { deal: ModelDeal; skew: number; withDay?: boolean; onWork?: (id: string) => void }) {
    const cache = deal.tokens.cacheRead + deal.tokens.cacheWrite;
    // At home the money on the right says it («дома, бесплатно»): the place is not repeated.
    const notes = [reasonWord(deal.reason), deal.billing === 'local' ? null : placeWord(deal.place), outcomeWord(deal.outcome, deal.ms)].filter(Boolean);
    return (
        <Row
            top
            icon={<span class={`k-set-main-time${withDay ? ' is-day' : ''}`}>{dealTime(deal.at, skew, withDay)}</span>}
            title={
                <>
                    <span title={deal.provider}>{deal.model}</span>
                    <span class="k-set-main-seat">{seatWord(deal.seat)}</span>
                </>
            }
            sub={
                <>
                    {notes.join(' · ')}
                    <br />
                    {tr.router.dealTokens(tokensShort(deal.tokens.input), tokensShort(deal.tokens.output), cache ? tokensShort(cache) : '')}
                    {deal.work && onWork && (
                        <>
                            {' · '}
                            <button type="button" class="k-set-main-link" onClick={() => onWork(deal.work as string)}>
                                {tr.router.dealOfWork(deal.work)}
                            </button>
                        </>
                    )}
                </>
            }
            value={<MoneyCell money={moneyOf(deal.usdMicro, deal.billing)} />}
        />
    );
}

// ─── Sums ────────────────────────────────────────────────────────────────────────────────────────────────────────

type Period = 'day' | 'week' | 'month';
const PERIOD_DAYS: Record<Period, number> = { day: 1, week: 7, month: 30 };
const DAY_MS = 86_400_000;
/** All the rows at once: days, seats and models are summed from them. */
const BY = ['day', 'seat', 'provider', 'model', 'billing'];
const DEALS_PAGE = 50;
const DEALS_MAX = 500;

/** A day in UTC, as the gateway sums days: «2026-11-15». */
function utcDay(ms: number): string {
    return new Date(ms).toISOString().slice(0, 10);
}

/** The first and the last day of a period by the gateway's clock. */
function daysOf(period: Period, now: number): { from: string; to: string } {
    return { from: utcDay(now - (PERIOD_DAYS[period] - 1) * DAY_MS), to: utcDay(now) };
}

function emptySums(): DealSums {
    return { deals: 0, tokens: { input: 0, output: 0, cacheRead: 0, cacheWrite: 0 }, rounds: 0, ms: 0, usdMicro: 0, unpriced: 0 };
}

function add(into: DealSums, row: DealSums): void {
    into.deals += row.deals;
    into.tokens.input += row.tokens.input;
    into.tokens.output += row.tokens.output;
    into.tokens.cacheRead += row.tokens.cacheRead;
    into.tokens.cacheWrite += row.tokens.cacheWrite;
    into.rounds += row.rounds;
    into.ms += row.ms;
    into.usdMicro += row.usdMicro;
    into.unpriced += row.unpriced;
}

interface Group {
    key: string;
    of: Record<string, string>;
    sums: DealSums;
    /** The way of paying, when all its rows share one; different — null. */
    billing: string | null;
}

/** Rows summed by a key; the dearer and the more often, the higher. */
function groupBy(rows: DealSums[], keyOf: (of: Record<string, string>) => string): Group[] {
    const groups = new Map<string, Group>();
    for (const row of rows) {
        const of = row.of ?? {};
        const key = keyOf(of);
        let group = groups.get(key);
        if (!group) {
            group = { key, of, sums: emptySums(), billing: of.billing ?? null };
            groups.set(key, group);
        } else if (group.billing !== of.billing) {
            group.billing = null;
        }
        add(group.sums, row);
    }
    return [...groups.values()].sort((a, b) => b.sums.usdMicro - a.sums.usdMicro || b.sums.deals - a.sums.deals);
}

/** How many deals ran at home, how many dollars went by a plan. */
function shares(rows: DealSums[]): { home: number; planUsd: number; plan: number } {
    let home = 0;
    let planUsd = 0;
    let plan = 0;
    for (const row of rows) {
        if (row.of?.billing === 'local') home += row.deals;
        if (row.of?.billing === 'plan') {
            planUsd += row.usdMicro;
            plan += row.deals;
        }
    }
    return { home, planUsd, plan };
}

/**
 * The page «Расход»: «‹ Модель» back, the title, the period, the sum, then by days, seats and models, and the deals.
 * `onBack` — where «‹» leads (the page of «Модель»); `back` — its name.
 */
export function SpendPage({ back, onBack }: { back?: string; onBack?: () => void } = {}) {
    const panel = usePanel();
    const skew = panel.feed.skew;
    const [period, setPeriod] = useState<Period>('day');
    const [stats, setStats] = useState<RouterStats | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const [seat, setSeat] = useState<string | null>(null);
    const [pricing, setPricing] = useState<{ provider: string; model: string; billing: string | null } | null>(null);
    const days = daysOf(period, gatewayNow(skew));

    usePoll({
        version: panel.version,
        every: 30_000,
        deps: [period],
        read: (signal) =>
            api
                .routerStats(BY, days.from, days.to, signal)
                .then((fresh) => {
                    if (signal.aborted) return;
                    setStats(fresh);
                    setProblem(null);
                })
                .catch((e) => !signal.aborted && setProblem(problemOf(e))),
    });

    const pick = (next: Period) => {
        if (next === period) return;
        setStats(null);
        setPeriod(next);
    };

    return (
        <div class="k-page">
            {onBack && back && (
                <div>
                    <Back label={back} onClick={onBack} />
                </div>
            )}
            <PageHead title={tr.router.spendTitle} lead={tr.router.spendRowSub} />
            <Totals period={period} onPeriod={pick} stats={stats} problem={problem} />
            {stats && stats.total.deals > 0 && (
                <>
                    {period !== 'day' && <Days rows={stats.rows} />}
                    <Seats rows={stats.rows} picked={seat} onPick={setSeat} />
                </>
            )}
            {/* Nothing in the period is said above already, it is not said twice. A seat picked above opens its deals. */}
            {!(stats && stats.total.deals === 0) && (
                <More id="spend" inside={tr.setPages.moreSpend} open={seat !== null}>
                    {stats && <Models rows={stats.rows} onPrice={(provider, model, billing) => setPricing({ provider, model, billing })} />}
                    <Deals from={days.from} withDay={period !== 'day'} seats={stats ? groupBy(stats.rows, (of) => of.seat ?? '').map((group) => group.key) : []} seat={seat} onSeat={setSeat} />
                </More>
            )}
            {pricing && <PriceSheet {...pricing} onClose={() => setPricing(null)} />}
        </div>
    );
}

const periods = (): Array<{ id: Period; label: string }> => [
    { id: 'day', label: tr.router.periodDay },
    { id: 'week', label: tr.router.periodWeek },
    { id: 'month', label: tr.router.periodMonth },
];

function Totals({ period, onPeriod, stats, problem }: { period: Period; onPeriod: (period: Period) => void; stats: RouterStats | null; problem: string | null }) {
    const total = stats?.total;
    const share = stats ? shares(stats.rows) : null;
    // All at home: «бесплатно», not «$0.00».
    const allHome = !!total && !!share && total.deals > 0 && share.home === total.deals;
    const lines =
        share && total
            ? [
                  share.home ? tr.router.spendHome(share.home) : '',
                  share.plan ? tr.router.spendPlan(tr.router.moneyPlanUsd(dollars(share.planUsd))) : '',
                  total.unpriced ? tr.router.spendUnpriced(total.unpriced) : '',
              ].filter(Boolean)
            : [];
    return (
        <Section label={tr.router.periodLabel}>
            <Segments<Period> label={tr.router.periodLabel} value={period} onChange={onPeriod} items={periods().map((entry) => ({ id: entry.id, label: entry.label }))} />
            {problem && <Note tone="danger">{problem}</Note>}
            {!total ? (
                !problem && <SkeletonRows rows={1} label={tr.router.reading} />
            ) : total.deals === 0 ? (
                <Note>{tr.router.spendNone}</Note>
            ) : (
                <div class="k-set-main-total">
                    <div class="k-set-main-sum">
                        <span class="k-set-main-usd">{allHome ? tr.router.moneyFree : dollars(total.usdMicro)}</span>
                        {!allHome && <span class="k-sub">{tr.router.estimate}</span>}
                    </div>
                    <span class="k-sub">
                        {tr.router.spendTokens(tokensShort(allTokens(total.tokens)))} · {tr.router.seatDeals(total.deals)}
                    </span>
                    {lines.length > 0 && (
                        <ul class="k-set-main-shares">
                            {lines.map((line) => (
                                <li key={line} class="k-small">
                                    {line}
                                </li>
                            ))}
                        </ul>
                    )}
                </div>
            )}
            <p class="k-small">{tr.router.spendAbout}</p>
        </Section>
    );
}

/** A day in UTC in words: «пн, 15 нояб.». */
function dayWord(day: string): string {
    return formatDate(Date.parse(`${day}T00:00:00Z`), { weekday: 'short', day: 'numeric', month: 'short', timeZone: 'UTC' });
}

/** By days: the bar is the day's dollars (or its tokens when there are no dollars at all), both written beside it. */
function Days({ rows }: { rows: DealSums[] }) {
    const days = groupBy(rows, (of) => of.day ?? '').sort((a, b) => b.key.localeCompare(a.key));
    const byUsd = days.some((day) => day.sums.usdMicro > 0);
    const measure = (sums: DealSums) => (byUsd ? sums.usdMicro : allTokens(sums.tokens));
    const most = Math.max(1, ...days.map((day) => measure(day.sums)));
    return (
        <Section title={tr.router.byDay} aside={tr.router.byDayEmpty}>
            <RowGroup>
                {days.map((day) => {
                    const money = moneyOfSums(day.sums, day.billing);
                    const tokens = tr.router.tokens(tokensShort(allTokens(day.sums.tokens)));
                    return (
                        <div key={day.key} class="k-set-main-day" title={`${dayWord(day.key)}: ${money.main} · ${tokens}`}>
                            <span>{dayWord(day.key)}</span>
                            <span class="k-set-main-bar" aria-hidden="true">
                                <span style={{ width: `${Math.max(2, (measure(day.sums) / most) * 100)}%` }} />
                            </span>
                            <MoneyCell money={{ main: money.main, sub: tokens, plain: money.plain }} />
                        </div>
                    );
                })}
            </RowGroup>
        </Section>
    );
}

/** By seats: how many deals, tokens and money each seat took; a tap keeps only its deals below. */
function Seats({ rows, picked, onPick }: { rows: DealSums[]; picked: string | null; onPick: (seat: string | null) => void }) {
    const seats = groupBy(rows, (of) => of.seat ?? '');
    return (
        <Section title={tr.router.bySeat} group>
            {seats.map((seat) => (
                <Row
                    key={seat.key}
                    compact
                    title={seatWord(seat.key)}
                    sub={`${tr.router.seatDeals(seat.sums.deals)} · ${tr.router.tokens(tokensShort(allTokens(seat.sums.tokens)))}`}
                    value={<MoneyCell money={moneyOfSums(seat.sums, seat.billing)} />}
                    end={
                        picked === seat.key ? (
                            <span class="k-set-main-mark" role="img" aria-label={tr.router.dealsSeatLabel}>
                                <KCheck size={14} />
                            </span>
                        ) : undefined
                    }
                    chevron={false}
                    onClick={() => onPick(picked === seat.key ? null : seat.key)}
                />
            ))}
        </Section>
    );
}

function billingWord(billing: string | null): string | null {
    if (billing === 'local') return tr.router.moneyHome;
    if (billing === 'plan') return tr.router.moneyPlan;
    if (billing === 'duowave') return tr.router.moneyBudget;
    return null;
}

/** By models: the provider, how it is paid, the tokens and the money; a tap opens the model's price. */
function Models({ rows, onPrice }: { rows: DealSums[]; onPrice: (provider: string, model: string, billing: string | null) => void }) {
    const models = groupBy(rows, (of) => `${of.provider ?? ''}\u0000${of.model ?? ''}`);
    return (
        <Section title={tr.router.byModel} aside={tr.router.byModelAbout}>
            <RowGroup>
                {models.map((model) => {
                    const provider = model.of.provider ?? '';
                    const name = model.of.model ?? '';
                    const meta = [provider, billingWord(model.billing), tr.router.tokens(tokensShort(allTokens(model.sums.tokens)))].filter(Boolean);
                    return (
                        <Row
                            key={model.key}
                            compact
                            title={name}
                            sub={meta.join(' · ')}
                            value={<MoneyCell money={moneyOfSums(model.sums, model.billing)} />}
                            label={`${tr.router.priceOpen(name)}. ${meta.join(', ')}`}
                            onClick={() => onPrice(provider, name, model.billing)}
                        />
                    );
                })}
            </RowGroup>
        </Section>
    );
}

/** The deals of the period, the newest first; one seat can be kept. */
function Deals({ from, withDay, seats, seat, onSeat }: { from: string; withDay: boolean; seats: string[]; seat: string | null; onSeat: (seat: string | null) => void }) {
    const panel = usePanel();
    const [deals, setDeals] = useState<ModelDeal[] | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const [limit, setLimit] = useState(DEALS_PAGE);
    usePoll({
        version: panel.version,
        every: 30_000,
        deps: [from, seat, limit],
        read: (signal) =>
            api
                .routerDeals({ from, seat: seat ?? undefined, limit }, signal)
                .then((answer) => {
                    if (signal.aborted) return;
                    setDeals(answer.deals);
                    setProblem(null);
                })
                .catch((e) => !signal.aborted && setProblem(problemOf(e))),
    });
    const choose = (next: string | null) => {
        setLimit(DEALS_PAGE);
        onSeat(next);
    };
    const full = !!deals && deals.length >= limit;
    return (
        <Section title={tr.router.dealsTitle} aside={full ? tr.router.dealsLast(deals.length) : undefined}>
            {seats.length > 1 && (
                <Chips label={tr.router.dealsSeatLabel}>
                    <ChipButton filter selected={seat === null} onClick={() => choose(null)}>
                        {tr.router.dealsAll}
                    </ChipButton>
                    {seats.map((entry) => (
                        <ChipButton key={entry} filter selected={seat === entry} onClick={() => choose(seat === entry ? null : entry)}>
                            {seatWord(entry)}
                        </ChipButton>
                    ))}
                </Chips>
            )}
            {problem && <Note tone="danger">{problem}</Note>}
            {!deals ? (
                !problem && <SkeletonRows rows={3} label={tr.router.reading} />
            ) : deals.length === 0 ? (
                <Note>{tr.router.spendNone}</Note>
            ) : (
                <RowGroup>
                    {deals.map((deal) => (
                        <DealRow key={deal.id} deal={deal} skew={panel.feed.skew} withDay={withDay} onWork={(id) => panel.go('works', id)} />
                    ))}
                </RowGroup>
            )}
            {full && limit < DEALS_MAX && (
                <div>
                    <Button onClick={() => setLimit(Math.min(DEALS_MAX, limit + DEALS_PAGE))}>{tr.router.dealsMore}</Button>
                </div>
            )}
        </Section>
    );
}

// ─── The price of a model ────────────────────────────────────────────────────────────────────────────────────────

/** Dollars for a million tokens: «$3», «$0.075». */
function perMillion(value: number | null | undefined): string {
    if (value === null || value === undefined) return '—';
    return `$${formatNumber(value, { maximumFractionDigits: 4 })}`;
}

function priceLine(price: ModelPrice): string {
    const line = tr.router.priceLine(perMillion(price.input), perMillion(price.output));
    if (price.cacheRead === undefined && price.cacheWrite === undefined) return line;
    return `${line} · ${tr.router.priceCache(perMillion(price.cacheRead ?? price.input), perMillion(price.cacheWrite ?? price.input))}`;
}

function sourceWord(from: string): string {
    switch (from) {
        case 'manual':
            return tr.router.priceFromManual;
        case 'provider':
            return tr.router.priceFromProvider;
        case 'snapshot':
            return tr.router.priceFromSnapshot;
        case 'local':
            return tr.router.priceFromLocal;
        case 'harness':
            return tr.router.priceFromHarness;
        case 'agent':
            return tr.router.priceFromAgent;
        case 'service':
            return tr.router.priceFromService;
        default:
            return from;
    }
}

const text = (value: number | null | undefined): string => (value === null || value === undefined ? '' : String(value));

/** A number from a field: «0,3» and «0.3»; empty — undefined, not a number — NaN. */
function read(value: string): number | undefined {
    const trimmed = value.trim().replace(',', '.');
    if (!trimmed) return undefined;
    const number = Number(trimmed);
    return Number.isFinite(number) && number >= 0 && number <= 100_000 ? number : Number.NaN;
}

/**
 * The price of a model: which one now and where from; write your own and the next deals count by it; a written one can
 * be removed and the provider's or the snapshot's comes back. A model at home has no price: nothing to pay for.
 */
function PriceSheet({ provider, model, billing, onClose }: { provider: string; model: string; billing: string | null; onClose: () => void }) {
    const [now, setNow] = useState<PriceNow | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const [notice, setNotice] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const [fields, setFields] = useState({ input: '', output: '', cacheRead: '', cacheWrite: '' });
    const home = billing === 'local';
    const formId = useUid();

    const fill = (fresh: PriceNow) => {
        setNow(fresh);
        const price = fresh.price;
        setFields({ input: text(price?.input), output: text(price?.output), cacheRead: text(price?.cacheRead), cacheWrite: text(price?.cacheWrite) });
    };

    usePoll({
        deps: [provider, model],
        on: !home,
        read: (signal) =>
            api
                .modelPrice(provider, model)
                .then((fresh) => !signal.aborted && fill(fresh))
                .catch((e) => !signal.aborted && setProblem(problemOf(e))),
    });

    const save = async (price: PriceWrite | null) => {
        setBusy(true);
        setProblem(null);
        setNotice(null);
        try {
            fill(await api.writePrice(provider, model, price));
            setNotice(price ? tr.router.priceSaved : tr.router.priceReturned);
        } catch (e) {
            setProblem(problemOf(e));
        } finally {
            setBusy(false);
        }
    };

    const submit = (event: Event) => {
        event.preventDefault();
        const input = read(fields.input);
        const output = read(fields.output);
        const cacheRead = read(fields.cacheRead);
        const cacheWrite = read(fields.cacheWrite);
        if (input === undefined || output === undefined || [input, output, cacheRead, cacheWrite].some((value) => Number.isNaN(value))) {
            setProblem(tr.router.priceNeedBoth);
            return;
        }
        void save({ input, output, ...(cacheRead === undefined ? {} : { cacheRead }), ...(cacheWrite === undefined ? {} : { cacheWrite }) });
    };

    const backLabel = !now?.unwritten ? tr.router.priceBackNone : now.unwritten.from === 'provider' ? tr.router.priceBackProvider : tr.router.priceBackSnapshot;
    const field = (name: keyof typeof fields, label: string, hint?: string) => (
        <Field label={label}>
            {(id) => (
                <Input
                    id={id}
                    inputMode="decimal"
                    autoComplete="off"
                    placeholder={hint ?? ''}
                    value={fields[name]}
                    disabled={busy}
                    onInput={(event) => {
                        const value = (event.target as HTMLInputElement).value;
                        setFields((all) => ({ ...all, [name]: value }));
                    }}
                />
            )}
        </Field>
    );

    // «Вписать цену» is the main one at the bottom (the form's button through form=); «Вернуть цену…» beside it when an
    // own price is written. The bar stands while the price is read too (its button dimmed): it comes, nothing moves.
    const footer = !home ? (
        <>
            <span class="k-win-grow" />
            {now?.written && (
                <Button disabled={busy} onClick={() => void save(null)}>
                    {backLabel}
                </Button>
            )}
            <Button kind="dark" type="submit" form={formId} busy={busy} disabled={!now}>
                {busy ? tr.router.priceSaving : tr.router.priceSave}
            </Button>
        </>
    ) : undefined;

    return (
        <Sheet title={model} about={home ? provider : tr.router.priceAbout(provider)} onClose={onClose} footer={footer}>
            {home ? (
                <Note>{tr.router.priceHome}</Note>
            ) : !now ? (
                problem ? <Note tone="danger">{problem}</Note> : <SkeletonRows rows={2} label={tr.router.priceReading} />
            ) : (
                <form id={formId} class="k-page" onSubmit={submit}>
                    <WinSection title={tr.router.priceNow} group>
                        {now.price ? (
                            <WinRow title={priceLine(now.price)} sub={sourceWord(now.price.from)} />
                        ) : (
                            <WinRow title={tr.router.priceNone} />
                        )}
                        {(now.plan || billing === 'plan') && <WinRow title={tr.router.pricePlan} />}
                        {billing === 'duowave' && <WinRow title={tr.router.priceBudget} />}
                    </WinSection>
                    <div class="k-set-main-fields">
                        {field('input', tr.router.priceInput)}
                        {field('output', tr.router.priceOutput)}
                        {field('cacheRead', tr.router.priceCacheRead, tr.router.priceCacheEmpty)}
                        {field('cacheWrite', tr.router.priceCacheWrite, tr.router.priceCacheEmpty)}
                    </div>
                    <p class="k-small">{tr.router.priceNext}</p>
                    {/* What comes without the written price: before the button, not after it. */}
                    {now.written && <p class="k-small">{now.unwritten ? tr.router.priceBackWill(priceLine(now.unwritten)) : tr.router.priceBackWillNone}</p>}
                    {problem && <Note tone="danger">{problem}</Note>}
                    {notice && <Note>{notice}</Note>}
                </form>
            )}
        </Sheet>
    );
}

// ─── The row on «Модель» ─────────────────────────────────────────────────────────────────────────────────────────

/** «Расход» on «Мышление»: what went today, the last week as small bars, and the page of the spend behind it. */
export function SpendRow({ onOpen }: { onOpen: () => void }) {
    const panel = usePanel();
    const [week, setWeek] = useState<{ stats: RouterStats; days: string[] } | null>(null);
    usePoll({
        version: panel.version,
        every: 60_000,
        read: (signal) => {
            const now = gatewayNow(panel.feed.skew);
            const days = Array.from({ length: 7 }, (_, at) => utcDay(now - (6 - at) * 86_400_000));
            return api
                .routerStats(['day', 'billing'], days[0], days[6], signal)
                .then((stats) => !signal.aborted && setWeek({ stats, days }))
                .catch(() => undefined);
        },
    });
    const byDay = new Map((week ? groupBy(week.stats.rows, (of) => of.day ?? '') : []).map((day) => [day.key, day]));
    const today = week ? byDay.get(week.days[6]) : undefined;
    // All at home — «дома», all by a plan — «≈ $…»; else dollars.
    const sub =
        week === null
            ? tr.router.spendRowSub
            : !today || today.sums.deals === 0
              ? tr.router.spendTodayNone
              : tr.router.spendToday(moneyOfSums(today.sums, today.billing).main, tr.router.tokens(tokensShort(allTokens(today.sums.tokens))));
    const byUsd = [...byDay.values()].some((day) => day.sums.usdMicro > 0);
    const measure = (day: string): number => {
        const sums = byDay.get(day)?.sums;
        return !sums ? 0 : byUsd ? sums.usdMicro : allTokens(sums.tokens);
    };
    const most = Math.max(1, ...(week?.days ?? []).map(measure));
    return (
        <Section label={tr.router.spendTitle} group>
            <Row
                icon={
                    <Tile>
                        <KBars size={16} />
                    </Tile>
                }
                title={tr.router.spendTitle}
                sub={sub}
                end={
                    week && byDay.size > 0 ? (
                        <span class="k-spend-week" aria-hidden="true">
                            {week.days.map((day) => (
                                <span key={day} style={{ height: `${Math.max(8, (measure(day) / most) * 100)}%` }} />
                            ))}
                        </span>
                    ) : undefined
                }
                onClick={onOpen}
            />
        </Section>
    );
}
