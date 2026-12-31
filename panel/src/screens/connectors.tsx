// The windows of «Подключения» (docs/plans/one-interface.md, stage 7; boards `PcWindow`, `PcWindowBack`, `PcAsk`): a
// service set up here (Home Assistant, Telegram, LiveKit, SIP, the weather), an agent connected by address and key, an
// AI tool (Claude Code and the agents of catalog cards), a system of works (bb, T3 Code). One anatomy for all: the head
// with the mark, the name and the state, sections of rows, a key row with «Заменить», fields with the dark ring,
// «Опасное» with the red row, and the save bar «Есть несохранённое · Отменить · Сохранить». Switches and choices act at
// once; only text waits for the button. An agent, an AI tool and a system of works have what is wrong first, then «Что
// поручать …?», and the rest in «Дополнительно» (docs/plans/settings-simple.md). The list that opens them is
// screens/set/connections.tsx.

import type { ComponentChildren } from 'preact';
import { useEffect, useRef, useState } from 'preact/hooks';

import {
    AgentDay,
    AgentFreedom,
    AgentLinkView,
    AlwaysShown,
    AssignMode,
    SessionPluginView,
    ConnectorSettings,
    ConnectorState,
    ContactView,
    HarnessView,
    McpCardIcon,
    OutboxLine,
    ProviderView,
    RouterBudgets,
    TelegramStranger,
    WorkSystemView,
    WorkSystemsSetup,
    api,
    can,
    problemOf,
} from '../api';
import { BRANDS, type BrandId } from '../brand-icons';
import { noteTalkChange } from '../chat/state';
import { tr } from '../i18n';
import { formatDate } from '../i18n/format';
import { KClose, KPlus } from '../kit/icons';
import { More } from '../kit/more';
import { Button, Chip, DangerRow, Field, IconButton, Input, Note, Row, State, Tile, Toggle, type Tone } from '../kit/parts';
import { timeAgo } from '../time';
import { APP_EMOJI } from '../app-icons';
import { useUid } from '../kit/uid';
import { BrandMark } from '../ui/brand';
import { Emoji } from '../ui/builtin-logos';
import { ask } from '../ui/confirm';
import { type ContactDraft, contactsInput } from '../ui/fields';
import { SaveBar, Sheet, type SheetMenuItem, SkeletonRows, WinSection } from '../ui/sheet';
import { saveLabel } from '../via';
import { onComputer } from '../voice-input';
import { byMode } from '../words';
import { usePanel } from '../shell/context';
import { AccountApps } from './account-apps';
import { DevState, DevStateButton } from './device-parts';
import { NewsSheet } from './news';
import '../kit/areas/set-agent.css';

// ─── Marks and states ─────────────────────────────────────────

/** A connector's brand, when the panel has its mark. Yandex has none. */
const CONNECTOR_BRANDS: Record<string, BrandId> = {
    'home-assistant': 'homeassistant',
    telegram: 'telegram',
    livekit: 'livekit',
    sip: 'asterisk',
    news: 'rss',
    'piper-registry': 'huggingface',
    'claude-code': 'claude',
    // Агенты для кода из каталога: id пакета (README каталога).
    'p-b0b62ae09a9c': 'junie',
    'p-084018193fe5': 'codex',
    'p-032c4039185a': 'opencode',
};

export const brandOf = (id: string, brand?: string): string | undefined => brand ?? CONNECTOR_BRANDS[id.replace(/^package\./, '')];

/**
 * A connection's mark: its brand, else the mark its card brings (`cardIcon`, a catalog card's), else the colour icon
 * of what it is (`icon`: the weather, an agent; scripts/app-icons.mjs), else the first letter of its name (as the
 * boards draw it).
 */
export function ConnectionMark({ brand, title, large, icon, cardIcon }: { brand?: string | null; title: string; large?: boolean; icon?: string; cardIcon?: McpCardIcon }) {
    if (brand && brand in BRANDS) return <BrandMark id={brand as BrandId} size={large ? 22 : 16} />;
    if (cardIcon?.path) return <CardMark icon={cardIcon} size={large ? 22 : 16} />;
    const emoji = icon && Object.hasOwn(APP_EMOJI, icon) ? APP_EMOJI[icon] : undefined;
    if (emoji) return <Emoji icon={emoji} size={large ? 24 : 18} />;
    return <span class={`k-set-agent-mark${large ? ' is-lg' : ''}`}>{(title.trim()[0] ?? '·').toUpperCase()}</span>;
}

/** The mark in a round 32-point tile: the icon of a row. */
export function ConnectionTile({ brand, title, icon, cardIcon }: { brand?: string | null; title: string; icon?: string; cardIcon?: McpCardIcon }) {
    return (
        <Tile round>
            <ConnectionMark brand={brand} icon={icon} cardIcon={cardIcon} title={title} />
        </Tile>
    );
}

