// This computer's own windows the device windows open (docs/plans/one-interface-devices.md, stage D7; before: the
// Turbo's own page «Этот компьютер», docs/plans/home-and-helpers.md, block 1): what it gives a home linked by a key,
// its name for other homes, its connection key with a QR, keep-awake for the first steps, and its workshop shown in a
// frame of the home's window (`?own=workshop`: drafts are written on this computer). They talk to this computer's own
// gateway past the pass (`ownApi`), so they work while the hub is away.

import { useEffect, useMemo, useRef, useState } from 'preact/hooks';

import { ApiError, api, can, ownApi, problemOf } from '../api';
import type {
    Ability,
    ClientView,
    GatewayView,
    HelperKeyView,
    HelperPart } from '../api';
import { ABILITIES, ABILITY_ICONS, abilityTitle, connectionText, readHelpers, useHelperKeyTurn } from '../helpers';
import { tr } from '../i18n';
import { clock, since } from '../time';
import { ask } from '../ui/confirm';
import { TextField } from '../ui/fields';
import { encodeQr, qrPath } from '../ui/qr';
import { SaveBar, Sheet, SkeletonRows, WinRow, WinSection } from '../ui/sheet';
import { Switch } from '../ui/switch';
import { Command } from './connect';
import { WorkshopScreen } from './workshop';

/**
 * The page of this computer inside a frame of the home's window: its workshop (`?own=workshop`, docs/plans/desk.md,
 * stage 4). Drafts are written here and installed into the home. Its other pages moved into the window «Этот
 * компьютер» (docs/plans/one-interface-devices.md, stage D7).
 */
export function OwnPage({ page }: { page: string }) {
    // The frame melts into the page: a clear ground, no margins of a window.
    useEffect(() => {
        document.documentElement.classList.add('own-page');
        return () => document.documentElement.classList.remove('own-page');
    }, []);
    if (page !== 'workshop') return null;
    return (
        <div class="own-page-body">
            <WorkshopScreen />
        </div>
    );
}


/** «на связи» when one of its gateways is, else when it was last seen. */
function seenWords(client: ClientView): string | null {
    if (client.gateways.some((gateway) => gateway.online)) return tr.helpers.helpsOnline;
    const last = client.gateways.map((gateway) => gateway.lastSeen ?? '').sort().pop();
    return last ? tr.helpers.helpsSeen(since(last)) : null;
}

/** «Что давать «…»»: the seven abilities for one home connected over the link. */
export function ClientSheet({ client, onClose, onSaved }: { client: ClientView; onClose: () => void; onSaved: (clients: ClientView[]) => void }) {
    const [gives, setGives] = useState<Ability[]>(client.gives);
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const names = client.gateways.map((gateway) => gateway.name).join(', ') || client.name;
    const online = client.gateways.some((gateway) => gateway.online);
    const save = async (): Promise<void> => {
        setBusy(true);
        setError(null);
        try {
            onSaved((await ownApi.setClientGives(client.id, gives)).clients);
            onClose();
        } catch (e) {
            setError(problemOf(e));
            setBusy(false);
        }
    };
    // The switches wait for «Сохранить», as before: nothing changed — no bar, the window closes by ✕.
    const dirty = gives.length !== client.gives.length || !gives.every((id) => client.gives.includes(id));
    return (
        <Sheet
            title={tr.helpers.clientGivesTitle(names)}
            meta={
                <>
                    <span class={`pill ${online ? 'pill-own' : 'pill-off'}`}>{seenWords(client) ?? tr.helpers.helpStationAway}</span>
                    <span class="win-chip">{client.ownHome ? tr.helpers.clientOwnHome : tr.helpers.clientOtherHome}</span>
                </>
            }
            onClose={onClose}
            footer={
                dirty || busy ? (
                    <SaveBar
                        dirty={dirty}
                        busy={busy}
                        saveLabel={tr.helpers.save}
                        onRevert={() => (setGives(client.gives), setError(null))}
                        onSave={() => void save()}
                    />
                ) : undefined
            }
        >
            <p class="win-lead">{tr.helpers.clientGivesAbout}</p>
            <div class="win-group">
                {ABILITIES.map((id) => {
                    const Icon = ABILITY_ICONS[id];
                    return (
                        <label key={id} class="win-row">
                            <span class="win-row-ico">
                                <Icon size={16} />
                            </span>
                            <span class="win-row-main">
                                <span class="win-row-t">{abilityTitle(id)}</span>
                            </span>
                            <Switch on={gives.includes(id)} label={abilityTitle(id)} onChange={(on) => setGives(on ? [...gives, id] : gives.filter((entry) => entry !== id))} />
                        </label>
                    );
                })}
            </div>
            {error && (
                <p class="win-callout m-0 wrap-anywhere" role="alert">
                    {error}
                </p>
            )}
        </Sheet>
    );
}

