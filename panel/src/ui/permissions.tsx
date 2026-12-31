// «Разрешения» (docs/plans/permissions.md): что система этого компьютера должна разрешить приложению DuoWave. Строки
// с кнопкой у каждой, галочки ставятся сами (список читается раз в секунду, пока строки на экране, и при возврате в
// окно). Нарисованное окно macOS показывает заранее, что сейчас появится и где нажать (как у AI Dictation).
// Используется в шаге первых шагов «Разрешения», в шаге «Где» (если что-то не пустило поиск), в «Настройках» →
// «Доступ» и на странице окна-подсказки рядом с «Системными настройками».

import type { ComponentChildren } from 'preact';
import { useEffect, useRef, useState } from 'preact/hooks';

import { type PermissionItem, type PermissionRow, type PermissionsView, api, problemOf } from '../api';
import { macKeyboard } from '../device-word';
import { tr } from '../i18n';
import appIcon from './guide-app-icon.png';
import './permissions.css';

/** Строке ещё нужно разрешение: система отказала или ещё не спрашивала. `unknown` не мешает никому. */
export const needs = (row: PermissionRow): boolean => row.state === 'denied' || row.state === 'notAsked';

/** Сколько после «Разрешить» строка ждёт ответа в окне macOS, прежде чем предложить настройки. */
const WAIT_MS = 20_000;

/** When each item was asked since the panel opened, for every list: a window closed and opened again does not ask anew. */
const askedAt: Partial<Record<PermissionItem, number>> = {};

/**
 * A page that begins with the system's question itself, as connecting a device in the home network does: a Mac's alone,
 * the others have no such question. Its row waits for the answer only when the question is new: a Mac does not ask twice.
 */
export async function askAtOnce(item: PermissionItem): Promise<void> {
    if (!macKeyboard()) return;
    try {
        const { items } = await api.permissions();
        if (items.some((row) => row.item === item && row.state === 'notAsked')) askedAt[item] = Date.now();
        await api.askPermission(item);
    } catch {
        // Not the app, or not this computer: there is nothing to ask.
    }
}

export interface Permissions {
    view: PermissionsView | null;
    /** Список не прочитался (старый шлюз, нет сети). */
    failed: boolean;
    /** Когда нажали «Разрешить» у строки: пока ждём ответа в окне macOS. */
    asked: Partial<Record<PermissionItem, number>>;
    busy: PermissionItem | null;
    problem: string | null;
    act: (row: PermissionRow, how?: 'ask' | 'open') => Promise<void>;
    reread: () => void;
}

/**
 * Разрешения этого компьютера; `active` — читать раз в секунду, но не раньше прошлого ответа: на Windows он идёт секунды.
 * Окно снова впереди — человек мог вернуться из настроек системы: читаем заново, мимо того, что шлюз помнит.
 */
export function usePermissions(active = true): Permissions {
    const [view, setView] = useState<PermissionsView | null>(null);
    const [failed, setFailed] = useState(false);
    const [busy, setBusy] = useState<PermissionItem | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const [round, setRound] = useState(0);
    useEffect(() => {
        if (!active) return;
        let alive = true;
        let reading = false;
        let again = false;
        const read = (fresh = false): void => {
            if (reading) {
                again ||= fresh;
                return;
            }
            reading = true;
            void api
                .permissions(fresh)
                .then((next) => {
                    if (!alive) return;
                    setView(next);
                    setFailed(false);
                })
                .catch(() => alive && setFailed(true))
                .finally(() => {
                    reading = false;
                    if (!alive || !again) return;
                    again = false;
                    read(true);
                });
        };
        read();
        const timer = window.setInterval(() => read(), 1000);
        const onFocus = () => read(true);
        window.addEventListener('focus', onFocus);
        return () => {
            alive = false;
            window.clearInterval(timer);
            window.removeEventListener('focus', onFocus);
        };
    }, [active, round]);
    const act = async (row: PermissionRow, how?: 'ask' | 'open') => {
        const action = how ?? row.action;
        if (!action) return;
        setBusy(row.item);
        setProblem(null);
        try {
            if (action === 'ask') {
                askedAt[row.item] = Date.now();
                setView(await api.askPermission(row.item));
            } else if (action === 'open') {
                setView(await api.openPermission(row.item, view?.os === 'mac'));
            } else if (view?.os === 'linux') {
                setView(await api.allowPermission(row.item));
            } else {
                await api.allowWindowsFirewall();
                setRound((now) => now + 1);
            }
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(null);
        }
    };
    return { view, failed, asked: askedAt, busy, problem, act, reread: () => setRound((now) => now + 1) };
}