/** A colour of a card's mark as the hub checked it, `#rrggbb`; anything else is the text's colour. */
const markColour = (colour?: string): string => (colour && /^#[0-9a-f]{6}$/i.test(colour) ? colour : 'currentColor');

/**
 * A card's own mark (docs/plans/connections.md, decision 8): its path data alone, drawn as BrandMark draws a brand, never
 * markup from the card. The colour of each theme is in set-agent.css (`.k-set-agent-card-mark`): a theme change needs
 * no new drawing.
 */
function CardMark({ icon, size }: { icon: McpCardIcon; size: number }) {
    return (
        <svg
            class="k-set-agent-card-mark"
            aria-hidden="true"
            width={size}
            height={size}
            viewBox={icon.viewBox ?? '0 0 24 24'}
            fill="currentColor"
            style={{ '--k-card-dark': markColour(icon.dark), '--k-card-light': markColour(icon.light) }}
        >
            <path d={icon.path} fill-rule={icon.fillRule} />
        </svg>
    );
}

/** A connector's state in words with its tone. */
export function connectorState(state: ConnectorState): { tone: Tone; word: string } {
    const t = tr.connectors;
    switch (state) {
        case 'ready':
            return { tone: 'ok', word: t.stateReady };
        case 'configured':
            return { tone: 'ok', word: t.stateConfigured };
        case 'off':
            return { tone: 'off', word: t.stateOff };
        case 'error':
            return { tone: 'danger', word: t.stateError };
        case 'soon':
            return { tone: 'off', word: t.stateSoon };
        default:
            return { tone: 'off', word: t.stateUnset };
    }
}

/**
 * Connectors that need the speaker: the session with Yandex and the calls to the speaker. Without a speaker (mode
 * «Микрофон», docs/plans/mic-mode.md) they are not in the list.
 */
export const WITH_STATION = new Set(['yandex', 'livekit', 'sip']);

/** What to say of a connector without a speaker: the gateway describes it for the speaker. */
export function aboutWithoutStation(id: string): string | undefined {
    return onComputer() && id === 'telegram' ? tr.connectors.withoutStationTelegram : undefined;
}

// ─── Small parts of the windows ───────────────────────────────

export interface RadioOption {
    value: string;
    title: ComponentChildren;
    sub?: ComponentChildren;
    disabled?: boolean;
}

/** One choice of a few as rows with a round mark: applied at once (board `PcWindowBack`). */
export function RadioRows({
    legend,
    value,
    options,
    onChange,
    disabled,
    after,
}: {
    legend: ComponentChildren;
    value: string;
    options: RadioOption[];
    onChange: (value: string) => void;
    disabled?: boolean;
    /** A last row of the same group: «Добавить чат». */
    after?: ComponentChildren;
}) {
    const name = useUid();
    return (
        <fieldset class="k-set-agent-radios">
            <legend>{legend}</legend>
            <div class="k-group">
                {options.map((option) => {
                    const off = disabled || option.disabled;
                    return (
                        <label key={option.value} class="k-set-agent-radio" aria-disabled={off || undefined}>
                            <input type="radio" name={name} value={option.value} checked={option.value === value} disabled={off} onChange={() => onChange(option.value)} />
                            <span class="k-row-main">
                                <span class="k-row-t">{option.title}</span>
                                {option.sub && <span class="k-row-s">{option.sub}</span>}
                            </span>
                        </label>
                    );
                })}
                {after}
            </div>
        </fieldset>
    );
}

/** Text to copy: a command, the lines for an agent's settings. Without the clipboard (no HTTPS) it is selected. */
export function CopyBlock({ text, label, rows = 3 }: { text: string; label: string; rows?: number }) {
    const [copied, setCopied] = useState(false);
    const field = useRef<HTMLTextAreaElement>(null);
    // Another text is not copied yet.
    useEffect(() => setCopied(false), [text]);
    const copy = async () => {
        try {
            await navigator.clipboard.writeText(text);
            setCopied(true);
        } catch {
            field.current?.select();
        }
    };
    return (
        <div class="k-set-agent-copy">
            <textarea ref={field} class="k-textarea" readOnly rows={rows} value={text} aria-label={label} onFocus={(event) => event.currentTarget.select()} />
            <Button size="sm" onClick={() => void copy()}>
                {copied ? tr.connect.copied : tr.connect.copy}
            </Button>
        </div>
    );
}

/** How many lines commands take in a copy block of a window: long ones wrap. */
export const linesOf = (commands: string[]): number => commands.reduce((sum, line) => sum + Math.max(1, Math.ceil(line.length / 60)), 0);

/** A problem in words, read out when it comes. */
export function Problem({ text }: { text: string | null }) {
    if (!text) return null;
    return (
        <Note tone="danger">
            <span role="alert">{text}</span>
        </Note>
    );
}

/**
 * A key: «Ключ сохранён» with «Заменить» (board `PcWindow`), its new value in a field under it. A key not set yet is
 * a field at once. «Убрать» takes the key away when the window is saved.
 */
export function KeySection({
    label,
    hint,
    mask,
    value,
    removing = false,
    onInput,
    onRemove,
}: {
    label: string;
    hint?: ComponentChildren;
    mask?: { set: boolean; hint?: string };
    value: string;
    removing?: boolean;
    onInput: (value: string) => void;
    /** Without it the key cannot be taken away here, only replaced. */
    onRemove?: (removing: boolean) => void;
}) {
    const t = tr.connectors;
    const [replacing, setReplacing] = useState(false);
    const box = useRef<HTMLDivElement>(null);
    // A new key saved (or the key taken away): the row says so again, without the field.
    useEffect(() => setReplacing(false), [mask?.set, mask?.hint]);
    // The field comes after «Заменить»: the cursor goes into it.
    useEffect(() => {
        if (replacing) box.current?.querySelector('input')?.focus();
    }, [replacing]);
    const set = !!mask?.set;
    const input = (id: string) => (
        <Input
            id={id}
            type="password"
            autocomplete="off"
            spellcheck={false}
            placeholder={t.pasteHere}
            value={value}
            onInput={(event) => onInput(event.currentTarget.value)}
        />
    );
    if (!set)
        return (
            <Field label={label} note={hint}>
                {input}
            </Field>
        );
    return (
        <WinSection title={label}>
            <div class="k-group">
                {removing ? (
                    <Row title={t.keyRemoving} sub={t.keyRemovingSub} end={<Button onClick={() => onRemove?.(false)}>{t.keyKeep}</Button>} />
                ) : (
                    <Row
                        title={replacing ? t.keyNew : t.keySaved}
                        sub={replacing ? t.keyNewSub : t.keySavedSub(mask?.hint ?? '')}
                        end={
                            replacing ? (
                                <Button
                                    onClick={() => {
                                        setReplacing(false);
                                        onInput('');
                                    }}
                                >
                                    {t.keyNewCancel}
                                </Button>
                            ) : (
                                <span class="k-set-agent-key-tools">
                                    {onRemove && (
                                        <Button kind="ghost" onClick={() => onRemove(true)}>
                                            {t.keyRemove}
                                        </Button>
                                    )}
                                    <Button onClick={() => setReplacing(true)}>{t.keyReplace}</Button>
                                </span>
                            )
                        }
                    />
                )}
            </div>
            {replacing && !removing && (
                <div ref={box}>
                    <Field label={t.keyNewField} note={hint}>
                        {input}
                    </Field>
                </div>
            )}
        </WinSection>
    );
}

// ─── A service set up here ────────────────────────────────────

/** The fields of each connector: plain ones by their name in the gateway, secrets apart. */
interface FormSpec {
    about: string;
    fields: Array<{ name: string; label: string; placeholder?: string; hint?: ComponentChildren; numeric?: boolean }>;
    secrets: Array<{ name: string; label: string; hint?: ComponentChildren }>;
    contacts?: { title: string; targetLabel: string; targetPlaceholder: string; targetMode: 'numeric' | 'tel' };
    /** It has «Включено» (the weather has not: it always works). */
    switchable: boolean;
}

function specOf(id: string, values: Record<string, unknown>): FormSpec {
    const t = tr.connectors;
    const homeUrl = typeof values.url === 'string' && values.url ? values.url : null;
    switch (id) {
        case 'home-assistant':
            return {
                about: byMode(t.haAboutSpeaker, t.haAboutOwn),
                fields: [{ name: 'url', label: t.haUrl, placeholder: 'http://homeassistant.local:8123' }],
                secrets: [
                    {
                        name: 'token',
                        label: t.haToken,
                        hint: (
                            <>
                                {t.haTokenHint}
                                {homeUrl && (
                                    <>
                                        {' '}
                                        <a class="k-link" href={`${homeUrl.replace(/\/+$/, '')}/profile/security`} target="_blank" rel="noreferrer">
                                            {t.open}
                                        </a>
                                    </>
                                )}
                            </>
                        ),
                    },
                ],
                switchable: true,
            };
        case 'telegram':
            return {
                about: byMode(t.tgAboutSpeaker, t.tgAboutOwn),
                fields: [],
                secrets: [
                    {
                        name: 'token',
                        label: t.tgToken,
                        hint: (
                            <>
                                {t.tgTokenHintBefore}{' '}
                                <a class="k-link" href="https://t.me/BotFather" target="_blank" rel="noreferrer">
                                    @BotFather
                                </a>{' '}
                                {t.tgTokenHintAfter}
                            </>
                        ),
                    },
                ],
                contacts: { title: t.contactsTitle, targetLabel: t.tgTargetLabel, targetPlaceholder: t.tgTargetPlaceholder, targetMode: 'numeric' },
                switchable: true,
            };
        case 'livekit':
            return {
                about: t.lkAbout,
                fields: [
                    { name: 'url', label: t.lkUrl, placeholder: 'ws://127.0.0.1:7880' },
                    { name: 'publicUrl', label: t.lkPublicUrl, placeholder: 'wss://livekit.example.com', hint: t.lkPublicUrlHint },
                    { name: 'pageUrl', label: t.lkPageUrl, placeholder: 'https://call.example.com/calls/livekit', hint: t.lkPageUrlHint },
                    { name: 'room', label: t.lkRoom, placeholder: 'home' },
                ],
                secrets: [
                    { name: 'apiKey', label: t.lkApiKey, hint: t.lkApiKeyHint },
                    { name: 'apiSecret', label: t.lkApiSecret },
                ],
                switchable: true,
            };
        case 'sip':
            return {
                about: t.sipAbout,
                fields: [
                    { name: 'url', label: t.sipUrl, placeholder: 'http://127.0.0.1:8088' },
                    { name: 'user', label: t.sipUser, placeholder: 'duowave' },
                    { name: 'app', label: t.sipApp, placeholder: 'duowave' },
                    { name: 'rtpHost', label: t.sipRtpHost, placeholder: '127.0.0.1' },
                    { name: 'rtpPort', label: t.sipRtpPort, placeholder: '40000', numeric: true },
                ],
                secrets: [{ name: 'password', label: t.sipPassword, hint: t.sipPasswordHint }],
                contacts: { title: t.sipContacts, targetLabel: t.sipTargetLabel, targetPlaceholder: t.sipTargetPlaceholder, targetMode: 'tel' },
                switchable: true,
            };
        default:
            return {
                about: byMode(t.weatherAboutSpeaker, t.weatherAboutOwn),
                fields: [{ name: 'location', label: t.weatherCity, placeholder: byMode(t.weatherCityPlaceholderSpeaker, t.weatherCityPlaceholderOwn) }],
                secrets: [],
                switchable: false,
            };
    }
}

const text = (value: unknown): string => (value === null || value === undefined ? '' : String(value));

/** The alerts' chat that is not among the contacts (moved from .env): kept until another is chosen. */
const KEEP = '\u0000keep';

function contactsOf(values: Record<string, unknown>): ContactDraft[] {
    const list = Array.isArray(values.contacts) ? (values.contacts as ContactView[]) : [];
    return list.map((contact, index) => ({ key: `saved-${index}`, name: contact.name, was: contact.name, hint: contact.hint, to: '' }));
}

/**
 * The window of a service set up here. The news have their own (screens/news.tsx). One window from the first frame:
 * while the settings are read, grey rows stand in their place.
 */
export function ConnectorWindow({
    id,
    title,
    brand,
    cloud,
    onClose,
    onChanged,
}: {
    id: string;
    title?: string;
    brand?: string;
    /** It leaves the house: the window says so. */
    cloud?: boolean;
    onClose: () => void;
    onChanged: () => void;
}) {
    const [view, setView] = useState<ConnectorSettings | null>(null);
    const [error, setError] = useState<string | null>(null);
    useEffect(() => {
        if (id === 'news') return;
        api.connectorSettings(id)
            .then(setView)
            .catch((e) => setError(problemOf(e)));
    }, [id]);
    if (id === 'news') return <NewsSheet onClose={onClose} onChanged={onChanged} />;
    const mark = <ConnectionMark brand={brandOf(id, brand)} icon={id} title={view?.title ?? title ?? id} large />;
    if (!view)
        return (
            <Sheet title={title ?? tr.connectors.sheetTitle} icon={mark} onClose={onClose}>
                {error ? <Problem text={error} /> : <SkeletonRows rows={3} label={tr.connectors.readingSettings} />}
            </Sheet>
        );
    return (
        <ConnectorForm
            view={view}
            mark={mark}
            cloud={!!cloud}
            onClose={onClose}
            onSaved={(fresh) => {
                setView(fresh);
                onChanged();
            }}
        />
    );
}

function ConnectorForm({
    view,
    mark,
    cloud,
    onClose,
    onSaved,
}: {
    view: ConnectorSettings;
    mark: ComponentChildren;
    cloud: boolean;
    onClose: () => void;
    onSaved: (view: ConnectorSettings) => void;
}) {
    const t = tr.connectors;
    const id = view.id;
    const values = view.values;
    const spec = specOf(id, values);
    const fieldsOf = (from: Record<string, unknown> = values) => Object.fromEntries(spec.fields.map((field) => [field.name, text(from[field.name])]));
    const [fields, setFields] = useState<Record<string, string>>(() => fieldsOf());
    const [secrets, setSecrets] = useState<Record<string, string>>({});
    const [removing, setRemoving] = useState<Record<string, boolean>>({});
    const [contacts, setContacts] = useState<ContactDraft[]>(() => contactsOf(values));
    const [strangers, setStrangers] = useState<TelegramStranger[]>([]);
    const [busy, setBusy] = useState<string | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [alerts, setAlerts] = useState(false);
    // «Отменить»: the fields go back to what the gateway has.
    const reset = () => {
        setFields(fieldsOf());
        setSecrets({});
        setRemoving({});
        setContacts(contactsOf(values));
    };
    useEffect(() => {
        if (id === 'telegram' && view.available)
            api.telegramChats()
                .then(setStrangers)
                .catch(() => setStrangers([]));
    }, [id, view.available]);

    // What changed: only this goes to the gateway. «Включено» and the alerts' chat act at once, apart.
    const change: Record<string, unknown> = {};
    for (const field of spec.fields) {
        if (fields[field.name] !== text(values[field.name])) change[field.name] = field.numeric ? Number(fields[field.name]) : fields[field.name];
    }
    for (const secret of spec.secrets) {
        if (removing[secret.name]) change[secret.name] = '';
        else if ((secrets[secret.name] ?? '').trim()) change[secret.name] = secrets[secret.name].trim();
    }
    if (spec.contacts) {
        const now = contactsInput(contacts);
        if (JSON.stringify(now) !== JSON.stringify(contactsInput(contactsOf(values)))) change.contacts = now;
    }
    const changed = Object.keys(change).length > 0;

    /** A request of the window: its answer is the connector's fresh settings (null: it failed, the window says why). */
    const act = async (key: string, work: () => Promise<ConnectorSettings>): Promise<ConnectorSettings | null> => {
        setBusy(key);
        setError(null);
        try {
            const fresh = await work();
            onSaved(fresh);
            return fresh;
        } catch (e) {
            setError(problemOf(e));
            return null;
        } finally {
            setBusy(null);
        }
    };
    const save = () =>
        void act('save', async () => {
            let fresh = changed ? await api.updateConnector(id, change) : view;
            if (fresh.status.state !== 'unset' && fresh.status.state !== 'off') fresh = await api.checkConnector(id);
            return fresh;
        }).then((ok) => {
            if (ok) {
                setSecrets({});
                setRemoving({});
            }
        });
    const check = () => void act('check', () => api.checkConnector(id));
    const enabled = values.enabled !== false;
    const flip = (on: boolean) => void act('enabled', () => api.updateConnector(id, { enabled: on }));
    const disconnect = async () => {
        const yes = await ask({ title: t.disconnectTitle(view.title), text: t.disconnectText, ok: t.disconnectOk, danger: true });
        const fresh = yes ? await act('clear', () => api.clearConnector(id)) : null;
        // Cleared: the fields show what the gateway has now, its defaults.
        if (fresh) {
            setFields(fieldsOf(fresh.values));
            setContacts(contactsOf(fresh.values));
            setSecrets({});
            setRemoving({});
        }
    };
    const state = connectorState(view.status.state);
    const ready = view.status.state !== 'unset' && view.status.state !== 'off';
    const known = new Set(contacts.map((contact) => contact.stranger).filter(Boolean));
    const fresh = strangers.filter((stranger) => !known.has(stranger.id));
    const savedContacts = Array.isArray(values.contacts) ? (values.contacts as ContactView[]) : [];
    const alertTo = typeof values.alertHint === 'string' ? KEEP : text(values.alertTo);
    const alertName = alertTo === KEEP ? t.chatOf(text(values.alertHint)) : alertTo || t.nowhere;
    // «Сохранить» checks too: while something waits for it, «Проверить» rests.
    const menu: SheetMenuItem[] = view.available && ready ? [{ label: t.check, disabled: busy !== null || changed, act: check }] : [];

    return (
        <>
            <Sheet
                title={view.title}
                icon={mark}
                meta={
                    <>
                        <State tone={state.tone}>{state.word}</State>
                        {cloud && view.status.state !== 'unset' && <Chip tone="warn">{t.viaInternet}</Chip>}
                    </>
                }
                menu={menu}
                onClose={onClose}
                footer={
                    view.available && (changed || busy === 'save') ? (
                        <SaveBar dirty={changed} busy={busy === 'save'} what={t.unsaved} saveLabel={saveLabel()} onRevert={reset} onSave={save} />
                    ) : undefined
                }
            >
                <p class="k-lead">{aboutWithoutStation(id) ?? spec.about}</p>
                <AccountApps service={id} note={id === 'telegram' ? t.tgTwoWays : undefined} />
                {!view.available ? (
                    <Note>{t.noCallsOnStation}</Note>
                ) : (
                    <>
                        {view.status.detail && <p class="k-set-agent-status">{view.status.detail}</p>}
                        {view.check && (
                            <p class={`k-set-agent-status ${view.check.ok ? 'is-ok' : 'is-error'}`} role="status">
                                {view.check.ok ? t.checkedOk(timeAgo(view.check.at), view.check.text) : t.checkedFail(timeAgo(view.check.at), view.check.text)}
                            </p>
                        )}
                        {(view.fromEnv || view.envLeft.length > 0) && (
                            <Note>
                                {view.fromEnv ? t.envMoved : t.envHere}
                                {view.envLeft.length > 0 && ` ${t.envLeft(view.envLeft.join(', '))}`}
                            </Note>
                        )}
                        {view.busy && <Note tone="warn">{t.callInProgress}</Note>}
                        {spec.switchable && (
                            <WinSection group>
                                <Row
                                    title={t.enabled}
                                    sub={t.enabledHint}
                                    end={<Toggle checked={enabled} label={t.enabled} busy={busy === 'enabled'} disabled={busy !== null} onChange={flip} />}
                                />
                            </WinSection>
                        )}
                        {id === 'telegram' && view.stored && (
                            <WinSection title={t.alertsSection} group>
                                <Row title={alertName} sub={byMode(t.alertsRowSpeaker, t.alertsRowOwn)} onClick={() => setAlerts(true)} />
                            </WinSection>
                        )}
                        {spec.contacts && <Contacts spec={spec.contacts} contacts={contacts} onChange={setContacts} />}
                        {id === 'telegram' && fresh.length > 0 && (
                            <WinSection title={t.wroteToBot} group>
                                {fresh.map((stranger) => (
                                    <Row
                                        key={stranger.id}
                                        title={stranger.name}
                                        sub={t.chatWithAgo(stranger.hint, timeAgo(stranger.at))}
                                        end={
                                            <Button
                                                onClick={() =>
                                                    setContacts((all) => [
                                                        ...all,
                                                        { key: `stranger-${stranger.id}`, name: stranger.name.split(' ')[0], hint: stranger.hint, to: '', stranger: stranger.id },
                                                    ])
                                                }
                                            >
                                                {t.add}
                                            </Button>
                                        }
                                    />
                                ))}
                            </WinSection>
                        )}
                        {spec.fields.map((field) => (
                            <Field key={field.name} label={field.label} note={field.hint}>
                                {(fieldId) => (
                                    <Input
                                        id={fieldId}
                                        inputMode={field.numeric ? 'numeric' : 'url'}
                                        autocomplete="off"
                                        spellcheck={false}
                                        placeholder={field.placeholder}
                                        value={fields[field.name] ?? ''}
                                        onInput={(event) => {
                                            const next = event.currentTarget.value;
                                            setFields((all) => ({ ...all, [field.name]: next }));
                                        }}
                                    />
                                )}
                            </Field>
                        ))}
                        {spec.secrets.map((secret) => (
                            <KeySection
                                key={secret.name}
                                label={secret.label}
                                hint={secret.hint}
                                mask={view.secrets[secret.name]}
                                value={secrets[secret.name] ?? ''}
                                removing={!!removing[secret.name]}
                                onInput={(value) => setSecrets((all) => ({ ...all, [secret.name]: value }))}
                                onRemove={(on) => setRemoving((all) => ({ ...all, [secret.name]: on }))}
                            />
                        ))}
                        {spec.secrets.length > 0 && <p class="k-small">{t.keysNote}</p>}
                        {view.stored && (
                            <WinSection title={tr.ui.danger} group>
                                <DangerRow disabled={busy !== null} onClick={() => void disconnect()}>
                                    {t.disconnectRow(view.title)}
                                </DangerRow>
                            </WinSection>
                        )}
                    </>
                )}
                <Problem text={error} />
            </Sheet>
            {alerts && (
                <AlertsWindow
                    id={id}
                    contacts={savedContacts}
                    value={alertTo}
                    keepHint={typeof values.alertHint === 'string' ? values.alertHint : null}
                    onClose={() => setAlerts(false)}
                    onSaved={onSaved}
                />
            )}
        </>
    );
}

/** Contacts: the name said aloud and where it leads. A saved number shows only its last digits. */
function Contacts({
    spec,
    contacts,
    onChange,
}: {
    spec: NonNullable<FormSpec['contacts']>;
    contacts: ContactDraft[];
    onChange: (contacts: ContactDraft[]) => void;
}) {
    const t = tr.connectors;
    const edit = (key: string, change: Partial<ContactDraft>) => onChange(contacts.map((contact) => (contact.key === key ? { ...contact, ...change } : contact)));
    const note =
        contacts.length === 0 ? byMode(t.contactsEmptySpeaker, t.contactsEmptyAloud) : contacts.some((contact) => contact.hint && !contact.stranger) ? t.contactsHint : null;
    return (
        <WinSection title={spec.title}>
            <div class="k-group">
                {contacts.map((contact) => (
                    <div key={contact.key} class="k-set-agent-contact">
                        <Input
                            aria-label={t.contactName}
                            placeholder={t.contactNamePlaceholder}
                            value={contact.name}
                            onInput={(event) => edit(contact.key, { name: event.currentTarget.value })}
                        />
                        {contact.stranger ? (
                            <span class="k-set-agent-contact-sub">{t.contactWroteBot(contact.hint ?? '')}</span>
                        ) : (
                            <Input
                                aria-label={contact.hint ? t.contactTargetNew(spec.targetLabel, contact.name, contact.hint) : t.contactTarget(spec.targetLabel, contact.name)}
                                inputMode={spec.targetMode}
                                autocomplete="off"
                                placeholder={contact.hint ? t.contactTargetHint(spec.targetLabel, contact.hint) : spec.targetPlaceholder}
                                value={contact.to}
                                onInput={(event) => edit(contact.key, { to: event.currentTarget.value })}
                            />
                        )}
                        <IconButton
                            kind="plain"
                            icon={KClose}
                            size={16}
                            label={t.contactRemove(contact.name)}
                            onClick={() => onChange(contacts.filter((other) => other.key !== contact.key))}
                        />
                    </div>
                ))}
                <Row
                    icon={
                        <Tile>
                            <KPlus size={16} />
                        </Tile>
                    }
                    title={t.contactAdd}
                    chevron={false}
                    compact
                    onClick={() => onChange([...contacts, { key: `new-${Date.now()}`, name: '', to: '' }])}
                />
            </div>
            {note && <p class="k-field-note">{note}</p>}
        </WinSection>
    );
}

/**
 * «Кому писать» (board `PcWindowBack`), a window from the Telegram window: which saved contact gets the alerts of
 * DuoWave and its apps. The choice acts at once.
 */
function AlertsWindow({
    id,
    contacts,
    value,
    keepHint,
    onClose,
    onSaved,
}: {
    id: string;
    contacts: ContactView[];
    value: string;
    keepHint: string | null;
    onClose: () => void;
    onSaved: (view: ConnectorSettings) => void;
}) {
    const t = tr.connectors;
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [chosen, setChosen] = useState(value);
    const choose = (next: string) => {
        if (next === KEEP || next === chosen) return;
        const before = chosen;
        setChosen(next);
        setBusy(true);
        setError(null);
        api.updateConnector(id, { alertTo: next })
            .then(onSaved)
            .catch((e) => {
                setChosen(before);
                setError(problemOf(e));
            })
            .finally(() => setBusy(false));
    };
    const options: RadioOption[] = [
        ...(keepHint !== null ? [{ value: KEEP, title: t.chatOf(keepHint), sub: t.keepChatSub }] : []),
        ...contacts.map((contact) => ({ value: contact.name, title: contact.name, sub: t.chatOf(contact.hint) })),
        { value: '', title: t.nowhere, sub: t.nowhereSub },
    ];
    return (
        <Sheet title={t.alertsTitle} onClose={onClose}>
            <p class="k-lead">{byMode(t.alertsLeadSpeaker, t.alertsLeadOwn)}</p>
            <RadioRows
                legend={t.alertsLegend}
                value={chosen}
                options={options}
                disabled={busy}
                onChange={choose}
                after={<Row title={t.alertsAddChat} sub={t.alertsAddChatSub} end={<KPlus size={18} />} chevron={false} onClick={onClose} />}
            />
            <p class="k-sub">{t.alertsNow}</p>
            <Problem text={error} />
        </Sheet>
    );
}

// ─── «Что поручать …?» ───────────────────────────────────────

/** The answer to «Что поручать …?» as things are set up now. */
export function modeOf(setup: WorkSystemsSetup | null, id: string): AssignMode {
    if (setup?.off?.includes(id)) return 'off';
    if (setup?.default === id) return 'all';
    if (Object.values(setup?.folders ?? {}).includes(id)) return 'places';
    return 'named';
}

/** Whom the choice is about: a system of works, or an agent of our own runner, which is only named or off. */
type Assigned = Pick<WorkSystemView, 'id' | 'title'> & Partial<Pick<WorkSystemView, 'can' | 'plug'>>;

/** Which works a program gets: all, those in its projects, only when named, none. Acts at once. */
function AssignChoice({ system, setup, onAssigned }: { system: Assigned; setup: WorkSystemsSetup | null; onAssigned: (setup: WorkSystemsSetup) => void }) {
    const t = tr.connectors;
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const choose = (mode: string) => {
        setBusy(true);
        setError(null);
        api.assignWorkSystem(system.id, mode as AssignMode)
            .then((fresh) => {
                onAssigned(fresh);
                // «Открыть настройки» under «Codex выключен» leaves the open chat with it.
                noteTalkChange('talk.changed');
            })
            .catch((e) => setError(problemOf(e)))
            .finally(() => setBusy(false));
    };
    const options: RadioOption[] = [
        // One that only watches (Claude Code by hand) begins a work when it is named, through DuoWave's own runner.
        ...(system.can?.start ? [{ value: 'all', title: tr.router.assignAll }] : []),
        ...(system.can?.start && system.can.places ? [{ value: 'places', title: tr.router.assignPlaces }] : []),
        { value: 'named', title: tr.router.assignNamed },
        // An agent of one's own takes tasks by its own switch, in its window.
        ...(system.plug === 'agent-link' ? [] : [{ value: 'off', title: tr.router.assignOff }]),
    ];
    return (
        <>
            <RadioRows legend={t.assignQuestion(system.title)} value={modeOf(setup, system.id)} options={options} disabled={busy || !can('settings.edit')} onChange={choose} />
            <Problem text={error} />
        </>
    );
}

/** What a system can, in words: start, show its works, take words after, stop, open at its place. */
export function canLine(system: WorkSystemView): string {
    const c = system.can;
    const t = tr.router;
    const verbs = [
        c.start ? t.canStart : null,
        c.list ? t.canList : null,
        c.tellNow || c.tellAfter ? t.canTell : null,
        c.stop ? t.canStop : null,
        c.open ? t.canOpen : null,
        c.places ? t.canPlaces : null,
    ].filter(Boolean);
    return tr.connectors.systemCan(verbs.join(', '));
}

// ─── An agent connected by address and key ────────────────────

/**
 * The window of a connected agent (docs/plans/own-agent/first-version.md). In sight: which works it gets and «Брать
 * задачи». In «Дополнительно»: where it is, its model, how it is called by voice, when it speaks by itself, what it may
 * without a question, and «Отключить» (its key to DuoWave stops working). The built-in agent («Агент») has no «Отключить»
 * here: its page, first in the window, turns it off and removes it.
 */
export function AgentLinkWindow({
    link,
    system,
    setup,
    onAssigned,
    onOpenPage,
    onClose,
    onChanged,
}: {
    link: AgentLinkView;
    /** Its system of works, when the gateway lists it. */
    system?: WorkSystemView;
    setup: WorkSystemsSetup | null;
    onAssigned: (setup: WorkSystemsSetup) => void;
    /** The built-in agent: its own page. */
    onOpenPage?: () => void;
    onClose: () => void;
    onChanged: () => void;
}) {
    const t = tr.connectors;
    const mayLink = can('users.manage');
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const name = link.own ? tr.agentConnect.own.name : link.title;
    // A gateway that gives no words names each by its key.
    const [always, setAlways] = useState<AlwaysShown[]>(
        link.alwaysShown ?? (link.always ?? []).map((key) => ({ key, title: key, sub: '' })),
    );
    const [takes, setTakes] = useState(!!link.takes);
    const switchTakes = async (on: boolean) => {
        setBusy(true);
        setError(null);
        try {
            setTakes(!!(await api.setAgentTakes(link.id, on)).takes);
            onChanged();
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    const forget = async (tool: string) => {
        setBusy(true);
        setError(null);
        try {
            await api.forgetAgentAlways(link.id, tool);
            setAlways((now) => now.filter((known) => known.key !== tool));
            onChanged();
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    const disconnect = async () => {
        // «Другой агент» does not fit «Отключить …?» as it is (it needs another case): it has its own question.
        const yes = await ask({
            title: link.kind === 'other' ? t.agentDisconnectOther : t.agentDisconnectTitle(link.title),
            text: t.agentDisconnectText,
            ok: t.agentDisconnect,
            danger: true,
        });
        if (!yes) return;
        setBusy(true);
        setError(null);
        try {
            await api.disconnectAgent(link.id);
            onChanged();
            onClose();
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    return (
        <Sheet
            title={name}
            icon={<ConnectionMark icon="agent" title={name} large />}
            meta={<State tone={link.home ? 'ok' : 'warn'}>{link.home ? t.atHome : t.viaInternet}</State>}
            onClose={onClose}
        >
            {link.own && onOpenPage && (
                <WinSection group>
                    <Row title={t.ownPage} sub={t.ownPageSub} onClick={onOpenPage} />
                </WinSection>
            )}
            {system && <AssignChoice system={system} setup={setup} onAssigned={onAssigned} />}
            {!link.own && link.kind !== 'simple' && link.takes !== undefined && mayLink && (
                <WinSection title={t.agentTakesTitle} group>
                    <Note>{t.agentTakesWarn}</Note>
                    <Row
                        title={t.agentTakes}
                        sub={t.agentTakesSub}
                        end={<Toggle checked={takes} label={t.agentTakes} busy={busy} onChange={(on) => void switchTakes(on)} />}
                    />
                </WinSection>
            )}
            <More id="agent-link" inside={link.own ? t.foldAgentOwn : t.foldAgent}>
                {!(link.own && onOpenPage) && (
                    <WinSection title={t.agentWhere} group>
                        <Row title={t.agentAddress} sub={link.address} compact />
                        {link.model && <Row title={t.agentModel} sub={link.model} compact />}
                        {link.names.length > 0 && <Row title={t.agentNames} sub={link.names.join(', ')} compact />}
                    </WinSection>
                )}
                <AgentSpeaks link={link} />
                {always.length > 0 && (
                    <WinSection title={t.agentAlways} group>
                        <Note>{t.agentAlwaysSub}</Note>
                        {always.map((tool) => (
                            <Row
                                key={tool.key}
                                title={tool.title}
                                sub={tool.sub || undefined}
                                compact
                                end={
                                    <Button disabled={busy} onClick={() => void forget(tool.key)}>
                                        {t.agentAlwaysTake}
                                    </Button>
                                }
                            />
                        ))}
                    </WinSection>
                )}
                {!link.own && mayLink && (
                    <WinSection title={tr.ui.danger} group>
                        <DangerRow disabled={busy} onClick={() => void disconnect()}>
                            {link.kind === 'other' ? t.agentDisconnectOtherRow : t.agentDisconnectRow(link.title)}
                        </DangerRow>
                    </WinSection>
                )}
            </More>
            {/* Under the fold: it is in sight whether the fold is open or not. */}
            <Problem text={error} />
        </Sheet>
    );
}

// ─── What an agent says by itself ─────────────────────────────

/** «Журнал» shows this many lines at first, and reads at most this many. */
const JOURNAL_FIRST = 8;
const JOURNAL_MAX = 50;

/** A line of «Журнал» under its text: what was done and why, «Отложил. Тихие часы». */
function journalSub(line: OutboxLine): string {
    return [line.words, line.reasonWords].filter(Boolean).join('. ');
}

/**
 * How freely an agent speaks by itself, what it spent today through DuoWave's model against the day budget «Агент»,
 * and «Журнал»: what the outbox did with what it wanted to say (docs/plans/always-on.md, sections 5, 11 and 13). An
 * older gateway has none of it, and nothing shows.
 */
function AgentSpeaks({ link }: { link: AgentLinkView }) {
    const t = tr.connectors;
    const panel = usePanel();
    const mayEdit = can('settings.edit');
    const mayRead = can('journal.view');
    const [freedom, setFreedom] = useState<AgentFreedom | null>(null);
    const [day, setDay] = useState<AgentDay | null>(null);
    const [budgets, setBudgets] = useState<RouterBudgets | null>(null);
    const [limit, setLimit] = useState('');
    const [lines, setLines] = useState<OutboxLine[] | null>(null);
    const [shown, setShown] = useState(JOURNAL_FIRST);
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    useEffect(() => {
        const abort = new AbortController();
        if (mayRead) {
            api.outboxSettings(abort.signal)
                .then((settings) => setFreedom(settings.freedom[link.id] ?? 'important'))
                .catch(() => setFreedom(null));
            api.outboxJournal(`agent-${link.id}`, JOURNAL_MAX, abort.signal)
                .then(setLines)
                .catch(() => setLines(null));
        }
        if (mayEdit) {
            api.agentDay(link.id, abort.signal)
                .then(setDay)
                .catch(() => setDay(null));
            api.routerBudgets(abort.signal)
                .then((all) => {
                    setBudgets(all);
                    setLimit(String(all.agent.limit));
                })
                .catch(() => setBudgets(null));
        }
        return () => abort.abort();
    }, [link.id, mayRead, mayEdit]);
    const choose = (value: string) => {
        setBusy(true);
        setError(null);
        api.setAgentFreedom(link.id, value as AgentFreedom)
            .then((settings) => setFreedom(settings.freedom[link.id] ?? 'important'))
            .catch((e) => setError(problemOf(e)))
            .finally(() => setBusy(false));
    };
    const saveLimit = () => {
        if (!budgets) return;
        const value = Number(limit.trim().replace(',', '.'));
        if (!Number.isFinite(value) || value <= 0) {
            setError(t.dayLimitWrong);
            return;
        }
        setBusy(true);
        setError(null);
        api.setRouterBudgets({ ...budgets, agent: { ...budgets.agent, limit: value } })
            .then((all) => {
                setBudgets(all);
                setLimit(String(all.agent.limit));
                return api.agentDay(link.id);
            })
            .then(setDay)
            .catch((e) => setError(problemOf(e)))
            .finally(() => setBusy(false));
    };
    // «Это надо было сказать» on a line kept quiet: said now when it may be, and the judge is told.
    const sayIt = (line: OutboxLine) => {
        setBusy(true);
        setError(null);
        api.outboxReaction(line.id, 'should_have_said')
            .then(() => setLines((all) => all && all.map((one) => (one.id === line.id ? { ...one, reaction: 'should_have_said' } : one))))
            .catch((e) => setError(problemOf(e)))
            .finally(() => setBusy(false));
    };
    const options: RadioOption[] = [
        { value: 'asked', title: t.freedomAsked, sub: t.freedomAskedSub },
        { value: 'important', title: t.freedomImportant, sub: t.freedomImportantSub },
        { value: 'more', title: t.freedomMore, sub: t.freedomMoreSub },
    ];
    const money = (n: number) => n.toFixed(2);
    const spent = day
        ? day.measure === 'usd'
            ? t.daySpent(money(day.spent), money(day.limit))
            : t.daySpentTokens(String(Math.round(day.spent)), String(Math.round(day.limit)))
        : null;
    const step = day?.step === 'cheaper' ? t.dayCheaper : day?.step === 'ask' || day?.step === 'stop' ? t.dayStopped : t.dayFresh;
    const changed = budgets !== null && limit.trim() !== String(budgets.agent.limit);
    return (
        <>
            {freedom && <RadioRows legend={t.freedomLegend} value={freedom} options={options} disabled={busy || !mayEdit} onChange={choose} />}
            {/* The home's quiet hours and the agent's watches and reminders: on «ДиВи», the page «Дела по времени». */}
            <WinSection group>
                <Row title={tr.time.toTime} sub={tr.time.toTimeSub} onClick={() => panel.go('settings', 'persona', 'schedule')} />
            </WinSection>
            {spent && (
                <WinSection title={t.dayTitle} group>
                    <Row title={spent} sub={step} compact />
                </WinSection>
            )}
            {budgets?.agent.measure === 'usd' && (
                <>
                    <Field label={t.dayLimit} note={t.dayLimitNote}>
                        {(id) => (
                            <Input
                                id={id}
                                inputMode="decimal"
                                autocomplete="off"
                                spellcheck={false}
                                value={limit}
                                disabled={busy}
                                onInput={(event) => setLimit(event.currentTarget.value)}
                            />
                        )}
                    </Field>
                    {changed && (
                        <Button size="sm" busy={busy} disabled={busy} onClick={saveLimit}>
                            {tr.ui.save}
                        </Button>
                    )}
                </>
            )}
            {lines && (
                <WinSection title={t.journalTitle} group>
                    {lines.length === 0 && <Row title={t.journalEmpty} compact />}
                    {lines.slice(0, shown).map((line) => (
                        <Row
                            key={line.id}
                            title={line.text}
                            sub={journalSub(line)}
                            value={timeAgo(new Date(line.createdAt).toISOString())}
                            end={
                                line.state !== 'quiet' ? undefined : line.reaction === 'should_have_said' ? (
                                    <span class="k-small">{t.journalNoted}</span>
                                ) : (
                                    <Button size="sm" busy={busy} disabled={busy} onClick={() => sayIt(line)}>
                                        {t.journalSayIt}
                                    </Button>
                                )
                            }
                            compact
                        />
                    ))}
                    {lines.length > shown && <Row title={t.journalMore} onClick={() => setShown(lines.length)} compact />}
                </WinSection>
            )}
            <Problem text={error} />
        </>
    );
}

// ─── A system of works ─────────────────────────────────────────

/**
 * The window of a system of works (docs/plans/work-systems.md, stage 4): besides DuoWave, bb, T3 Code and the systems
 * of catalog cards start works. In sight: why it is not ready, and «Что поручать …?»; in «Дополнительно»: what it can.
 */
export function SystemWindow({
    system,
    setup,
    onAssigned,
    onClose,
}: {
    system: WorkSystemView;
    setup: WorkSystemsSetup | null;
    onAssigned: (setup: WorkSystemsSetup) => void;
    onClose: () => void;
}) {
    const t = tr.connectors;
    const ready = system.ready.ready;
    return (
        <Sheet
            title={system.title}
            icon={<ConnectionMark icon="agent" title={system.title} large />}
            meta={<State tone={ready ? 'ok' : 'danger'}>{ready ? t.systemReady : t.systemNotReady}</State>}
            onClose={onClose}
        >
            {!ready && system.ready.why && <Note tone="warn">{system.ready.why}</Note>}
            <AssignChoice system={system} setup={setup} onAssigned={onAssigned} />
            <More id="system" inside={t.foldSystem}>
                <WinSection title={t.systemCanTitle} group>
                    <Row title={canLine(system)} compact />
                </WinSection>
                <p class="k-sub">{t.systemsAbout}</p>
            </More>
        </Sheet>
    );
}

// ─── An AI tool: Claude Code or the agent of a catalog card ───

/** Whether an AI tool is ready, as rows: the program, its version, the sign-in. Not ready: why and what to do. */
function facts(harness: HarnessView): Array<{ title: string; value: string }> {
    const t = tr.connectors;
    const ready = harness.ready;
    const not = ready.not;
    const rows: Array<{ title: string; value: string }> = [];
    rows.push({ title: t.factProgram, value: not?.why === 'missing' ? t.programMissing : (ready.path ?? t.programByName) });
    if (not?.why === 'missing') return rows;
    if (not?.why === 'old') rows.push({ title: t.factVersion, value: t.versionOld(not.version ?? '?', not.need ?? '?') });
    else if (not?.why === 'unknown') rows.push({ title: t.factVersion, value: not.detail ? t.protocol(not.detail) : t.versionUnknown });
    else if (ready.version) rows.push({ title: t.factVersion, value: ready.version });
    let signIn: string | null = null;
    if (not?.why === 'no-key') signIn = t.factNoKey;
    else if (ready.signedIn === true) signIn = ready.pays === 'key' ? t.signedInKey : ready.pays === 'plan' ? t.signedInPlan : t.signedIn;
    else if (ready.signedIn === null && !harness.builtin && !not) signIn = t.signInThere(harness.title);
    else if (ready.signedIn === false) signIn = harness.ownSignin ? t.signedOutShort : t.signedOut(harness.title);
    else if (!not && ready.version) signIn = t.signInUnknown;
    if (signIn && ready.signedIn === true && ready.signedUntil)
        signIn = `${signIn}. ${t.signedUntil(formatDate(ready.signedUntil, { day: 'numeric', month: 'long', hour: '2-digit', minute: '2-digit' }))}`;
    if (signIn) rows.push({ title: t.factSignIn, value: signIn });
    if (not && !['missing', 'old', 'unknown', 'no-key', 'signed-out'].includes(not.why) && not.detail) rows.push({ title: t.factWhy, value: not.detail });
    return rows;
}

/** An AI tool in a row: ready, and a line about it. */
export function harnessLine(harness: HarnessView): string {
    if (harness.pluginElsewhere) return tr.connectors.byHandElsewhereLine;
    if (harness.pluginOld) return tr.connectors.byHandOldLine;
    if (harness.description) return harness.description;
    if (harness.builtin) return tr.connectors.claudeAbout;
    return facts(harness)[0]?.value ?? '';
}

/** How often the program is asked while the person signs in in the terminal, and for how long. */
const SIGNIN_POLL_MS = 4000;
const SIGNIN_WAIT_MS = 10 * 60 * 1000;

/**
 * «Открыть вход» (docs/plans/agent-sessions.md): the program's own sign-in in a terminal of the home's computer. While
 * the person signs in there, the program is asked whether it is done. `done`: it is signed in already, so this is anew.
 */
export function OpenSignin({ id, done, onSigned }: { id: string; done: boolean; onSigned: () => void }) {
    const t = tr.connectors;
    const [busy, setBusy] = useState(false);
    const [opened, setOpened] = useState(0);
    const [problem, setProblem] = useState<string | null>(null);
    const signed = useRef(onSigned);
    signed.current = onSigned;
    useEffect(() => {
        // Signed in already: the program says yes from the first, and there is nothing to wait for.
        if (!opened || done) return;
        const abort = new AbortController();
        const timer = window.setInterval(() => {
            if (Date.now() - opened > SIGNIN_WAIT_MS) return window.clearInterval(timer);
            api.signinNow(id, abort.signal).then(
                (now) => {
                    if (abort.signal.aborted || now.needed || !now.signedIn) return;
                    setOpened(0);
                    signed.current();
                },
                () => undefined,
            );
        }, SIGNIN_POLL_MS);
        return () => {
            abort.abort();
            window.clearInterval(timer);
        };
    }, [id, opened, done]);
    const open = () => {
        setBusy(true);
        setProblem(null);
        api.openSignin(id)
            .then(() => setOpened(Date.now()))
            .catch((e) => setProblem(problemOf(e)))
            .finally(() => setBusy(false));
    };
    return (
        <>
            <div class="k-set-agent-actions">
                <Button size="sm" kind={done ? 'plain' : 'dark'} busy={busy} disabled={busy || !can('settings.edit')} onClick={open}>
                    {done ? t.openSigninAgain : t.openSignin}
                </Button>
            </div>
            {opened > 0 && (
                <p class="k-field-note" role="status">
                    {t.signinOpened}
                </p>
            )}
            <Problem text={problem} />
        </>
    );
}

/** The program's own sign-in is what is missing, and DuoWave can open it: the button stands with the problem. */
const signsInHere = (harness: HarnessView): boolean => harness.ready.not?.why === 'signed-out' && !!harness.ownSignin && (harness.auth ?? 'terminal') === 'terminal';

/**
 * What an AI tool is waiting for, first in its window with its button: the program (its command, or where it is), a newer
 * version, the sign-in, the key. `onField` leads to a field inside «Дополнительно».
 */
function ToolNeeds({ harness, onField, onSigned }: { harness: HarnessView; onField: (field: 'key' | 'path') => void; onSigned: () => void }) {
    const t = tr.connectors;
    const not = harness.ready.not;
    if (!not) return null;
    switch (not.why) {
        case 'missing':
            return (
                <>
                    <DevState title={t.needProgram} text={not.install ? t.installLead : t.needProgramText} action={<Button onClick={() => onField('path')}>{t.needProgramWhere}</Button>} />
                    {not.install && <CopyBlock text={not.install} label={t.installTitle} rows={1} />}
                </>
            );
        case 'old':
            return <DevState title={t.needUpdate} text={t.versionOld(not.version ?? '?', not.need ?? '?')} />;
        case 'no-key':
            return <DevState title={t.noKey} action={<DevStateButton onClick={() => onField('key')}>{t.needKeyEnter}</DevStateButton>} />;
        case 'signed-out': {
            const here = signsInHere(harness);
            return (
                <DevState
                    title={t.needSignin}
                    text={not.hint ?? (here ? t.needSigninHere : t.needSigninThere(harness.title))}
                    action={here && <OpenSignin id={harness.id} done={false} onSigned={onSigned} />}
                />
            );
        }
        default:
            return <DevState title={t.needOther} text={not.detail ?? (not.why === 'unknown' ? t.versionUnknown : undefined)} />;
    }
}

/**
 * The window of an AI tool. In sight: what it is waiting for (`ToolNeeds`), its plugin's update, «Что поручать …?», and
 * that an agent asks nothing before commands. In «Дополнительно», for Claude Code: what pays for it («Как в терминале» or
 * «По ключу API», at once) and its key; for all: whether it is ready, the sign-in anew, its plugin for the terminal, where
 * its program is and its terms.
 */
export function HarnessWindow({
    harness,
    setup,
    onAssigned,
    onClose,
    onChanged,
}: {
    harness: HarnessView;
    setup: WorkSystemsSetup | null;
    onAssigned: (setup: WorkSystemsSetup) => void;
    onClose: () => void;
    onChanged: (fresh: HarnessView) => void;
}) {
    const t = tr.connectors;
    const [path, setPath] = useState(harness.pathSet ?? '');
    const [key, setKey] = useState('');
    const [busy, setBusy] = useState<string | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [providers, setProviders] = useState<ProviderView[]>([]);
    // A problem's button leads to a field in the fold: each press opens the fold anew, and the cursor goes into the field.
    const [asked, setAsked] = useState<{ field: 'key' | 'path'; turn: number } | null>(null);
    const field = useRef<HTMLDivElement>(null);
    useEffect(() => {
        if (!asked) return;
        field.current?.scrollIntoView({ block: 'center' });
        field.current?.querySelector('input')?.focus({ preventScroll: true });
    }, [asked]);
    const ok = !harness.ready.not;
    const builtin = harness.builtin;
    const auth = harness.auth ?? 'terminal';
    const card = harness.card;
    const byHand = builtin || !!card?.sessions;
    useEffect(() => {
        if (!builtin) return;
        let alive = true;
        api.brain()
            .then((brain) => alive && setProviders(brain.providers.filter((provider) => provider.kind === 'anthropic' && provider.key.set)))
            .catch(() => undefined);
        return () => {
            alive = false;
        };
    }, [builtin]);
    const act = (what: string, work: () => Promise<HarnessView>, done?: () => void) => {
        setBusy(what);
        setError(null);
        work()
            .then((fresh) => {
                onChanged(fresh);
                done?.();
            })
            .catch((e) => setError(problemOf(e)))
            .finally(() => setBusy(null));
    };
    const readAgain = () =>
        api.harnesses().then(
            (answer) => {
                const fresh = answer.harnesses.find((one) => one.id === harness.id);
                if (fresh) onChanged(fresh);
            },
            () => undefined,
        );
    const pathChanged = path !== (harness.pathSet ?? '');
    const keyChanged = builtin && auth === 'key' && !!key.trim();
    const dirty = pathChanged || keyChanged;
    const save = () =>
        act(
            'save',
            () =>
                builtin
                    ? api.setClaudeCode({ ...(pathChanged ? { path } : {}), ...(keyChanged ? { key: key.trim() } : {}) })
                    : api.setAgentPath(harness.id, path.trim()),
            () => setKey(''),
        );
    const revert = () => {
        setPath(harness.pathSet ?? '');
        setKey('');
    };
    return (
        <Sheet
            title={harness.title}
            icon={<ConnectionMark brand={brandOf(harness.id)} icon="agent" title={harness.title} large />}
            meta={<State tone={ok ? 'ok' : 'danger'}>{ok ? t.toolReady : t.toolNotReady}</State>}
            onClose={onClose}
            footer={dirty || busy === 'save' ? <SaveBar dirty={dirty} busy={busy === 'save'} what={t.unsaved} onRevert={revert} onSave={save} /> : undefined}
        >
            <ToolNeeds harness={harness} onField={(next) => setAsked((was) => ({ field: next, turn: (was?.turn ?? 0) + 1 }))} onSigned={() => void readAgain()} />
            {byHand && <PluginCare harness={harness} onDone={() => onChanged({ ...harness, pluginOld: undefined, pluginElsewhere: undefined })} />}
            <p class="k-lead">{harness.description ?? (builtin ? t.claudeLead : t.toolLead)}</p>
            {setup && <AssignChoice system={{ id: harness.id, title: harness.title }} setup={setup} onAssigned={onAssigned} />}
            {card?.asks === false && <Note tone="warn">{t.noQuestions}</Note>}
            <More key={asked?.turn} id="tool" inside={builtin ? t.foldTool : t.foldToolCard} open={!!asked}>
                {builtin && (
                    <>
                        <RadioRows
                            legend={t.authTitle(harness.title)}
                            value={auth}
                            disabled={busy !== null}
                            onChange={(next) => act('auth', () => api.setClaudeCode({ auth: next as 'terminal' | 'key' }))}
                            options={[
                                { value: 'terminal', title: t.authTerminal, sub: t.authTerminalSub(harness.title) },
                                { value: 'key', title: t.authKey, sub: t.authKeySub },
                            ]}
                        />
                        {!harness.auth && harness.ready.signedIn === false && <p class="k-sub">{t.authChoose}</p>}
                        {auth === 'key' && (
                            <>
                                <div ref={asked?.field === 'key' ? field : undefined}>
                                    <KeySection label={t.keyApi} mask={{ set: !!harness.keySet }} value={key} onInput={setKey} />
                                </div>
                                {providers.length > 0 && (
                                    <div class="k-set-agent-actions">
                                        {providers.map((provider) => (
                                            <Button key={provider.id} size="sm" disabled={busy !== null} onClick={() => act(`from:${provider.id}`, () => api.setClaudeCode({ keyFrom: provider.id }))}>
                                                {t.keyFrom(provider.title)}
                                            </Button>
                                        ))}
                                    </div>
                                )}
                            </>
                        )}
                    </>
                )}
                <WinSection title={t.factsTitle} group>
                    {facts(harness).map((fact) => (
                        <Row key={fact.title} title={fact.title} sub={fact.value} compact />
                    ))}
                </WinSection>
                {harness.ownSignin && auth === 'terminal' && !signsInHere(harness) && (
                    <OpenSignin id={harness.id} done={harness.ready.signedIn === true} onSigned={() => void readAgain()} />
                )}
                {byHand && <ByHand harness={harness} />}
                <div ref={asked?.field === 'path' ? field : undefined}>
                    <Field label={t.pathLabel} note={t.pathHint}>
                        {(id) => (
                            <Input
                                id={id}
                                autocomplete="off"
                                spellcheck={false}
                                placeholder={card?.program.name ?? t.pathPlaceholder}
                                value={path}
                                onInput={(event) => setPath(event.currentTarget.value)}
                            />
                        )}
                    </Field>
                </div>
                {card?.terms && (
                    <a class="k-link k-sub" href={card.terms} target="_blank" rel="noopener noreferrer">
                        {t.terms(harness.title)}
                    </a>
                )}
            </More>
            {/* Under the fold: it is in sight whether the fold is open or not. */}
            <Problem text={error} />
        </Sheet>
    );
}

/**
 * DuoWave's plugin in the program needs the person: it is older than the one the gateway writes (`pluginOld`, heard from
 * its hooks), or another DuoWave's on this computer (`pluginElsewhere`), and then this one hears no session at all. Said
 * in sight, with what mends it. DuoWave runs the commands, and when it cannot, shows them.
 */
function PluginCare({ harness, onDone }: { harness: HarnessView; onDone: () => void }) {
    const t = tr.connectors;
    const { id, title, pluginOld: old, pluginElsewhere: elsewhere } = harness;
    const [commands, setCommands] = useState<string[] | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const [done, setDone] = useState<string | null>(null);
    const care = elsewhere
        ? { action: 'move' as const, line: t.byHandElsewhereLine, about: t.byHandElsewhereAbout(title), button: t.byHandMove, done: t.byHandMoved(title) }
        : old && { action: 'update' as const, line: t.byHandOldLine, about: t.byHandOld(title, old.heard, old.need), button: t.byHandUpdate, done: t.byHandUpdated(title) };
    if (done)
        return (
            <p class="k-field-note" role="status">
                {done}
            </p>
        );
    if (!care) return null;
    const mend = async () => {
        setBusy(true);
        setProblem(null);
        try {
            const result = await api.sessionPluginRun(id, care.action);
            if (result.done) {
                setDone(care.done);
                onDone();
                return;
            }
            setProblem(result.output ?? null);
        } catch (e) {
            setProblem(problemOf(e));
        } finally {
            setBusy(false);
        }
        // Not done from here: the commands to run by hand.
        try {
            const plugin = await api.sessionPlugin(id);
            setCommands(care.action === 'move' ? [...plugin.remove, ...plugin.install] : plugin.update);
        } catch (e) {
            setProblem(problemOf(e));
        }
    };
    return (
        <>
            <DevState
                title={care.line}
                text={care.about}
                action={
                    !commands && (
                        <DevStateButton busy={busy} onClick={() => void mend()}>
                            {care.button}
                        </DevStateButton>
                    )
                }
            />
            {commands && (
                <>
                    <p class="k-field-note">{t.byHandUpdateByHand}</p>
                    <CopyBlock text={commands.join('\n')} label={care.button} rows={linesOf(commands)} />
                </>
            )}
            <Problem text={problem} />
        </>
    );
}

/**
 * A program whose sessions you begin yourself in the terminal (docs/plans/agent-sessions.md): Claude Code, or one of a
 * catalog card. DuoWave's plugin for it tells DuoWave of them. You put it in yourself with the commands and take it out
 * the same way; `inside` is what is left to do in the program itself. Its update and its move here are `PluginCare`.
 */
function ByHand({ harness }: { harness: HarnessView }) {
    const t = tr.connectors;
    const { id, title } = harness;
    const [plugin, setPlugin] = useState<SessionPluginView | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const show = () => {
        setBusy(true);
        setProblem(null);
        api.sessionPlugin(id)
            .then(setPlugin)
            .catch((e) => setProblem(problemOf(e)))
            .finally(() => setBusy(false));
    };
    return (
        <WinSection title={t.byHandTitle}>
            <p class="k-sub">{t.byHandAbout(title)}</p>
            {!plugin && (
                <div class="k-set-agent-actions">
                    <Button size="sm" busy={busy} onClick={show}>
                        {t.byHandShow}
                    </Button>
                </div>
            )}
            {plugin && (
                <>
                    {plugin.elsewhere && (
                        <p class="k-field-note" role="alert">
                            {t.byHandElsewhere(title, plugin.elsewhere)}
                        </p>
                    )}
                    <p class="k-field-note">{t.byHandInstall}</p>
                    <CopyBlock text={plugin.install.join('\n')} label={t.byHandInstall} rows={linesOf(plugin.install)} />
                    {!!plugin.inside?.length && (
                        <>
                            <p class="k-field-note">{t.byHandInside(title)}</p>
                            <CopyBlock text={plugin.inside.join('\n')} label={t.byHandInside(title)} rows={linesOf(plugin.inside)} />
                        </>
                    )}
                    <p class="k-field-note">{t.byHandRemove}</p>
                    <CopyBlock text={plugin.remove.join('\n')} label={t.byHandRemove} rows={linesOf(plugin.remove)} />
                </>
            )}
            <Problem text={problem} />
        </WinSection>
    );
}