/** «214 вопросов», «198 фраз», «31 ответ» — слова и числа по языку; и чем колонка обходится без компьютера. */
export const parts = (): Array<{ id: HelperPart; title: string; without: string }> => [
    { id: 'asr', title: tr.desk.partEar, without: tr.desk.withoutCloud },
    { id: 'tts', title: tr.desk.partVoice, without: tr.desk.withoutAlice },
    { id: 'llm', title: tr.desk.partModel, without: tr.desk.withoutAlice },
    // Бот Telegram этого компьютера для колонки, в обе стороны: «Передай маме, что…» и сообщения контактов. У колонки
    // своего бота нет. Один переключатель на оба направления; счёт — тоже за оба.
    { id: 'messages', title: tr.desk.partMessages, without: tr.desk.withoutNobody },
];

/**
 * «Не давать компьютеру спать» (макет Main): уснёт — колонка не замолчит (слышит облако, говорит Алиса), но «Свой»
 * вернётся, только когда помощник проснётся. Настройка приложения DuoWave: в браузере вне его её нет.
 */
export function KeepAwake() {
    const [state, setState] = useState<{ managed: boolean; keepAwake?: boolean } | null>(null);
    const [busy, setBusy] = useState(false);
    useEffect(() => {
        let alive = true;
        void api
            .desktopAwake()
            .then((fresh) => alive && setState(fresh))
            .catch(() => alive && setState({ managed: false }));
        return () => {
            alive = false;
        };
    }, []);
    if (!state?.managed) return null;
    return (
        <label class="w-toggle">
            <span class="flex-1 min-w-0 flex flex-col">
                <span class="w-strong">{tr.desk.keepAwake}</span>
                <span class="w-cap">{tr.desk.keepAwakeNote}</span>
            </span>
            <Switch
                on={state.keepAwake !== false}
                label={tr.desk.keepAwake}
                disabled={busy || !can('settings.edit')}
                onChange={(on) => {
                    setBusy(true);
                    void api
                        .setDesktopAwake(on)
                        .then(setState)
                        .catch(() => undefined)
                        .finally(() => setBusy(false));
                }}
            />
        </label>
    );
}

/**
 * A name for a helper or for this gateway: one field; changed — «Есть изменения · Отменить · Сохранить» below (nothing
 * changed — nothing sent, Enter closes); the gateway's words on a refusal. `loading` — the name is still being read: the
 * window is already open, a grey line in the field's place.
 */
export function NameSheet({
    title,
    name,
    placeholder,
    hint,
    loading = false,
    onSave,
    onClose,
}: {
    title: string;
    name: string;
    placeholder?: string;
    hint?: string;
    loading?: boolean;
    onSave: (name: string) => Promise<void>;
    onClose: () => void;
}) {
    /** What is typed; untouched (null) — the name as read, which may come after the window opened. */
    const [typed, setTyped] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const value = typed ?? name;
    const dirty = !loading && value.trim() !== name.trim();
    const save = async (): Promise<void> => {
        if (loading) return;
        if (value.trim() === name.trim()) return onClose();
        setBusy(true);
        setError(null);
        try {
            await onSave(value.trim());
            onClose();
        } catch (e) {
            setError(problemOf(e));
            setBusy(false);
        }
    };
    return (
        <Sheet
            title={title}
            onClose={onClose}
            footer={
                dirty || busy ? (
                    <SaveBar dirty={dirty} busy={busy} saveLabel={tr.helpers.save} onRevert={() => (setTyped(null), setError(null))} onSave={() => void save()} />
                ) : undefined
            }
        >
            {loading ? (
                <SkeletonRows rows={1} />
            ) : (
                <form
                    onSubmit={(e) => {
                        e.preventDefault();
                        void save();
                    }}
                >
                    <TextField label={tr.helpers.nameField} value={value} placeholder={placeholder} hint={hint} onInput={setTyped} />
                </form>
            )}
            {error && (
                <p class="win-callout m-0 wrap-anywhere" role="alert">
                    {error}
                </p>
            )}
        </Sheet>
    );
}

/**
 * This gateway's name, as helpers see it (`/api/v1/gateway/self`): the field holds a person's own name, the default is
 * its hint. Saved empty or as the default, the name is the default again — it then follows the station's model once
 * known and the reader's language, which a default kept as a person's name would not. The window opens at once and
 * shows the field once the name is read; not read (no right to it) — the name as shown, kept as given.
 */
