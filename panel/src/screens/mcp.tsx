// MCP servers in «Подключения» (docs/plans/one-interface.md, stage 7): a server's window (its tools with switches, the
// server's instruction, the hint to the model, who uses it, its keys, «Опасное») and the windows that add one: a ready
// server of the gateway's set, an own program, an own address, pasted JSON. Laid out as the board `PcWindow`; a step
// of adding is a window from the window with «‹ Добавить сервер MCP». The list is screens/set/connections.tsx. The
// windows of the servers' tools (MCP Apps, docs/plans/mcp-apps.md) have one switch for all servers, «Окна
// MCP-серверов», in that list; a tool with a window shows the addresses its page reaches and those it asks for anew.

import { useEffect, useState } from 'preact/hooks';

import { McpPreset, McpServer, McpServerInput, McpState, McpTool, McpToolWindow, api, can, problemOf } from '../api';
import { CAPABILITIES } from '../capabilities';
import { formatList, tr } from '../i18n';
import { KCode, KGlobe } from '../kit/icons';
import { Button, Chip, ChipButton, DangerRow, Field, Input, Note, Row, Select, State, TextArea, Tile, Toggle, type Tone } from '../kit/parts';
import { ask } from '../ui/confirm';
import { SaveBar, Sheet, type SheetMenuItem, WinSection } from '../ui/sheet';
import { byMode } from '../words';
import { AskSheet } from './ask';
import { ConnectionMark, ConnectionTile, KeySection, Problem } from './connectors';
import '../kit/areas/set-agent.css';

/**
 * «Окна MCP-серверов» (docs/plans/mcp-apps.md, decision 3): one switch for all servers. The servers that are on connect
 * again so their tools say their windows; off, every window closes.
 */
export function McpWindowsRow({ on, onChanged }: { on: boolean; onChanged: (on: boolean) => void }) {
    const t = tr.mcp;
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const set = (next: boolean) => {
        setBusy(true);
        setError(null);
        api.setMcpWindows(next)
            .then((answer) => onChanged(answer.on))
            .catch((e) => setError(problemOf(e)))
            .finally(() => setBusy(false));
    };
    return (
        <Row
            title={t.windowsTitle}
            sub={error ?? t.windowsSub}
            end={<Toggle checked={on} label={t.windowsTitle} disabled={!can('connectors.manage')} busy={busy} onChange={set} />}
        />
    );
}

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

/** «NAME=value» by line into variables; empty lines and lines without the separator are skipped. */
function pairs(text: string, separator: '=' | ':'): Record<string, string> {
    const out: Record<string, string> = {};
    for (const line of text.split('\n')) {
        const at = line.indexOf(separator);
        if (at <= 0) continue;
        out[line.slice(0, at).trim()] = line.slice(at + 1).trim();
    }
    return out;
}

const hostOf = (url?: string): string => {
    try {
        return new URL(url ?? '').host;
    } catch {
        return url ?? '';
    }
};

/** Where a server is: the program's command or the address's host. */
export const whereOf = (server: McpServer): string =>
    server.transport === 'stdio' ? [server.command, ...(server.args ?? [])].join(' ') : hostOf(server.url);

/** A server in a row: its tools when it works, else its trouble or where it is. */
export function serverLine(server: McpServer): string {
    const t = tr.mcp;
    if (server.state !== 'ready') return server.detail ?? whereOf(server);
    const on = server.tools.filter((tool) => tool.on).length;
    const changed = server.tools.filter((tool) => tool.changed).length;
    const parts = [t.toolsSummary(on, server.tools.length)];
    if (changed) parts.push(t.toolsChanged(changed));
    if (server.instructions.text && !server.instructions.approved) parts.push(t.instructionsWait);
    return parts.join('. ');
}

// ─── Adding a server ──────────────────────────────────────────

type Mode = { kind: 'pick' } | { kind: 'preset'; preset: McpPreset } | { kind: 'program' } | { kind: 'address' } | { kind: 'json' };

/**
 * «Добавить сервер MCP»: ready ones with their marks, an own program, an own address, pasted JSON. Opened at a ready
 * server (its «Подключить» in the list), it is that step alone.
 */
