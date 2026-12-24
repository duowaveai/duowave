// What the connections' windows share (docs/plans/connections.md): a server's state in words, where it and its card come
// from, the fields of a form and «Свой ключ». The page of a service (apppage/connection.tsx), the server's window and the
// windows that add one's own (mcp.tsx), the lists (set/connections.tsx, magicplace/shelves.tsx) take them from here.

import { useEffect, useRef, useState } from 'preact/hooks';

import { McpCardSignIn, McpOwnKey, McpPreset, McpServer, McpServerInput, McpState, McpView, api, problemOf } from '../api';
import { tr } from '../i18n';
import { Field, Input, TextArea, type Tone } from '../kit/parts';
import { usePanel } from '../shell/context';
import { CopyBlock } from './connectors';
import '../kit/areas/set-agent.css';

/** A server's state in words with its tone. */
export function mcpState(state: McpState): { tone: Tone; word: string } {
    const t = tr.mcp;
    switch (state) {
        case 'ready':
            return { tone: 'ok', word: t.stateReady };
        case 'connecting':
            return { tone: 'run', word: t.stateConnecting };
        case 'login':
            return { tone: 'warn', word: t.stateLogin };
        case 'error':
            return { tone: 'danger', word: t.stateError };
        default:
            return { tone: 'off', word: t.stateOff };
    }
}

export const hostOf = (url?: string): string => {
    try {
        return new URL(url ?? '').host;
    } catch {
        return url ?? '';
    }
};

/** Where a server is: the program's command or the address's host; one inside the hub (Microsoft 365) has neither. */
export const whereOf = (server: McpServer): string =>
    server.card?.builtIn ? tr.mcp.aboutBuiltIn : server.transport === 'stdio' ? [server.command, ...(server.args ?? [])].join(' ') : hostOf(server.url);

/**
 * Where a card comes from when it is not built in (docs/plans/connections.md, §9), in the catalog's words: «Подписано
 * DuoWave» for the signed main feed, the publisher of an extra feed, «свой источник» for a source the admin added.
 */
export function cardFrom(card: McpPreset): string | undefined {
    switch (card.source) {
        case 'catalog':
            return card.signed ? tr.catalog.pillSigned : undefined;
        case 'extra':
            return card.publisher || undefined;
        case 'own':
            return tr.catalog.pillOwnSource;
        default:
            return undefined;
    }
}

/** Where a server comes from: its card's source, or «не проверено DuoWave» for a find of the open registry (§3). */
export function serverFrom(server: McpServer, card?: McpPreset): string | undefined {
    if (card) return cardFrom(card);
    return server.source === 'registry' ? tr.mcp.notChecked : undefined;
}

/** The line under a row with where its card comes from, small, under the row's own line. */
export const withFrom = (sub: string, from: string | undefined): preact.ComponentChildren =>
    from ? (
        <>
            {sub}
            <span class="k-row-note">{from}</span>
        </>
    ) : (
        sub
    );

// ─── The hub's cards ──────────────────────────────────────────

export interface McpRead {
    view: McpView | null;
    failed: boolean;
    reread: () => void;
}

/** The hub's cards and servers, read again on every change at the hub. */
export function useMcpView(): McpRead {
    const panel = usePanel();
    const [view, setView] = useState<McpView | null>(null);
    const [failed, setFailed] = useState(false);
    const reread = () =>
        void api.mcp().then(
            (fresh) => {
                setView(fresh);
                setFailed(false);
            },
            () => setFailed(true),
        );
    useEffect(reread, [panel.version]);
    return { view, failed, reread };
}

// ─── The sign-in ──────────────────────────────────────────────

/**
 * Opens the service's own page to sign in. The window opens at once, on the press: one opened later the browser takes
 * for a popup and closes. `there`: no page is needed, a sign-in is kept already.
 */
export async function openSignIn(get: () => Promise<{ url?: string | null }>): Promise<'opened' | 'there'> {
    const page = window.open('about:blank', '_blank');
    try {
        const { url } = await get();
        if (!url) {
            page?.close();
            return 'there';
        }
        if (page) page.location.href = url;
        else window.location.assign(url);
        return 'opened';
    } catch (e) {
        page?.close();
        throw e;
    }
}

// ─── A form ───────────────────────────────────────────────────

/** Values of a step's fields by name. */
export function useValues(initial: Record<string, string> = {}): [(name: string) => string, (name: string, value: string) => void] {
    const [values, setValues] = useState<Record<string, string>>(initial);
    return [(name) => values[name] ?? '', (name, value) => setValues((all) => ({ ...all, [name]: value }))];
}