/** Строки, которые можно показать с кнопками: приложение есть и пульт открыт на этом компьютере. */
export const actionable = (view: PermissionsView | null): boolean => !!view?.app && !!view.here;

// ─── Значки ────────────────────────────────────────────────────

const ICONS: Record<PermissionItem, preact.ComponentChildren> = {
    localNetwork: (
        <>
            <circle cx="12" cy="12" r="2" />
            <path d="M7.8 7.8a6 6 0 0 0 0 8.4M16.2 7.8a6 6 0 0 1 0 8.4M4.9 4.9a10 10 0 0 0 0 14.2M19.1 4.9a10 10 0 0 1 0 14.2" />
        </>
    ),
    microphone: (
        <>
            <rect x="9" y="3" width="6" height="11" rx="3" />
            <path d="M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21" />
        </>
    ),
    firewall: <path d="M12 3l7.5 3v5.5c0 4.5-3.2 8.2-7.5 9.5-4.3-1.3-7.5-5-7.5-9.5V6z" />,
    notifications: <path d="M6 16V11a6 6 0 0 1 12 0v5l1.5 2h-15zM10 20.5a2.2 2.2 0 0 0 4 0" />,
    accessibility: (
        <>
            <circle cx="12" cy="4.5" r="1.8" />
            <path d="M5 8.5l7 1.5 7-1.5M12 10v4.5M12 14.5l-3 6M12 14.5l3 6" />
        </>
    ),
    screenRecording: (
        <>
            <rect x="3" y="4.5" width="18" height="12" rx="2" />
            <circle cx="12" cy="10.5" r="2.5" />
            <path d="M8 20h8" />
        </>
    ),
    networkProfile: (
        <>
            <circle cx="12" cy="12" r="9" />
            <path d="M3 12h18M12 3c2.6 2.7 2.6 15.3 0 18M12 3c-2.6 2.7-2.6 15.3 0 18" />
        </>
    ),
};

function Icon({ item }: { item: PermissionItem }) {
    return (
        <svg class="perm-ico" viewBox="0 0 24 24" aria-hidden="true">
            {ICONS[item]}
        </svg>
    );
}

// ─── Строки ────────────────────────────────────────────────────

function title(row: PermissionRow): string {
    const t = tr.permissions;
    switch (row.item) {
        case 'localNetwork':
            return t.localNetwork;
        case 'microphone':
            return t.microphone;
        case 'firewall':
            return t.firewall;
        case 'networkProfile':
            return t.networkProfile;
        case 'notifications':
            return t.notifications;
        case 'accessibility':
            return t.accessibility;
        case 'screenRecording':
            return t.screenRecording;
    }
}

function why(row: PermissionRow, os: PermissionsView['os']): string {
    const t = tr.permissions;
    switch (row.item) {
        case 'localNetwork':
            return t.localNetworkWhy;
        case 'microphone':
            return os === 'windows' && row.state === 'denied' ? t.microphoneWhyWindows : t.microphoneWhy;
        case 'firewall':
            return os === 'linux' ? t.firewallWhyLinux : t.firewallWhy;
        case 'networkProfile':
            return t.networkProfileWhy((row.networks ?? []).join('», «'));
        case 'notifications':
            return t.notificationsWhy;
        case 'accessibility':
            return t.accessibilityWhy;
        case 'screenRecording':
            return t.screenRecordingWhy;
    }
}

/** Что сделать в системе, когда кнопка открыла настройки: Windows — по шагам, Mac — если окна не было (`asked`). */
function steps(row: PermissionRow, os: PermissionsView['os'], asked: boolean): string | null {
    const t = tr.permissions;
    if (row.state === 'granted') return null;
    if (os === 'windows') {
        if (row.item === 'microphone') return t.stepsMicrophoneWindows;
        if (row.item === 'networkProfile') return t.stepsNetworkWindows;
        if (row.item === 'firewall') return t.stepsFirewall;
        return null;
    }
    if (os === 'linux' && row.item === 'firewall') return t.stepsFirewallLinux;
    if (os === 'mac' && (row.state === 'denied' || asked)) {
        return row.item === 'screenRecording' ? `${t.noWindowMac} ${tr.touch.permissionHint}` : t.noWindowMac;
    }
    return null;
}

function label(action: PermissionRow['action']): string {
    const t = tr.permissions;
    return action === 'ask' ? t.ask : action === 'allowFirewall' ? t.allowFirewall : t.open;
}