export function GatewayNameSheet({ name, onClose }: { name: string; onClose: () => void }) {
    const [self, setSelf] = useState<GatewayView | null>();
    useEffect(() => {
        let alive = true;
        ownApi.gatewaySelf().then(
            (view) => alive && setSelf(view),
            () => alive && setSelf(null),
        );
        return () => {
            alive = false;
        };
    }, []);
    const fallback = self?.defaultName;
    return (
        <NameSheet
            title={tr.helpers.gatewayNameTitle}
            name={self ? (self.named ? self.name : '') : name}
            placeholder={fallback}
            hint={fallback && tr.helpers.gatewayNameDefault}
            loading={self === undefined}
            onSave={async (value) => {
                await ownApi.renameGateway(value && value !== fallback ? value : null);
                // The answer is not the list: read it afresh, not the read already on its way from before the change.
                await readHelpers(true);
            }}
            onClose={onClose}
        />
    );
}

/** The QR of the connection text: black on white in every theme (cameras need it), 208 px. */
function QrImage({ text }: { text: string }) {
    const code = useMemo(() => encodeQr(text), [text]);
    if (!code) return null;
    const side = code.size + 8;
    return (
        <div class="qr-card">
            <svg viewBox={`0 0 ${side} ${side}`} width={208} height={208} shape-rendering="crispEdges" role="img" aria-label={tr.helpers.keyQr}>
                <rect width={side} height={side} fill="#fff" />
                <path d={qrPath(code)} fill="#000" />
            </svg>
        </div>
    );
}

/** How long a key is taken once «Подключить шлюз» is opened (the gateway's ARMED_FOR). */
const ARMED_MS = 15 * 60_000;

/**
 * «Подключить шлюз»: the connection key as text and QR (only for an admin). Opening it lets the key in for 15 minutes;
 * it is read again only when the key changed — a gateway that connected leaves a new one, or someone changed it — never
 * on the panel's other news, which would keep the key let in for as long as the sheet stays open. A key no longer
 * taken — the gateway sends no `armedUntil` (the address saved after the 15 minutes), or that time came while the sheet
 * stayed open — is not shown: a gateway given it would be refused; «Показать новый ключ» reads it again, as opening the
 * sheet does, and gets a new key, taken for 15 minutes. Without an address (in Docker the gateway sees none) the key
 * is shown alone, and the address is typed on the gateway. Warnings first.
 */