/** Adding: the request, its busy state and its problem. */
export function useAdd(onAdded: (server?: McpServer) => void): { busy: boolean; error: string | null; submit: (input: McpServerInput) => void } {
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const submit = (input: McpServerInput) => {
        setBusy(true);
        setError(null);
        api.addMcpServer(input)
            .then(onAdded)
            .catch((e) => setError(problemOf(e)))
            .finally(() => setBusy(false));
    };
    return { busy, error, submit };
}

export function TextInput({ label, value, onInput, placeholder, secret, note }: { label: string; value: string; onInput: (value: string) => void; placeholder?: string; secret?: boolean; note?: preact.ComponentChildren }) {
    return (
        <Field label={label} note={note}>
            {(id) => (
                <Input
                    id={id}
                    type={secret ? 'password' : 'text'}
                    autocomplete="off"
                    spellcheck={false}
                    placeholder={placeholder}
                    value={value}
                    onInput={(event) => onInput(event.currentTarget.value)}
                />
            )}
        </Field>
    );
}

export function AreaInput({ label, value, onInput, placeholder, mono }: { label: string; value: string; onInput: (value: string) => void; placeholder?: string; mono?: boolean }) {
    return (
        <Field label={label}>
            {(id) => (
                <TextArea
                    id={id}
                    class={mono ? 'k-set-agent-mono is-text' : undefined}
                    spellcheck={false}
                    placeholder={placeholder}
                    value={value}
                    onInput={(event) => onInput(event.currentTarget.value)}
                />
            )}
        </Field>
    );
}

/** «Свой ключ» to send: the client id, the secret when it was asked and given, the directory when given. */
export const ownKeyOf = (clientId: string, clientSecret: string, tenant = ''): McpOwnKey => ({
    clientId: clientId.trim(),
    ...(clientSecret.trim() ? { clientSecret: clientSecret.trim() } : {}),
    ...(tenant.trim() ? { tenant: tenant.trim() } : {}),
});

/**
 * «Свой ключ» (docs/plans/connections.md, §1 «Sign-in»): the person's own app at the service. What to do, the card's
 * guide (where to make the app, its steps), this hub's return address to paste there, then the app's Client ID, the
 * app's directory where the card asks (Microsoft's tenant, optional) and its Client Secret when asked. `only`: the
 * service lets in no other way. `focus`: opened by a press, the cursor goes into the Client ID.
 */
export function OwnKeyFields({
    guide,
    callback,
    only,
    focus,
    askSecret,
    clientId,
    clientSecret,
    onClientId,
    onClientSecret,
    tenant = '',
    onTenant,
}: {
    guide: McpCardSignIn['ownKey'];
    callback: string;
    only?: boolean;
    focus?: boolean;
    askSecret: boolean;
    clientId: string;
    clientSecret: string;
    onClientId: (value: string) => void;
    onClientSecret: (value: string) => void;
    tenant?: string;
    onTenant?: (value: string) => void;
}) {
    const t = tr.mcp;
    const box = useRef<HTMLDivElement>(null);
    useEffect(() => {
        if (focus) box.current?.querySelector('input')?.focus();
    }, [focus]);
    return (
        <div ref={box} class="k-set-agent-fields">
            <p class="k-sub">{only ? `${t.ownKeyOnly} ${t.ownKeyAbout}` : t.ownKeyAbout}</p>
            {guide && (
                <p class="k-sub">
                    <a class="k-link" href={guide.url} target="_blank" rel="noopener noreferrer">
                        {t.ownKeyWhere}
                    </a>
                </p>
            )}
            {guide && guide.steps.length > 0 && (
                <ol class="k-set-agent-points">
                    {guide.steps.map((step, at) => (
                        <li key={at}>{step}</li>
                    ))}
                </ol>
            )}
            {callback && (
                <div class="k-field">
                    <p class="k-field-label">{t.ownKeyCallback}</p>
                    <CopyBlock text={callback} label={t.ownKeyCallbackLabel} rows={1} />
                </div>
            )}
            <TextInput label={t.clientId} value={clientId} onInput={onClientId} />
            {guide?.tenant && onTenant && <TextInput label={t.ownKeyTenant} note={t.ownKeyTenantNote} value={tenant} onInput={onTenant} />}
            {askSecret && <TextInput label={t.clientSecret} secret value={clientSecret} onInput={onClientSecret} />}
        </div>
    );
}