/** Buttons by place: the onboarding draws with the kit (decision 31), the settings with the panel's own buttons. */
const BUTTONS = {
    onb: { main: 'k-btn k-btn-sm k-btn-accent', light: 'k-btn k-btn-sm', quiet: 'k-btn k-btn-sm k-btn-ghost' },
    panel: { main: 'btn btn-main btn-sm', light: 'btn btn-plain btn-sm', quiet: 'btn btn-plain btn-sm' },
};

/**
 * Строки разрешений. `items` — какие показать и в каком порядке (по умолчанию все); `order` — по очереди: кнопка
 * следующей строки появляется, когда у предыдущей есть ответ (шаг «Разрешения» на Mac). `look` — где стоят строки.
 * `pictures`: each row shows a drawing of the system's own window and where to press instead of its icon, the button
 * under the text (the onboarding's «Доступы», decision 33); `missing` draws only what is not allowed yet and keeps an
 * allowed row small. `why`: a row's own line in place of the usual one.
 *
 * A Mac's question comes once: a row that was asked and is still not allowed offers the settings, not the question again.
 */
export function PermissionRows({
    perms,
    items,
    order = false,
    look = 'panel',
    pictures = false,
    why: whyOwn,
}: {
    perms: Permissions;
    items?: PermissionItem[];
    order?: boolean;
    look?: 'onb' | 'panel';
    pictures?: boolean | 'missing';
    why?: Partial<Record<PermissionItem, string>>;
}) {
    const t = tr.permissions;
    const buttons = BUTTONS[look];
    const view = perms.view;
    if (!view) return null;
    const rows = items
        ? items.map((item) => view.items.find((row) => row.item === item)).filter((row): row is PermissionRow => !!row)
        : view.items;
    const can = actionable(view);
    let blocked = false;
    return (
        <div class="perm-rows">
            {rows.map((row) => {
                const given = row.state === 'granted';
                const asked = given ? undefined : perms.asked[row.item];
                // A «no» is known at once, except the home network's: it reads as closed until the person answers.
                const refused = row.state === 'denied' && row.item !== 'localNetwork';
                const waiting = !!asked && !refused && Date.now() - asked < WAIT_MS;
                const action = asked && view.os === 'mac' ? 'open' : row.action;
                const drawn = pictures === 'missing' ? needs(row) : pictures;
                const turn = !blocked;
                if (order && needs(row) && !waiting) blocked = true;
                const hint = can ? steps(row, view.os, !!asked) : null;
                const side =
                    given ? (
                        <span class="perm-ok">
                            <svg viewBox="0 0 24 24" aria-hidden="true">
                                <path d="M5 12.5l4.5 4.5L19 7.5" />
                            </svg>
                            {t.granted}
                        </span>
                    ) : waiting ? (
                        <span class="perm-wait" role="status">
                            <span class="perm-spin" aria-hidden="true" />
                            {t.waiting}
                        </span>
                    ) : can && action && turn ? (
                        <button
                            type="button"
                            class={`${action === 'ask' ? buttons.main : buttons.light} perm-btn`}
                            disabled={perms.busy !== null}
                            aria-busy={perms.busy === row.item || undefined}
                            onClick={() => void perms.act(row, action === 'open' ? 'open' : undefined)}
                        >
                            {label(action)}
                        </button>
                    ) : null;
                // Ждём ответа, а окна, может быть, не было: настройки — здесь же, тише кнопки.
                const again = can && waiting && view.os === 'mac' && (
                    <button type="button" class={`${buttons.quiet} perm-link`} onClick={() => void perms.act(row, 'open')}>
                        {t.open}
                    </button>
                );
                return (
                    <div key={row.item} class={`perm-row${given ? ' is-ok' : ''}${drawn ? ' has-pic k-card' : ''}`}>
                        {drawn ? (
                            <PermissionPicture item={row.item} os={view.os} action={waiting ? 'ask' : action} done={given} />
                        ) : (
                            <span class="perm-icon">
                                <Icon item={row.item} />
                            </span>
                        )}
                        <span class="perm-text">
                            <b>{title(row)}</b>
                            <span class="perm-why">{whyOwn?.[row.item] ?? why(row, view.os)}</span>
                            {hint && <span class="perm-hint">{hint}</span>}
                            {drawn ? (
                                (side || again) && (
                                    <span class="perm-act">
                                        {side}
                                        {again}
                                    </span>
                                )
                            ) : (
                                again
                            )}
                        </span>
                        {!drawn && <span class="perm-side">{side}</span>}
                    </div>
                );
            })}
            {!can && view.app && <p class="small perm-note">{t.notHere}</p>}
            {perms.problem && (
                <p class="small perm-note" role="alert">
                    {perms.problem}
                </p>
            )}
        </div>
    );
}