export function KeySheet({ onClose }: { onClose: () => void }) {
    const turn = useHelperKeyTurn();
    const t = tr.helpers;
    const [view, setView] = useState<HelperKeyView | null>(null);
    const [failure, setFailure] = useState<string | null>(null);
    const [address, setAddress] = useState<string | null>(null);
    const [outside, setOutside] = useState<string | null>(null);
    /** What is being changed: «Адрес снаружи» or the key itself. */
    const [busy, setBusy] = useState<'outside' | 'rotate' | null>(null);
    const [error, setError] = useState<string | null>(null);
    /** «Показать новый ключ»: one more read. */
    const [again, setAgain] = useState(0);
    /** The 15 minutes of the key shown came while the sheet stayed open. */
    const [expired, setExpired] = useState(false);
    /** A fresh view; the address picked stays while listed, unless `prefer` names the one to show now. */
    const take = (fresh: HelperKeyView, prefer?: string): void => {
        setView(fresh);
        setFailure(null);
        setExpired(false);
        setAddress((current) => {
            const shown = prefer ?? current;
            return shown && fresh.addresses.includes(shown) ? shown : (fresh.addresses[0] ?? null);
        });
    };
    useEffect(() => {
        let alive = true;
        ownApi.helperKey()
            .then((fresh) => alive && take(fresh))
            .catch((e) => {
                if (!alive) return;
                const status = e instanceof ApiError ? e.status : 0;
                setFailure(status === 403 ? t.keyAdminOnly : status === 404 ? t.notHelper : problemOf(e));
            });
        return () => {
            alive = false;
        };
    }, [turn, again]);
    // The time the key stops being taken, by this device's clock: never later than 15 minutes from now (a clock behind
    // the gateway's), and 15 minutes when that time looks past already (a clock ahead) — the gateway said it is taken.
    useEffect(() => {
        if (!view?.armedUntil) return;
        const left = Date.parse(view.armedUntil) - Date.now();
        const timer = setTimeout(() => setExpired(true), left > 0 ? Math.min(left, ARMED_MS) : ARMED_MS);
        return () => clearTimeout(timer);
    }, [view]);
    // No address: the key alone, as the gateway's own payload is then.
    const text = !view ? '' : address ? connectionText(address, view.key) : view.key;
    /** `toOutside`: «Адрес снаружи» just saved is what the text and the QR carry now (a proxy's pairing needs it). */
    const change = async (what: 'outside' | 'rotate', job: () => Promise<HelperKeyView>, toOutside = false): Promise<void> => {
        setBusy(what);
        setError(null);
        try {
            const fresh = await job();
            take(fresh, toOutside ? fresh.outside : undefined);
            setOutside(null);
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(null);
        }
    };
    const rotate = async (): Promise<void> => {
        if (await ask({ title: t.keyRotateTitle, text: t.keyRotateText, ok: t.keyRotateOk, danger: true })) await change('rotate', () => ownApi.rotateHelperKey());
    };
    const typed = outside ?? view?.outside ?? '';
    /** «Адрес снаружи» typed and not saved: the bar below. */
    const dirty = !!view && typed.trim() !== (view.outside ?? '');
    /** The key shown is no longer taken: «Показать новый ключ» is the window's one action. */
    const stale = !!view && !view.problem && (expired || !view.armedUntil);
    const footer =
        dirty || busy === 'outside' ? (
            <SaveBar
                dirty={dirty}
                busy={busy === 'outside'}
                canSave={busy === null}
                saveLabel={t.keyOutsideSave}
                onRevert={() => setOutside(null)}
                onSave={() => void change('outside', () => ownApi.setHelperOutside(typed.trim() || null), true)}
            />
        ) : stale ? (
            <button class="btn btn-main" disabled={busy !== null} onClick={() => setAgain((n) => n + 1)}>
                {t.keyNew}
            </button>
        ) : undefined;
    return (
        <Sheet
            title={t.keySheetTitle}
            meta={
                view && !view.problem ? (
                    view.armedUntil && !expired ? (
                        <span class="pill pill-own">{t.keyArmedChip(clock(view.armedUntil))}</span>
                    ) : (
                        <span class="pill pill-off">{t.keyStaleChip}</span>
                    )
                ) : undefined
            }
            onClose={onClose}
            footer={footer}
        >
            <p class="win-lead">{t.keySheetAbout}</p>
            {failure ? (
                <p class="win-callout m-0" role="alert">
                    {failure}
                </p>
            ) : !view ? (
                <SkeletonRows rows={3} label={t.reading} />
            ) : (
                <>
                    {/* Warnings first. */}
                    <p class="win-callout m-0">{t.keyCare}</p>
                    {view.problem ? (
                        <p class="win-callout m-0 wrap-anywhere" role="alert">
                            {view.problem}
                        </p>
                    ) : (
                        <>
                            {stale ? (
                                <p class="win-callout m-0" role="status">
                                    {t.keyExpired}
                                </p>
                            ) : (
                                <>
                                    {!address && <p class="win-callout m-0">{t.keyNoAddress}</p>}
                                    {view.addresses.length > 1 && (
                                        <label class="flex flex-col gap-6">
                                            <span class="win-label">{t.keyAddressPick}</span>
                                            <select class="field" value={address ?? ''} onChange={(e) => setAddress((e.target as HTMLSelectElement).value)}>
                                                {view.addresses.map((entry) => (
                                                    <option key={entry} value={entry}>
                                                        {entry}
                                                    </option>
                                                ))}
                                            </select>
                                        </label>
                                    )}
                                    <QrImage text={text} />
                                    {/* The connect sheet's field: selected whole, copied by a button (plain http: selected). */}
                                    <Command text={text} label={t.keyText} />
                                    <div class="win-group">
                                        {address && (
                                            <WinRow title={t.keyAddress}>
                                                <span class="win-code">{address}</span>
                                            </WinRow>
                                        )}
                                        <WinRow title={t.keyKey}>
                                            <span class="win-code">{view.key}</span>
                                        </WinRow>
                                    </div>
                                </>
                            )}
                            <p class="win-note">{t.seenAs(view.name)}</p>
                            {view.port && <p class="win-note">{t.keyPort(view.port)}</p>}
                            <p class="win-note">{t.keyChanges}</p>
                        </>
                    )}
                    <label class="flex flex-col gap-6">
                        <span class="win-label">{t.keyOutside}</span>
                        <input class="field" value={typed} placeholder="https://helper.example.com" inputMode="url" autocomplete="off" spellcheck={false} onInput={(e) => setOutside((e.target as HTMLInputElement).value)} />
                        <span class="win-hint">{t.keyOutsideAbout}</span>
                    </label>
                    {error && (
                        <p class="win-callout m-0 wrap-anywhere" role="alert">
                            {error}
                        </p>
                    )}
                    <WinSection title={tr.ui.danger} group>
                        <WinRow title={t.keyRotate} sub={t.keyRotateText}>
                            <button class="btn btn-danger btn-sm" disabled={busy !== null} aria-busy={busy === 'rotate' || undefined} onClick={() => void rotate()}>
                                {busy === 'rotate' && <span class="spinner spinner-sm" aria-hidden="true" />}
                                {t.keyRotateOk}
                            </button>
                        </WinRow>
                    </WinSection>
                </>
            )}
        </Sheet>
    );
}