export function AddMcpWindows({
    presets,
    start,
    onClose,
    onAdded,
}: {
    presets: McpPreset[];
    start?: McpPreset;
    onClose: () => void;
    onAdded: (server?: McpServer) => void;
}) {
    const t = tr.mcp;
    const [mode, setMode] = useState<Mode>(start ? { kind: 'preset', preset: start } : { kind: 'pick' });
    const back = start ? onClose : () => setMode({ kind: 'pick' });
    const step =
        mode.kind === 'preset' ? (
            <PresetStep preset={mode.preset} onClose={back} onAdded={onAdded} />
        ) : mode.kind === 'program' ? (
            <ProgramStep onClose={back} onAdded={onAdded} />
        ) : mode.kind === 'address' ? (
            <AddressStep onClose={back} onAdded={onAdded} />
        ) : mode.kind === 'json' ? (
            <JsonStep onClose={back} onAdded={onAdded} />
        ) : null;
    if (start) return step;
    return (
        <>
            <Sheet title={t.addTitle} about={t.addAbout} onClose={onClose}>
                {presets.length > 0 && (
                    <WinSection title={t.presetsSection} group>
                        {presets.map((preset) => (
                            <Row
                                key={preset.id}
                                icon={<ConnectionTile brand={preset.brand} title={preset.title} />}
                                title={preset.title}
                                sub={preset.ready ? preset.description : (preset.why ?? preset.description)}
                                onClick={() => setMode({ kind: 'preset', preset })}
                            />
                        ))}
                    </WinSection>
                )}
                <WinSection title={t.ownSection} group>
                    <Row
                        icon={
                            <Tile round>
                                <KCode size={16} />
                            </Tile>
                        }
                        title={t.ownProgram}
                        sub={t.ownProgramText}
                        onClick={() => setMode({ kind: 'program' })}
                    />
                    <Row
                        icon={
                            <Tile round>
                                <KGlobe size={16} />
                            </Tile>
                        }
                        title={t.ownAddress}
                        sub={t.ownAddressText}
                        onClick={() => setMode({ kind: 'address' })}
                    />
                    <Row icon={<ConnectionTile title="{ }" />} title={t.pasteJson} sub={t.pasteJsonText} onClick={() => setMode({ kind: 'json' })} />
                </WinSection>
            </Sheet>
            {step}
        </>
    );
}

/** Values of a step's fields by name. */
function useValues(initial: Record<string, string> = {}): [(name: string) => string, (name: string, value: string) => void] {
    const [values, setValues] = useState<Record<string, string>>(initial);
    return [(name) => values[name] ?? '', (name, value) => setValues((all) => ({ ...all, [name]: value }))];
}