/**
 * Следит за строками и зовёт `onGranted`, когда одна из нужных стала разрешённой (шаг «Где»: поиск колонки
 * повторяется сам; шаг «Разрешения»: всё разрешено — дальше).
 */
export function useGranted(perms: Permissions, items: PermissionItem[], onGranted: (item: PermissionItem) => void): void {
    const before = useRef<Partial<Record<PermissionItem, boolean>>>({});
    useEffect(() => {
        for (const row of perms.view?.items ?? []) {
            if (!items.includes(row.item)) continue;
            const was = before.current[row.item];
            const now = row.state === 'granted';
            if (was === false && now) onGranted(row.item);
            before.current[row.item] = now;
        }
    }, [perms.view]);
}

// ─── One permission where it is needed ─────────────────────────

/**
 * What a page or a window needs allowed, asked right there with the drawing of what to press (owner, 29.12: it was only
 * in the first steps). `onGranted` lets the page read its own state again at once.
 */
export function PermissionAsk({
    items,
    why: whyOwn,
    pictures = true,
    onGranted,
}: {
    items: PermissionItem[];
    why?: Partial<Record<PermissionItem, string>>;
    pictures?: boolean | 'missing';
    onGranted?: () => void;
}) {
    const perms = usePermissions();
    useGranted(perms, items, () => onGranted?.());
    return <PermissionRows perms={perms} items={items} look="onb" pictures={pictures} why={whyOwn} />;
}

/**
 * The window's own recorder got no microphone. In the app that is the system's «no»: its row with the drawing, which
 * stays, small, once it is allowed. Anywhere else, and for any other reason, the window's own line (`children`).
 */
export function MicProblem({ children }: { children: ComponentChildren }) {
    const perms = usePermissions();
    const refused = useRef(false);
    if (actionable(perms.view) && perms.view?.items.some((row) => row.item === 'microphone' && needs(row))) refused.current = true;
    if (refused.current) return <PermissionRows perms={perms} items={['microphone']} look="onb" pictures="missing" />;
    if (!perms.view && !perms.failed) return null;
    return <>{children}</>;
}

// ─── Нарисованное окно macOS ───────────────────────────────────

/** Ладонь в углу значка: так macOS помечает вопрос о конфиденциальности. */
function HandBadge() {
    return (
        <span class="perm-alert-badge">
            <svg viewBox="0 0 16 16" aria-hidden="true">
                <rect x="4.1" y="3.2" width="1.9" height="7" rx=".95" />
                <rect x="6.3" y="1.8" width="1.9" height="8" rx=".95" />
                <rect x="8.5" y="2.4" width="1.9" height="7.6" rx=".95" />
                <rect x="10.7" y="4" width="1.8" height="6.4" rx=".9" />
                <rect x="4.1" y="7.4" width="8.4" height="6.6" rx="3.2" />
                <rect x="1.9" y="8.4" width="1.8" height="4.6" rx=".9" transform="rotate(-32 2.8 10.7)" />
            </svg>
        </span>
    );
}

/** Значок программы в окне macOS: локальная сеть — синий с глобусом, микрофон — серый с микрофоном. */
function PromptIcon({ item }: { item: 'localNetwork' | 'microphone' }) {
    return (
        <span class={`perm-alert-icon is-${item}`}>
            <svg viewBox="0 0 48 48" aria-hidden="true">
                {item === 'localNetwork' ? (
                    <>
                        <circle cx="24" cy="24" r="14" />
                        <ellipse cx="24" cy="24" rx="6.5" ry="14" />
                        <path d="M10 24h28M12.4 16.5h23.2M12.4 31.5h23.2M24 10v28" />
                    </>
                ) : (
                    <>
                        <rect x="18.5" y="8" width="11" height="21" rx="5.5" />
                        <path d="M13.5 22.5a10.5 10.5 0 0 0 21 0M24 33v7M18 40h12" />
                    </>
                )}
            </svg>
            <HandBadge />
        </span>
    );
}