/** Фрейм страницы компьютера в пульте колонки: без рамки, высотой с окно, прокрутка — внутри; `sheet` — что открыть сразу. */
export function OwnFrame({ page, title, sheet }: { page: 'helper' | 'workshop' | 'computer' | 'homes' | 'voice' | 'hearing'; title: string; sheet?: string }) {
    // Окно внутри страницы компьютера («Свой голос», мастерская) — во весь пульт: пока оно открыто, фрейм растягивается
    // на всё окно, а не жмёт окно в свои рамки (проверка начисто 18.11, п. 35). Источник тот же — смотрим прямо в него.
    const frame = useRef<HTMLIFrameElement>(null);
    const [covering, setCovering] = useState(false);
    useEffect(() => {
        const node = frame.current;
        if (!node) return;
        let watch: MutationObserver | null = null;
        const attach = (): void => {
            watch?.disconnect();
            const body = node.contentDocument?.body;
            if (!body) return;
            let held = false;
            const check = (): void => {
                const open = !!body.querySelector(':scope > .sheet-backdrop');
                const inner = node.contentDocument?.documentElement;
                // На весь пульт — только затемнение и окно: сама страница внутри фрейма остаётся там, где была, своей
                // ширины (проверка начисто 18.11, п. 39: растягивалась вместе с фреймом, подписи разъезжались к краям).
                if (open && !held && inner) {
                    const place = node.getBoundingClientRect();
                    const scrolled = node.contentWindow?.scrollY ?? 0;
                    inner.style.setProperty('--own-left', `${place.left}px`);
                    inner.style.setProperty('--own-top', `${place.top}px`);
                    inner.style.setProperty('--own-w', `${place.width}px`);
                    inner.style.setProperty('--own-h', `${place.height}px`);
                    // Видна была только часть фрейма — внутри прокрутки окна раздела: так и остаётся.
                    let seen = { top: 0, left: 0, bottom: innerHeight, right: innerWidth };
                    for (let up = node.parentElement; up; up = up.parentElement) {
                        if (!/auto|scroll|hidden/.test(getComputedStyle(up).overflowY)) continue;
                        const box = up.getBoundingClientRect();
                        seen = {
                            top: Math.max(seen.top, box.top),
                            left: Math.max(seen.left, box.left),
                            bottom: Math.min(seen.bottom, box.bottom),
                            right: Math.min(seen.right, box.right),
                        };
                    }
                    const cut = (value: number): string => `${Math.max(0, Math.round(value))}px`;
                    inner.style.setProperty(
                        '--own-clip',
                        `inset(${cut(seen.top - place.top)} ${cut(place.right - seen.right)} ${cut(place.bottom - seen.bottom)} ${cut(seen.left - place.left)})`,
                    );
                    inner.classList.add('own-held');
                    const page = node.contentDocument?.querySelector('.own-page-body');
                    if (page) page.scrollTop = scrolled;
                    held = true;
                } else if (!open && held && inner) {
                    const page = node.contentDocument?.querySelector('.own-page-body');
                    const scrolled = page?.scrollTop ?? 0;
                    inner.classList.remove('own-held');
                    node.contentWindow?.scrollTo(0, scrolled);
                    held = false;
                }
                setCovering(open);
                // Окно раздела, в котором стоит фрейм, — свой слой (15): растянутый фрейм остался бы под доком и
                // строкой. Пока окно компьютера открыто, слой окна раздела — над ними.
                document.documentElement.classList.toggle('own-covering', open);
            };
            watch = new MutationObserver(check);
            watch.observe(body, { childList: true });
            check();
        };
        node.addEventListener('load', attach);
        attach();
        return () => {
            node.removeEventListener('load', attach);
            watch?.disconnect();
            document.documentElement.classList.remove('own-covering');
        };
    }, []);
    return (
        <iframe
            ref={frame}
            class={`own-frame${covering ? ' is-covering' : ''}`}
            src={`${location.pathname}?own=${page}${sheet ? `&sheet=${encodeURIComponent(sheet)}` : ''}`}
            title={title}
        />
    );
}