/** Adding: the request, its busy state and its problem. */
function useAdd(onAdded: (server?: McpServer) => void): { busy: boolean; error: string | null; submit: (input: McpServerInput) => void } {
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

/** The dark button at the bottom of a step: one, on the right. */
function StepButton({ label, busy, ready, onClick }: { label: string; busy: boolean; ready: boolean; onClick: () => void }) {
    return (
        <>
            <span class="k-win-grow" />
            <Button kind="dark" busy={busy} disabled={!ready} onClick={onClick}>
                {busy ? tr.mcp.connecting : label}
            </Button>
        </>
    );
}

function TextInput({ label, value, onInput, placeholder, secret, note }: { label: string; value: string; onInput: (value: string) => void; placeholder?: string; secret?: boolean; note?: preact.ComponentChildren }) {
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

function AreaInput({ label, value, onInput, placeholder, mono }: { label: string; value: string; onInput: (value: string) => void; placeholder?: string; mono?: boolean }) {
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

function PresetStep({ preset, onClose, onAdded }: { preset: McpPreset; onClose: () => void; onAdded: (server?: McpServer) => void }) {
    const t = tr.mcp;
    const [value, set] = useValues({ note: preset.note ?? '' });
    const { busy, error, submit } = useAdd(onAdded);
    const needsUrl = !preset.ready;
    const missing = preset.fields.some((entry) => entry.secret && !value(entry.name).trim()) || (needsUrl && !value('url').trim());
    const go = () =>
        submit({
            preset: preset.id,
            ...(needsUrl ? { url: value('url').trim() } : {}),
            env: Object.fromEntries(preset.fields.filter((entry) => entry.name !== 'token').map((entry) => [entry.name, value(entry.name).trim()])),
            ...(preset.fields.some((entry) => entry.name === 'token') ? { token: value('token').trim() } : {}),
            note: value('note'),
        });
    return (
        <Sheet
            title={preset.title}
            about={preset.transport === 'stdio' ? t.aboutProgramMac : preset.outside ? t.aboutServerInternet : t.aboutServerAddress}
            icon={<ConnectionMark brand={preset.brand} title={preset.title} large />}
            onClose={onClose}
            footer={<StepButton label={t.connect} busy={busy} ready={!missing} onClick={go} />}
        >
            <p class="k-lead">{preset.description}</p>
            {!preset.ready && preset.why && <Note tone="warn">{preset.why}</Note>}
            {preset.id === 'homeassistant' && <Note>{t.haSetup}</Note>}
            {needsUrl && <TextInput label={t.haAddress} placeholder="http://homeassistant.local:8123" value={value('url')} onInput={(next) => set('url', next)} />}
            {preset.fields.map((entry) => (
                <TextInput
                    key={entry.name}
                    label={entry.title}
                    secret={entry.secret}
                    placeholder={entry.placeholder}
                    value={value(entry.name)}
                    onInput={(next) => set(entry.name, next)}
                    note={
                        entry.url && (
                            <a class="k-link" href={entry.url} target="_blank" rel="noopener noreferrer">
                                {t.whereToGet}
                            </a>
                        )
                    }
                />
            ))}
            {preset.auth === 'oauth' && <p class="k-sub">{t.oauthNote}</p>}
            {preset.install && <p class="k-sub">{t.firstRunDownload(preset.install.package, preset.install.runner)}</p>}
            <AreaInput label={t.modelNoteField} value={value('note')} onInput={(next) => set('note', next)} />
            <p class="k-small">{t.secretsNote}</p>
            <Problem text={error} />
        </Sheet>
    );
}

function ProgramStep({ onClose, onAdded }: { onClose: () => void; onAdded: (server?: McpServer) => void }) {
    const t = tr.mcp;
    const [value, set] = useValues();
    const { busy, error, submit } = useAdd(onAdded);
    const go = () =>
        submit({
            transport: 'stdio',
            title: value('title').trim() || undefined,
            command: value('command').trim(),
            args: value('args').trim(),
            env: pairs(value('env'), '='),
        });
    return (
        <Sheet
            title={t.ownProgram}
            about={t.programAbout}
            icon={<KCode size={22} />}
            onClose={onClose}
            footer={<StepButton label={t.connect} busy={busy} ready={!!value('command').trim()} onClick={go} />}
        >
            <Note tone="warn">{t.programWarning}</Note>
            <TextInput label={t.fieldName} placeholder={t.programNamePlaceholder} value={value('title')} onInput={(next) => set('title', next)} />
            <TextInput label={t.fieldCommand} placeholder="npx" value={value('command')} onInput={(next) => set('command', next)} />
            <TextInput label={t.fieldArgs} placeholder="-y @modelcontextprotocol/server-filesystem /Users/…" value={value('args')} onInput={(next) => set('args', next)} />
            <AreaInput label={t.fieldEnv} placeholder="API_KEY=…" mono value={value('env')} onInput={(next) => set('env', next)} />
            <Problem text={error} />
        </Sheet>
    );
}

function AddressStep({ onClose, onAdded }: { onClose: () => void; onAdded: (server?: McpServer) => void }) {
    const t = tr.mcp;
    const [value, set] = useValues({ auth: 'none' });
    const { busy, error, submit } = useAdd(onAdded);
    const auth = (value('auth') || 'none') as 'none' | 'token' | 'oauth';
    const ready = !!value('url').trim() && (auth !== 'token' || !!value('token').trim());
    const go = () =>
        submit({
            transport: 'http',
            title: value('title').trim() || undefined,
            url: value('url').trim(),
            auth,
            ...(auth === 'token' ? { token: value('token').trim() } : {}),
            headers: pairs(value('headers'), ':'),
        });
    return (
        <Sheet
            title={t.ownAddress}
            about={t.addressAbout}
            icon={<KGlobe size={22} />}
            onClose={onClose}
            footer={<StepButton label={t.connect} busy={busy} ready={ready} onClick={go} />}
        >
            <TextInput label={t.fieldName} placeholder={t.addressNamePlaceholder} value={value('title')} onInput={(next) => set('title', next)} />
            <TextInput label={t.fieldAddress} placeholder="https://example.org/mcp" value={value('url')} onInput={(next) => set('url', next)} />
            <Field label={t.fieldLogin}>
                {(id) => (
                    <Select id={id} value={auth} onChange={(event) => set('auth', event.currentTarget.value)}>
                        <option value="none">{t.authNone}</option>
                        <option value="token">{t.authToken}</option>
                        <option value="oauth">{t.authOauth}</option>
                    </Select>
                )}
            </Field>
            {auth === 'token' && <TextInput label={t.fieldToken} secret value={value('token')} onInput={(next) => set('token', next)} />}
            <AreaInput label={t.fieldHeaders} placeholder="X-Api-Key: …" mono value={value('headers')} onInput={(next) => set('headers', next)} />
            <Problem text={error} />
        </Sheet>
    );
}

/** Pasted JSON: parsed and added at once. «Готово» opens the first added server; nothing added, the cross closes. */
function JsonStep({ onClose, onAdded }: { onClose: () => void; onAdded: (server?: McpServer) => void }) {
    const t = tr.mcp;
    const [json, setJson] = useState('');
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [imported, setImported] = useState<{ added: McpServer[]; problems: string[] } | null>(null);
    const parse = () => {
        setBusy(true);
        setError(null);
        api.importMcp(json)
            .then(setImported)
            .catch((e) => setError(problemOf(e)))
            .finally(() => setBusy(false));
    };
    return (
        <Sheet
            title={t.jsonTitle}
            about={t.jsonAbout}
            icon={<ConnectionMark title="{ }" large />}
            onClose={onClose}
            footer={
                imported ? (
                    imported.added.length > 0 ? (
                        <>
                            <span class="k-win-grow" />
                            <Button kind="dark" onClick={() => onAdded(imported.added[0])}>
                                {t.done}
                            </Button>
                        </>
                    ) : undefined
                ) : (
                    <StepButton label={t.parseAndAdd} busy={busy} ready={!!json.trim()} onClick={parse} />
                )
            }
        >
            {!imported && <AreaInput label="JSON" mono placeholder='{"mcpServers": {"name": {"command": "npx", "args": ["-y", "…"]}}}' value={json} onInput={setJson} />}
            {imported && (
                <>
                    <p class="k-lead" role="status">
                        {imported.added.length ? t.importedAdded(imported.added.map((server) => server.title).join(', ')) : t.importedNothing}{' '}
                        {imported.added.length > 0 && t.importedToolsOff}
                    </p>
                    {imported.problems.map((problem) => (
                        <Note key={problem} tone="warn">
                            {problem}
                        </Note>
                    ))}
                </>
            )}
            <Problem text={error} />
        </Sheet>
    );
}

// ─── A server's window ────────────────────────────────────────

type ServerTab = 'tools' | 'settings';

/**
 * A server's window: the head says its state, where it is and its version. «Инструменты»: the sign-in, the server's
 * instruction, the tools with switches. «Настройки»: the hint to the model and the keys (they wait for «Сохранить»),
 * who uses it, «Опасное». Turning a stopped one on and signing in are the dark button at the bottom; reconnecting,
 * signing in again and «Спросить ИИ» are behind «⋯».
 */
export function McpServerWindow({ server, onClose, onChanged }: { server: McpServer; onClose: () => void; onChanged: (fresh?: McpServer) => void }) {
    const t = tr.mcp;
    const mayManage = can('connectors.manage');
    const [tab, setTab] = useState<ServerTab>('tools');
    const [busy, setBusy] = useState<string | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [note, setNote] = useState(server.note);
    const [secretDraft, setSecretDraft] = useState<Record<string, string>>({});
    const [trying, setTrying] = useState<string | null>(null);
    const [args, setArgs] = useState('{}');
    const [tried, setTried] = useState<{ tool: string; content: string; isError: boolean; ms: number } | null>(null);
    const [asking, setAsking] = useState(false);
    /** The sign-in began: the service's page is open in a new window; from a phone its address comes back here. */
    const [loginOpen, setLoginOpen] = useState(false);
    // The sign-in goes on in the browser (the app's window shows only the panel, docs/plans/onboarding-computer.md, part
    // K): while it is open, the server is read again by itself, so the end of the sign-in shows here.
    useEffect(() => {
        if (!loginOpen) return;
        const timer = window.setInterval(onChanged, 3000);
        const stop = window.setTimeout(() => window.clearInterval(timer), 180_000);
        return () => {
            window.clearInterval(timer);
            window.clearTimeout(stop);
        };
    }, [loginOpen]);
    const [returned, setReturned] = useState('');
    const [notice, setNotice] = useState<string | null>(null);

    const login = async () => {
        setBusy('login');
        setError(null);
        setNotice(null);
        // The window opens at once, on the press: one opened later the browser takes for a popup and closes.
        const page = window.open('about:blank', '_blank');
        try {
            const result = await api.loginMcp(server.id);
            if (result.url) {
                if (page) page.location.href = result.url;
                else window.location.assign(result.url);
                setLoginOpen(true);
            } else {
                page?.close();
                setNotice(t.loginExists);
                onChanged();
            }
        } catch (e) {
            page?.close();
            setError(problemOf(e));
        } finally {
            setBusy(null);
        }
    };

    const finishLogin = async () => {
        setBusy('finish');
        setError(null);
        try {
            const done = await api.completeMcpLogin(returned.trim());
            setNotice(t.loginDone(done.title));
            setLoginOpen(false);
            setReturned('');
            onChanged();
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(null);
        }
    };

    const act = async (key: string, work: () => Promise<McpServer | void>) => {
        setBusy(key);
        setError(null);
        try {
            const fresh = await work();
            onChanged(fresh || undefined);
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(null);
        }
    };

    const tryTool = async (tool: McpTool) => {
        let parsed: Record<string, unknown>;
        try {
            parsed = JSON.parse(args || '{}');
        } catch {
            setError(t.argsNotJson);
            return;
        }
        setBusy(`try:${tool.name}`);
        setError(null);
        try {
            setTried({ tool: tool.name, ...(await api.tryMcpTool(server.id, tool.name, parsed)) });
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(null);
        }
    };

    const remove = async () => {
        const yes = await ask({ title: t.removeTitle(server.title), text: t.removeText, ok: t.removeOk, danger: true });
        if (!yes) return;
        void act('remove', async () => {
            await api.removeMcpServer(server.id);
            onClose();
        });
    };

    const capabilities = CAPABILITIES.filter((entry) => ['smart_home', 'reminders', 'news', 'weather', 'calls', 'account', 'music'].includes(entry.name));
    const oauth = server.auth === 'oauth' && mayManage;
    const toolsOn = server.tools.filter((tool) => tool.on).length;
    // What waits for «Сохранить»: the hint to the model and the new values of keys.
    const secretChange: McpServerInput = {};
    for (const secret of server.secrets) {
        const value = (secretDraft[`${secret.kind}:${secret.name}`] ?? '').trim();
        if (!value) continue;
        if (secret.kind === 'token') secretChange.token = value;
        else if (secret.kind === 'env') secretChange.env = { ...secretChange.env, [secret.name]: value };
        else secretChange.headers = { ...secretChange.headers, [secret.name]: value };
    }
    const noteDirty = mayManage && note !== server.note;
    const dirty = noteDirty || Object.keys(secretChange).length > 0;
    const save = () =>
        void act('save', async () => {
            const fresh = await api.updateMcpServer(server.id, { ...(noteDirty ? { note } : {}), ...secretChange });
            setSecretDraft({});
            return fresh;
        });
    const state = mcpState(server.state);

    const tabs = [
        { id: 'tools' as const, label: t.tools },
        { id: 'settings' as const, label: t.settings },
    ];
    const menu: SheetMenuItem[] = [
        ...(mayManage ? [{ label: t.reconnect, disabled: busy !== null, act: () => void act('reconnect', () => api.reconnectMcp(server.id)) }] : []),
        ...(oauth && server.state !== 'login' ? [{ label: t.loginAgain, disabled: busy !== null, act: () => void login() }] : []),
        ...(can('mcp.use') ? [{ label: tr.ask.title, act: () => setAsking(true) }] : []),
    ];

    // The bottom bar: what waits for «Сохранить» on «Настройки»; else signing in or turning on, when needed.
    const footer =
        tab === 'settings' && (dirty || busy === 'save') ? (
            <SaveBar dirty={dirty} busy={busy === 'save'} what={t.unsaved} onRevert={() => (setNote(server.note), setSecretDraft({}))} onSave={save} />
        ) : oauth && server.state === 'login' ? (
            <>
                <span class="k-win-grow" />
                <Button kind="dark" busy={busy === 'login'} disabled={busy !== null && busy !== 'login'} onClick={() => void login()}>
                    {t.login}
                </Button>
            </>
        ) : mayManage && !server.enabled ? (
            <>
                <span class="k-win-grow" />
                <Button kind="dark" busy={busy === 'enabled'} disabled={busy !== null && busy !== 'enabled'} onClick={() => void act('enabled', () => api.updateMcpServer(server.id, { enabled: true }))}>
                    {t.enable}
                </Button>
            </>
        ) : undefined;

    return (
        <>
            <Sheet
                title={server.title}
                about={whereOf(server)}
                meta={
                    <>
                        <State tone={state.tone}>{state.word}</State>
                        <Chip tone={server.cloud ? 'warn' : 'ok'}>{server.cloud ? t.viaInternet : t.atHome}</Chip>
                        {server.server && <Chip>{t.versionBadge(server.server.name, server.server.version)}</Chip>}
                    </>
                }
                icon={<ConnectionMark brand={server.brand} title={server.title} large />}
                menu={menu}
                tabs={tabs}
                tab={tab}
                onTab={setTab}
                onClose={onClose}
                footer={footer}
            >
                <Problem text={error} />
                {tab === 'tools' && (
                    <>
                        {server.detail && server.state !== 'ready' && (
                            <Note tone={server.state === 'error' ? 'danger' : 'warn'}>
                                <span role="status">{server.state === 'login' ? (oauth ? `${t.needLogin} ${t.loginByYou}` : t.needLogin) : server.detail}</span>
                            </Note>
                        )}
                        {server.state === 'error' && server.log.length > 0 && <pre class="k-set-agent-mono">{server.log.join('\n')}</pre>}
                        {oauth && loginOpen && (
                            <form
                                class="k-set-agent-fields"
                                onSubmit={(event) => {
                                    event.preventDefault();
                                    void finishLogin();
                                }}
                            >
                                <Field label={t.returnedLabel} note={t.loginPhoneNote}>
                                    {(id) => (
                                        <Input
                                            id={id}
                                            placeholder="http://localhost/api/v1/mcp/oauth/callback?code=…"
                                            value={returned}
                                            onInput={(event) => setReturned(event.currentTarget.value)}
                                        />
                                    )}
                                </Field>
                                <div class="k-set-agent-actions">
                                    <Button type="submit" busy={busy === 'finish'} disabled={!returned.trim()}>
                                        {t.finishLogin}
                                    </Button>
                                </div>
                            </form>
                        )}
                        {oauth && notice && (
                            <Note>
                                <span role="status">{notice}</span>
                            </Note>
                        )}
                        {server.instructions.text && (
                            <WinSection
                                title={t.instructionsTitle}
                                aside={server.instructions.approved ? <Chip tone="ok">{t.inPrompt}</Chip> : <Chip tone="warn">{t.awaitsApproval}</Chip>}
                                group
                            >
                                <div class="k-set-agent-tool">
                                    <p class="k-set-agent-mono is-text k-set-agent-instructions">{server.instructions.text}</p>
                                    {mayManage && !server.instructions.approved && (
                                        <div class="k-set-agent-actions">
                                            <Button size="sm" busy={busy === 'approve'} onClick={() => void act('approve', () => api.approveMcpInstructions(server.id))}>
                                                {t.approve}
                                            </Button>
                                        </div>
                                    )}
                                </div>
                            </WinSection>
                        )}
                        {server.tools.length > 0 && (
                            <WinSection title={t.tools} aside={t.toolsSummary(toolsOn, server.tools.length)} group>
                                {server.tools.map((tool) => (
                                    <ToolBlock
                                        key={tool.name}
                                        tool={tool}
                                        mayManage={mayManage}
                                        ready={server.state === 'ready'}
                                        busy={busy}
                                        trying={trying === tool.name}
                                        args={args}
                                        tried={tried?.tool === tool.name ? tried : null}
                                        onSet={(key, change) => void act(key, () => api.setMcpTool(server.id, tool.name, change))}
                                        onTry={() => {
                                            setTrying(trying === tool.name ? null : tool.name);
                                            setTried(null);
                                            setArgs('{}');
                                        }}
                                        onArgs={setArgs}
                                        onCall={() => void tryTool(tool)}
                                    />
                                ))}
                            </WinSection>
                        )}
                    </>
                )}

                {tab === 'settings' && (
                    <>
                        <Field label={t.modelNote}>
                            {(id) => (
                                <TextArea id={id} placeholder={t.modelNotePlaceholder} disabled={!mayManage} value={note} onInput={(event) => setNote(event.currentTarget.value)} />
                            )}
                        </Field>
                        {mayManage && (
                            <WinSection title={t.whoUses} group>
                                {(
                                    [
                                        ['voice', t.voiceAllowed, byMode(t.voiceAllowedSpeaker, t.voiceAllowedMic), server.voice],
                                        ['adminOnly', t.adminOnly, t.adminOnlySub, server.adminOnly],
                                        ['outside', t.outsideAnswers, t.outsideAnswersSub, server.outside],
                                        ['agents', t.agentsAllowed, t.agentsAllowedSub, server.agents],
                                        // Older gateways send no `apps`: the switch reads off until they do.
                                        ['apps', t.appsAllowed, t.appsAllowedSub, server.apps === true],
                                    ] as const
                                ).map(([key, title, sub, on]) => (
                                    <Row
                                        key={key}
                                        title={title}
                                        sub={sub}
                                        end={<Toggle checked={on} label={title} busy={busy === key} onChange={(next) => void act(key, () => api.updateMcpServer(server.id, { [key]: next }))} />}
                                    />
                                ))}
                                <Row
                                    title={byMode(t.isCapabilitySpeaker, t.isCapabilityOwn)}
                                    sub={t.capabilitySub}
                                    end={
                                        <Select
                                            class="k-set-agent-select"
                                            aria-label={byMode(t.isCapabilitySpeaker, t.isCapabilityOwn)}
                                            value={server.capability ?? ''}
                                            disabled={busy === 'capability'}
                                            onChange={(event) => {
                                                const capability = event.currentTarget.value || null;
                                                void act('capability', () => api.updateMcpServer(server.id, { capability }));
                                            }}
                                        >
                                            <option value="">{t.none}</option>
                                            {capabilities.map((entry) => (
                                                <option key={entry.name} value={entry.name}>
                                                    {entry.title}
                                                </option>
                                            ))}
                                        </Select>
                                    }
                                />
                            </WinSection>
                        )}
                        {mayManage &&
                            server.secrets.map((secret) => {
                                const key = `${secret.kind}:${secret.name}`;
                                return (
                                    <KeySection
                                        key={key}
                                        label={secret.kind === 'token' ? t.fieldToken : secret.name}
                                        mask={{ set: secret.set, hint: secret.hint }}
                                        value={secretDraft[key] ?? ''}
                                        onInput={(value) => setSecretDraft((all) => ({ ...all, [key]: value }))}
                                    />
                                );
                            })}
                        {mayManage && server.secrets.length > 0 && <p class="k-small">{t.secretsNote}</p>}
                        {mayManage && (
                            <WinSection title={tr.ui.danger} group>
                                {server.enabled && (
                                    <DangerRow disabled={busy !== null} onClick={() => void act('enabled', () => api.updateMcpServer(server.id, { enabled: false }))}>
                                        {t.disable}
                                    </DangerRow>
                                )}
                                <DangerRow disabled={busy !== null} onClick={() => void remove()}>
                                    {t.remove}
                                </DangerRow>
                            </WinSection>
                        )}
                    </>
                )}
            </Sheet>
            {asking && <AskSheet onClose={() => setAsking(false)} />}
        </>
    );
}

/**
 * A tool's window: the addresses its page reaches, and those it asks for anew. A tool that is off approves what its
 * page declares when it is turned on; one that is on (or only for windows) shows the new ones and «Разрешить адреса».
 */
function ToolWindow({ shown, approves, mayApprove, busy, onApprove }: { shown: McpToolWindow; approves: boolean; mayApprove: boolean; busy: boolean; onApprove: () => void }) {
    const t = tr.mcp;
    if (!shown.read) return <p class="k-field-note">{t.windowNotRead}</p>;
    const reach = approves ? shown.domains.filter((domain) => shown.approved.includes(domain)) : shown.domains;
    const asked = approves ? shown.domains.filter((domain) => !shown.approved.includes(domain)) : [];
    return (
        <>
            {reach.length > 0 ? (
                <p class="k-field-note">{t.windowAddresses(formatList(reach))}</p>
            ) : (
                asked.length === 0 && <p class="k-field-note">{t.windowNoAddresses}</p>
            )}
            {asked.length > 0 && (
                <Note tone="warn">
                    <span role="status">{t.windowAsked(formatList(asked))}</span>
                </Note>
            )}
            {asked.length > 0 && mayApprove && (
                <div class="k-set-agent-actions">
                    <Button size="sm" busy={busy} onClick={onApprove}>
                        {t.windowApprove}
                    </Button>
                </div>
            )}
        </>
    );
}

/** One tool of a server: its switch, what it does, its marks and its buttons, and the try with arguments. */
function ToolBlock({
    tool,
    mayManage,
    ready,
    busy,
    trying,
    args,
    tried,
    onSet,
    onTry,
    onArgs,
    onCall,
}: {
    tool: McpTool;
    mayManage: boolean;
    ready: boolean;
    busy: string | null;
    trying: boolean;
    args: string;
    tried: { content: string; isError: boolean; ms: number } | null;
    onSet: (key: string, change: { on?: boolean; background?: boolean; paid?: boolean; domains?: true }) => void;
    onTry: () => void;
    onArgs: (value: string) => void;
    onCall: () => void;
}) {
    const t = tr.mcp;
    return (
        <div class="k-set-agent-tool">
            <div class="k-set-agent-tool-top">
                <span class="k-row-main">
                    <span class="k-row-t">{tool.title}</span>
                    <span class="k-row-s">{tool.description || tool.name}</span>
                </span>
                {/* A tool only for its server's windows is never the model's: nothing to turn on. */}
                {!tool.appOnly && (
                    <Toggle checked={tool.on} label={tool.title} disabled={!mayManage || !ready} busy={busy === `tool:${tool.name}`} onChange={(on) => onSet(`tool:${tool.name}`, { on })} />
                )}
            </div>
            <div class="k-set-agent-tags">
                {tool.readOnly ? <Chip>{t.readOnly}</Chip> : <Chip tone="warn">{t.changesData}</Chip>}
                {tool.openWorld && <Chip tone="warn">{t.goesOnline}</Chip>}
                {tool.background && <Chip tone="ok">{t.inBackground}</Chip>}
                {tool.paid && <Chip tone="warn">{t.paidRun}</Chip>}
                {tool.window && <Chip>{t.withWindow}</Chip>}
                {tool.appOnly && <Chip>{t.windowOnly}</Chip>}
            </div>
            {tool.window && (
                <ToolWindow
                    shown={tool.window}
                    approves={tool.on || tool.appOnly}
                    mayApprove={mayManage && ready}
                    busy={busy === `domains:${tool.name}`}
                    onApprove={() => onSet(`domains:${tool.name}`, { domains: true })}
                />
            )}
            {tool.changed && (
                <p class="k-field-note" role="status">
                    {t.descriptionChanged}
                </p>
            )}
            {mayManage && ready && (
                <div class="k-set-agent-actions" title={t.backgroundHint}>
                    <ChipButton filter selected={tool.background} disabled={busy === `bg:${tool.name}`} onClick={() => onSet(`bg:${tool.name}`, { background: !tool.background })}>
                        {t.background}
                    </ChipButton>
                    <ChipButton filter selected={tool.paid} disabled={busy === `paid:${tool.name}`} onClick={() => onSet(`paid:${tool.name}`, { paid: !tool.paid })}>
                        {t.paid}
                    </ChipButton>
                    <Button kind="ghost" size="sm" aria-expanded={trying} onClick={onTry}>
                        {trying ? t.hide : t.tryIt}
                    </Button>
                </div>
            )}
            {trying && (
                <div class="k-set-agent-try">
                    <TextArea aria-label={t.argsLabel(tool.title)} spellcheck={false} value={args} onInput={(event) => onArgs(event.currentTarget.value)} />
                    <div class="k-set-agent-actions">
                        <Button size="sm" busy={busy === `try:${tool.name}`} onClick={onCall}>
                            {t.call}
                        </Button>
                    </div>
                    {tried && (
                        <p class={`k-set-agent-mono ${tried.isError ? 'is-error' : 'is-text'}`} role="status">
                            {t.triedResult(tried.isError, tried.ms, tried.content)}
                        </p>
                    )}
                </div>
            )}
        </div>
    );
}