/**
 * Окно macOS, которое сейчас появится, с курсором на «Разрешить» (как у AI Dictation). Нарисовано по настоящим окнам
 * macOS 26 (снимки владельца 27.11): светлое и тёмное, как система; значок, ладонь, кнопки-капсулы, рамка фокуса на
 * «Не разрешать», у микрофона — «?». Рисунок, не снимок: язык пульта.
 */
export function SystemPrompt({ item }: { item: 'localNetwork' | 'microphone' }) {
    const t = tr.permissions;
    return (
        <figure class="perm-picture">
            <div class="perm-alert" aria-hidden="true">
                {item === 'microphone' && <span class="perm-alert-help">?</span>}
                <PromptIcon item={item} />
                <b>{item === 'localNetwork' ? t.promptLocalNetwork : t.promptMicrophone}</b>
                <span class="perm-alert-body">{item === 'localNetwork' ? t.promptLocalNetworkBody : t.promptMicrophoneBody}</span>
                <span class="perm-alert-buttons">
                    <i class="is-focus">{t.promptDeny}</i>
                    <i class="is-allow">
                        {t.promptAllow}
                        <svg class="perm-cursor" viewBox="0 0 24 24">
                            <path d="M5 3l14 8.5-6.2 1.3 3.7 6.9-2.6 1.3-3.7-6.9L5 18.5z" />
                        </svg>
                    </i>
                </span>
            </div>
            <figcaption class="small">{t.pictureCaption}</figcaption>
        </figure>
    );
}

// ─── Small drawings of the system's windows (the onboarding's «Доступы», decision 33) ──────────────────────

/** Which line of the System Settings sidebar is lit: «Уведомления» stands high, «Конфиденциальность» lower. */
const SIDE_LIT: Partial<Record<PermissionItem, number>> = { notifications: 1 };

/** A row of the list in the drawing: an app's icon, its name as a line, a switch that is off. */
function OtherRow({ y }: { y: number }) {
    return (
        <g>
            <rect class="pp-row" x="52" y={y} width="100" height="18" rx="5" />
            <rect class="pp-app" x="57" y={y + 4} width="10" height="10" rx="2.5" />
            <rect class="pp-line" x="72" y={y + 7.5} width="34" height="3.5" rx="1.75" />
            <rect class="pp-sw-off" x="132" y={y + 5} width="15" height="8" rx="4" />
            <circle class="pp-knob" cx="136" cy={y + 9} r="3" />
        </g>
    );
}

/** The mouse pointer, its tip at 0,0. */
function Pointer({ x, y }: { x: number; y: number }) {
    return (
        <g transform={`translate(${x} ${y})`}>
            <path class="pp-cursor" d="M0 0l9.5 5.8-4.2.9 2.5 4.7-1.8.9-2.5-4.7L0 10.4z" />
        </g>
    );
}

/**
 * A small schematic drawing of the window the system shows for an item, and where to press. A Mac asking for the
 * microphone shows its own alert: the pointer goes to «Разрешить». On Linux it is the system's password window (the
 * firewall's allowance). Every other case is the settings' list (System Settings on a Mac, «Параметры» on Windows) with DuoWave's own row, whose switch the pointer turns on in a loop. Done:
 * the switch stays on. Colours are the panel's own: it is a picture of where to press, not a copy of the system.
 */
export function PermissionPicture({
    item,
    os,
    action,
    done = false,
}: {
    item: PermissionItem;
    os: PermissionsView['os'];
    action?: PermissionRow['action'];
    done?: boolean;
}) {
    const mac = os !== 'windows';
    const live = done ? '' : ' is-live';
    if (mac && action === 'ask' && (item === 'microphone' || item === 'localNetwork')) {
        return (
            <svg class={`perm-pic is-prompt${done ? ' is-done' : live}`} viewBox="0 0 160 100" aria-hidden="true">
                <rect class="pp-desk" x=".5" y=".5" width="159" height="99" rx="10" />
                <rect class="pp-alert" x="28" y="8" width="104" height="84" rx="14" />
                <rect class={`pp-prompt-icon is-${item}`} x="40" y="17" width="20" height="20" rx="5" />
                <g class="pp-prompt-glyph" transform="translate(43 20) scale(.58)">
                    {ICONS[item]}
                </g>
                <rect class="pp-badge" x="54" y="30" width="10" height="10" rx="3" />
                <rect class="pp-head" x="40" y="45" width="78" height="4.5" rx="2.25" />
                <rect class="pp-head" x="40" y="53" width="58" height="4.5" rx="2.25" />
                <rect class="pp-line" x="40" y="62" width="70" height="3" rx="1.5" />
                <rect class="pp-btn" x="38" y="72" width="40" height="12" rx="6" />
                <rect class="pp-allow" x="82" y="72" width="40" height="12" rx="6" />
                {!done && (
                    <g class="pp-move">
                        <Pointer x={108} y={79} />
                    </g>
                )}
            </svg>
        );
    }
    if (os === 'linux') {
        // Linux has no list of switches: one password window of the system (polkit) lets DuoWave in, the pointer on
        // its confirm button.
        return (
            <svg class={`perm-pic is-prompt${done ? ' is-done' : live}`} viewBox="0 0 160 100" aria-hidden="true">
                <rect class="pp-desk" x=".5" y=".5" width="159" height="99" rx="10" />
                <rect class="pp-alert" x="24" y="10" width="112" height="80" rx="10" />
                <g class="pp-glyph" transform="translate(36 19) scale(.58)">
                    <rect x="5" y="11" width="14" height="10" rx="2.5" />
                    <path d="M8 11V8a4 4 0 0 1 8 0v3" />
                </g>
                <rect class="pp-head" x="54" y="21" width="66" height="4.5" rx="2.25" />
                <rect class="pp-line" x="54" y="30" width="52" height="3" rx="1.5" />
                <rect class="pp-row" x="36" y="44" width="88" height="14" rx="4" />
                {[0, 1, 2, 3, 4, 5].map((index) => (
                    <circle key={index} class="pp-head" cx={44 + index * 7} cy="51" r="1.8" />
                ))}
                <rect class="pp-btn" x="44" y="68" width="38" height="12" rx="6" />
                <rect class="pp-allow" x="86" y="68" width="38" height="12" rx="6" />
                {!done && (
                    <g class="pp-move">
                        <Pointer x={110} y={75} />
                    </g>
                )}
            </svg>
        );
    }
    const lit = SIDE_LIT[item] ?? 3;
    return (
        <svg class={`perm-pic is-list${mac ? '' : ' is-windows'}${done ? ' is-done' : live}`} viewBox="0 0 160 100" aria-hidden="true">
            <rect class="pp-win" x=".5" y=".5" width="159" height="99" rx={mac ? 10 : 6} />
            {mac ? (
                <>
                    <path class="pp-side" d="M10.5 .5H44v99H10.5a10 10 0 0 1-10-10v-79a10 10 0 0 1 10-10z" />
                    <circle class="pp-tl is-r" cx="9" cy="9" r="2.6" />
                    <circle class="pp-tl is-y" cx="16" cy="9" r="2.6" />
                    <circle class="pp-tl is-g" cx="23" cy="9" r="2.6" />
                </>
            ) : (
                <path class="pp-winbar" d="M124 8.5h6M137 6h5v5h-5zM149 6l5 5M154 6l-5 5" />
            )}
            {[0, 1, 2, 3, 4, 5].map((index) => {
                const y = 22 + index * 11;
                return index === lit ? (
                    <g key={index}>
                        <rect class={mac ? 'pp-sel' : 'pp-sel-win'} x={mac ? 4 : 3} y={y - 3.5} width={mac ? 36 : 38} height="10.5" rx={mac ? 4 : 3} />
                        {!mac && <rect class="pp-sel-bar" x="4" y={y - 1.5} width="2" height="6.5" rx="1" />}
                        <rect class={mac ? 'pp-sel-line' : 'pp-line'} x="9" y={y} width="24" height="3.5" rx="1.75" />
                    </g>
                ) : (
                    <rect key={index} class="pp-line" x="9" y={y} width={[26, 20, 24, 22, 18, 25][index]} height="3.5" rx="1.75" />
                );
            })}
            <g class="pp-glyph" transform="translate(52 7) scale(.58)">
                {ICONS[item]}
            </g>
            <rect class="pp-head" x="70" y="11.5" width="46" height="5" rx="2.5" />
            <OtherRow y={28} />
            <rect class="pp-row pp-target" x="52" y="50" width="100" height="18" rx="5" />
            <image href={appIcon} x="57" y="54" width="10" height="10" />
            <text class="pp-name" x="71" y="61.6">
                DuoWave
            </text>
            <rect class="pp-sw" x="132" y="55" width="15" height="8" rx="4" />
            <circle class="pp-knob pp-knob-move" cx="136" cy="59" r="3" />
            <OtherRow y={72} />
            {!done && (
                <g class="pp-move">
                    <Pointer x={141} y={60} />
                </g>
            )}
        </svg>
    );
}
