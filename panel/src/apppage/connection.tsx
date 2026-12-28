// The page of a service the home connects to (docs/plans/app-windows.md, stage 6): what agents get from it, how one
// signs in, its steps for a key of one's own right on the page, and one press that connects it and opens the sign-in.
// Once it is connected the same page says whether it works, whether agents may use it, what one can ask for and what it
// asks before. What is rarely needed stands in the folds at the end (docs/plans/settings-simple.md): before, a key of
// one's own, the hint to the model and «О подключении»; after, «О подключении» and «Инструменты и доступ», the server's
// window (screens/mcp.tsx) with the tools one by one, who else may use it, the keys, the hint and the sign-in anew.

import type { ComponentChildren } from 'preact';
import { useEffect, useRef, useState } from 'preact/hooks';

import { type McpPreset, type McpServer, type McpServerInput, type McpView, api, can, problemOf } from '../api';
import { formatDate, tr } from '../i18n';
import { KAgent, KCloud, KComputer, KDownload, KHome, KInfo, KKey, KLock, KPower, KShield, KShieldCheck, KSliders, KText, KTrash, KUser } from '../kit/icons';
import { Button, Input, Note, Row, RowGroup, Toggle } from '../kit/parts';
import { ConnectionMark } from '../screens/connectors';
import { McpServerWindow, windowsWait } from '../screens/mcp';
import { AreaInput, TextInput, cardFrom, hostOf, mcpState, openSignIn, ownKeyOf, serverFrom, useValues, whereOf } from '../screens/mcp-parts';
import { usePanel } from '../shell/context';
import { ask } from '../ui/confirm';
import { ActRow, Beside, CopyLine, Facts, Fold, Folds, Line, Part, Table, useFolds, type Fact } from './parts';
import { Frame, type Main } from './shared';
import { splitText } from './text';

/** How many of its tools the page names; the rest is «И ещё N». */
const NAMED = 6;

/** Its tools as words: the ones on, without those only its own windows call. */
const shownTools = (server: McpServer) => server.tools.filter((tool) => tool.on && !tool.appOnly);

const POLL_MS = 3000;
/** A sign-in left open in the browser is waited for this long. */
const SIGN_IN_MS = 180_000;

export function ConnectionPage({
    card: shown,
    server: given,
    callback: knownCallback = '',
    onClose,
    onAdded,
    onChanged,
}: {
    /** A card of the hub's list; a server added by hand has none. */
    card?: McpPreset | null;
    server?: McpServer | null;
    /** This hub's OAuth return address, for a key of one's own. */
    callback?: string;
    onClose: () => void;
    /** It was connected here: whoever opened the page reads its list again; the page stays. */
    onAdded?: (server: McpServer) => void;
    onChanged?: (fresh?: McpServer) => void;
}) {
    const t = tr.appPage;
    const m = tr.mcp;
    const h = tr.hub;
    const panel = usePanel();
    const folds = useFolds();
    const mayManage = can('connectors.manage');
    const [view, setView] = useState<McpView | null>(null);
    /** What this page connected itself: it is told of its end, and stands here before the list is read again. */
    const [added, setAdded] = useState<McpServer | null>(null);
    const [signing, setSigning] = useState(false);
    const [busy, setBusy] = useState<string | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [returned, setReturned] = useState('');
    const [more, setMore] = useState(false);
    const [value, set] = useValues({ note: shown?.note ?? '' });
    const alive = useRef(true);
    useEffect(() => () => void (alive.current = false), []);
    /** The one connected here, and whether the hub's list has had it: once it leaves the list, it is gone from the page. */
    const mine = useRef<{ id: string; listed: boolean } | null>(null);

    const read = (): Promise<void> =>
        api
            .mcp()
            .then((fresh) => {
                if (!alive.current) return;
                setView(fresh);
                if (!mine.current) return;
                if (fresh.servers.some((one) => one.id === mine.current?.id)) mine.current.listed = true;
                else if (mine.current.listed) {
                    mine.current = null;
                    setAdded(null);
                }
            })
            .catch(() => undefined);
    useEffect(() => void read(), [panel.version]);
    const id = given?.id ?? added?.id;
    const found = view?.servers.find((one) => (id ? one.id === id : !!shown && one.preset === shown.id)) ?? null;
    const server = found ?? added ?? (view ? null : (given ?? null));
    const card = server?.card ?? view?.presets.find((one) => one.id === (shown?.id ?? server?.preset)) ?? shown ?? null;
    const callback = view?.callback ?? knownCallback;
    const title = server?.title ?? card?.title ?? '';

    // The sign-in and the first connect go on by themselves: the server is read again until they end.
    const waiting = signing || server?.state === 'connecting';
    useEffect(() => {
        if (!waiting) return;
        const timer = window.setInterval(() => void read(), POLL_MS);
        const stop = window.setTimeout(() => {
            window.clearInterval(timer);
            setSigning(false);
        }, SIGN_IN_MS);
        return () => {
            window.clearInterval(timer);
            window.clearTimeout(stop);
        };
    }, [waiting]);
    useEffect(() => {
        if (server?.state === 'ready') setSigning(false);
        if (found) onChanged?.(found);
    }, [server?.state]);

    const act = async (what: string, action: () => Promise<McpServer | void>): Promise<void> => {
        setBusy(what);
        setError(null);
        try {
            const fresh = await action();
            if (fresh) setAdded((was) => (was?.id === fresh.id ? fresh : was));
            onChanged?.(fresh || undefined);
        } catch (e) {
            if (alive.current) setError(problemOf(e));
        } finally {
            if (alive.current) setBusy(null);
            void read();
        }
    };
    /** The service's page opens on the press itself; the end of the sign-in shows here. */
    const signIn = (get: () => Promise<{ url?: string | null }>): Promise<void> =>
        act('login', async () => {
            if ((await openSignIn(get)) === 'opened') setSigning(true);
        });

    // ── Before ──
    /** The person's own address at the service, or of the server they run (docs/plans/connections.md, the seventh wave). */
    const asked = card?.address;
    const needsUrl = !!card && !card.ready && !asked;
    const guide = card?.auth === 'oauth' ? (card.signIn?.ownKey ?? null) : null;
    // Where no other way signs in, the steps for a key of one's own stand on the page; else they are folded, for
    // companies that keep their own app at the service.
    const keyOnly = server ? server.auth === 'oauth' && server.signIn === 'needs_own_key' && !server.ownKey : !!guide && !card?.signIn.self && !card?.signIn.ours && !card?.signIn.exchange;
    const withKey = keyOnly || (!server && !!value('clientId').trim());
    const keyMissing = withKey && (!value('clientId').trim() || (!!guide?.secret && !value('clientSecret').trim()));
    const fields = card?.fields ?? [];
    const asks = !server && (needsUrl || !!asked || fields.length > 0);
    const form = asks || keyOnly;
    const missing = keyMissing || (!server && (((needsUrl || !!asked) && !value('url').trim()) || fields.some((field) => field.secret && !value(field.name).trim())));
    const ownKey = () => ownKeyOf(value('clientId'), value('clientSecret'), guide?.tenant ? value('tenant') : '');
    const add = async (): Promise<McpServer> => {
        const input: McpServerInput = {
            preset: card!.id,
            ...(needsUrl || asked ? { url: value('url').trim() } : {}),
            env: Object.fromEntries(fields.filter((field) => field.name !== 'token').map((field) => [field.name, value(field.name).trim()])),
            ...(fields.some((field) => field.name === 'token') ? { token: value('token').trim() } : {}),
            ...(withKey ? { ownKey: ownKey() } : {}),
            note: value('note'),
        };
        const fresh = await api.addMcpServer(input);
        mine.current = { id: fresh.id, listed: false };
        setAdded(fresh);
        onAdded?.(fresh);
        return fresh;
    };
    const connect = (): void => {
        if (!card) return;
        if (card.auth === 'oauth') void signIn(async () => api.loginMcp((await add()).id));
        else void act('add', add);
    };
    const login = (again = false): void => {
        if (!server) return;
        void signIn(async () => {
            if (keyOnly) await api.setMcpOwnKey(server.id, ownKey());
            return api.loginMcp(server.id, again);
        });
    };
    const oauth = (server ?? card)?.auth === 'oauth';
    const going = busy === 'login' || busy === 'add';
    const connectLabel = oauth ? t.signInWith(title) : tr.magicplace.connect;
    const short = oauth ? m.login : undefined;

    // ── The head ──
    const state = server ? mcpState(server.state) : null;
    const main = ((): Main | null => {
        if (!mayManage) return null;
        if (!server) return form || !card ? null : { label: connectLabel, short, busy: going, act: connect };
        if (!server.enabled) return { label: h.cardTurnOn, busy: busy === 'on', act: () => void act('on', () => api.updateMcpServer(server.id, { enabled: true })) };
        if (server.state === 'login') return keyOnly ? null : { label: connectLabel, short, busy: going, act: () => login() };
        if (server.state === 'error') return { label: m.reconnect, busy: busy === 'reconnect', act: () => void act('reconnect', () => api.reconnectMcp(server.id)) };
        return null;
    })();
    const beside = ((): ComponentChildren => {
        if (signing)
            return (
                <Beside tone="run" title={t.signInGoes}>
                    {t.signInGoesSub}
                </Beside>
            );
        if (!server) {
            if (!mayManage) return <Beside>{t.onlyAdminConnects}</Beside>;
            if (form) return <Beside>{keyOnly || fields.some((field) => field.secret) ? t.needsKeyFirst : t.needsFieldsFirst}</Beside>;
            return <Beside>{oauth ? t.signInOpens(title) : t.noSignIn}</Beside>;
        }
        if (!server.enabled) return <Beside tone="off">{h.cardOff}</Beside>;
        if (server.state === 'connecting') return <Beside tone="run">{t.checking}</Beside>;
        if (server.state === 'login') return <Beside tone="warn">{keyOnly ? t.needsKeyFirst : h.cardNeedsSignIn}</Beside>;
        if (server.state === 'error')
            return (
                <Beside tone="danger" title={t.notAnswering}>
                    {server.detail}
                </Beside>
            );
        if (added && server.state === 'ready')
            return (
                <Beside tick title={t.ready}>
                    {server.agents ? t.readyConnection : t.readyConnectionOff}
                </Beside>
            );
        return <Beside tone={state?.tone}>{server.state === 'ready' ? t.connected : state?.word}</Beside>;
    })();

    // ── What it is ──
    const { line, text } = splitText(card?.description);
    const from = server ? serverFrom(server, card ?? undefined) : card ? cardFrom(card) : undefined;
    const own = card?.source === 'own' || server?.source === 'registry';
    const place = card?.builtIn ? tr.catalog.kindPlugin : (server ?? card)?.transport === 'stdio' ? tr.catalog.kindApp : tr.catalog.placeNetwork;
    const facts: Fact[] = [];
    if (card && !server) {
        facts.push({ icon: KUser, name: t.factSignIn, value: oauth ? t.factAccount(title) : fields.some((field) => field.secret) ? t.factByKey : t.factNoSignIn });
        if (keyOnly) facts.push({ icon: KKey, name: t.factKeyNeeded, value: t.factOwnKey });
        facts.push(
            card.enable.all
                ? { icon: KAgent, name: t.factAgents, value: t.factAgentsAll }
                : { icon: KLock, name: t.factAgents, value: t.factAgentsRead },
        );
        if (facts.length < 4) facts.push({ icon: card.builtIn ? KHome : card.transport === 'stdio' ? KComputer : KCloud, name: t.factWorks, value: place });
        if (facts.length < 4 && !own) facts.push({ icon: KShieldCheck, name: t.factCatalog, value: card.source === 'extra' && card.publisher ? card.publisher : 'DuoWave' });
    }

    const keyInputs = (
        <>
            <TextInput label={m.clientId} value={value('clientId')} onInput={(next) => set('clientId', next)} />
            {guide?.tenant && <TextInput label={m.ownKeyTenant} note={m.ownKeyTenantNote} value={value('tenant')} onInput={(next) => set('tenant', next)} />}
            {(!guide || guide.secret) && <TextInput label={m.clientSecret} secret value={value('clientSecret')} onInput={(next) => set('clientSecret', next)} />}
        </>
    );
    const connectButton = (
        <Button kind="dark" busy={going} disabled={missing || going || !mayManage} onClick={() => (server ? login() : connect())}>
            {connectLabel}
        </Button>
    );
    /** The way to a key of one's own: the service's steps in order, the last of them is here. */
    const keySteps = (last: ComponentChildren) => (
        <ol class="k-ap-steps">
            {(guide?.steps ?? []).map((step, at) => (
                <li key={at}>
                    <p class="k-ap-step">{step}</p>
                    {at === 0 && guide && (
                        <Button size="sm" kind="outline" href={guide.url} target="_blank">
                            {t.openPortal(hostOf(guide.url))}
                        </Button>
                    )}
                </li>
            ))}
            <li>
                <b>{t.keyHere}</b>
                {callback && (
                    <>
                        <p>{m.ownKeyCallback}</p>
                        <CopyLine text={callback} label={m.ownKeyCallbackLabel} />
                    </>
                )}
                <div class="k-ap-fields">{keyInputs}</div>
                {last && <div class="k-ap-end">{last}</div>}
            </li>
        </ol>
    );

    const tools = server ? shownTools(server) : [];
    /** A tool asks before it runs when it deletes or costs money (crates/duowave-apps/src/mcp/mcp_service.rs). */
    const careful = tools.filter((tool) => tool.destructive || tool.paid);
    const turnOff = async (): Promise<void> => {
        if (!server || !(await ask({ title: h.cardTurnOffTitle(title), text: h.cardTurnOffText, ok: h.cardTurnOff }))) return;
        void act('off', () => api.updateMcpServer(server.id, { enabled: false }));
    };
    const remove = async (): Promise<void> => {
        if (!server || !(await ask({ title: m.removeTitle(title), text: m.removeText, ok: m.removeOk, danger: true }))) return;
        void act('remove', async () => {
            await api.removeMcpServer(server.id);
            mine.current = null;
            setAdded(null);
            // Opened from the list of what is connected: there is nothing left to look at.
            if (given) onClose();
        });
    };
    const mark = (size?: number) => (
        <span class="k-ap-ico is-mark" style={size ? { '--s': `${size}px` } : undefined} aria-hidden="true">
            <ConnectionMark brand={server?.brand ?? card?.brand} cardIcon={card?.icon} title={title} large />
        </span>
    );
    const colour = card?.icon?.light;

    return (
        <>
            <Frame
                page={{ id: `connection:${card?.id ?? server?.id ?? ''}`, title, kind: 'plugin', entry: null, api: null, run: null, stage: server ? 'have' : 'before', error }}
                face={mark}
                tint={colour && /^#[0-9a-f]{6}$/i.test(colour) ? colour : null}
                line={line}
                main={main}
                extra={signing && server ? <Button kind="outline" busy={going} onClick={() => login()}>{t.signInAgain}</Button> : null}
                beside={beside}
                menu={
                    server && mayManage
                        ? [
                              { label: m.reconnect, disabled: busy !== null, act: () => void act('reconnect', () => api.reconnectMcp(server.id)) },
                              ...(oauth && !keyOnly && server.enabled && server.state !== 'login' ? [{ label: h.cardSignInAgain, disabled: busy !== null, act: () => login(true) }] : []),
                          ]
                        : undefined
                }
                onClose={onClose}
            >
                {signing && (
                    <Fold folds={folds} id="stuck" icon={KInfo} title={t.signInStuck}>
                        <p class="k-ap-small">{m.loginPhoneNote}</p>
                        <form
                            class="k-ap-fields"
                            onSubmit={(event) => {
                                event.preventDefault();
                                void act('finish', async () => {
                                    await api.completeMcpLogin(returned.trim());
                                    setReturned('');
                                });
                            }}
                        >
                            <Input aria-label={m.returnedLabel} placeholder="http://localhost/api/v1/mcp/oauth/callback?code=…" value={returned} onInput={(event) => setReturned(event.currentTarget.value)} />
                            <div class="k-ap-end">
                                <Button type="submit" busy={busy === 'finish'} disabled={!returned.trim()}>
                                    {m.finishLogin}
                                </Button>
                            </div>
                        </form>
                    </Fold>
                )}
                {server?.state === 'error' && server.log.length > 0 && <pre class="k-set-agent-mono">{server.log.join('\n')}</pre>}
                {own && (
                    <RowGroup>
                        <Line warn icon={KShield} title={server?.source === 'registry' ? m.notChecked : t.ownTitle} sub={card?.url ? m.ownSourceWarning(hostOf(card.url)) : from} />
                    </RowGroup>
                )}
                {!server && card && !card.ready && card.why && <Note tone="warn">{card.why}</Note>}
                {server && server.enabled && (
                    <RowGroup>
                        <Line
                            icon={KAgent}
                            title={h.cardAgents}
                            sub={h.cardAgentsSub}
                            end={
                                <Toggle
                                    checked={server.agents}
                                    label={h.cardAgents}
                                    disabled={!mayManage || (busy !== null && busy !== 'agents')}
                                    busy={busy === 'agents'}
                                    onChange={(on) => void act('agents', () => api.updateMcpServer(server.id, { agents: on }))}
                                />
                            }
                        />
                    </RowGroup>
                )}
                <Facts facts={facts} />
                {text && <p class="k-ap-text">{text}</p>}
                {asks && mayManage && (
                    <Part title={t.fillIn}>
                        <div class="k-ap-call is-calm">
                            {(card?.replaces ?? card?.id) === 'homeassistant' && <p>{m.haSetup}</p>}
                            <div class="k-ap-fields">
                                {needsUrl && <TextInput label={m.haAddress} placeholder="http://homeassistant.local:8123" value={value('url')} onInput={(next) => set('url', next)} />}
                                {asked && <TextInput label={asked.title} placeholder={asked.placeholder} value={value('url')} onInput={(next) => set('url', next)} note={asked.hint} />}
                                {fields.map((field) => (
                                    <TextInput
                                        key={field.name}
                                        label={field.title}
                                        secret={field.secret}
                                        placeholder={field.placeholder}
                                        value={value(field.name)}
                                        onInput={(next) => set(field.name, next)}
                                        note={
                                            field.url && (
                                                <a class="k-link" href={field.url} target="_blank" rel="noopener noreferrer">
                                                    {m.whereToGet}
                                                </a>
                                            )
                                        }
                                    />
                                ))}
                            </div>
                            {!keyOnly && <div class="k-ap-end">{connectButton}</div>}
                        </div>
                    </Part>
                )}
                {keyOnly && mayManage && (
                    <Part title={m.ownKey}>
                        <p class="k-ap-small">{t.keyWhy(title)}</p>
                        {keySteps(connectButton)}
                    </Part>
                )}
                {server && server.enabled && (
                    <Part title={h.cardCan}>
                        <RowGroup>
                            {tools.length === 0 && <Row title={h.cardCanNone} />}
                            {tools.slice(0, NAMED).map((tool) => (
                                <Row key={tool.name} title={tool.title || tool.name} sub={tool.description || undefined} compact />
                            ))}
                            {tools.length > NAMED && <Row title={h.cardCanMore(tools.length - NAMED)} onClick={() => setMore(true)} compact />}
                        </RowGroup>
                    </Part>
                )}
                {careful.length > 0 && (
                    <Part title={h.cardAsks}>
                        <RowGroup>
                            {careful.map((tool) => (
                                <Row key={tool.name} title={tool.title || tool.name} sub={tool.paid ? h.cardAsksPaid : h.cardAsksChanges} compact />
                            ))}
                        </RowGroup>
                    </Part>
                )}
                {!server && card?.install && (
                    <RowGroup>
                        <Line icon={KDownload} title={t.loadsProgram} sub={m.firstRunDownload(card.install.package, card.install.runner)} />
                    </RowGroup>
                )}
                {!server && (form || guide) && <p class="k-ap-small">{m.secretsNote}</p>}
                <Folds>
                    {!server && guide && !keyOnly && mayManage && (
                        <Fold folds={folds} id="key" icon={KKey} title={m.ownKey} sub={t.keyOptional}>
                            {keySteps(connectButton)}
                        </Fold>
                    )}
                    {!server && card && mayManage && (
                        <Fold folds={folds} id="note" icon={KText} title={m.modelNote} sub={t.noteOptional}>
                            <div class="k-ap-fields">
                                <AreaInput label={m.modelNoteField} value={value('note')} onInput={(next) => set('note', next)} />
                            </div>
                        </Fold>
                    )}
                    <Fold folds={folds} id="about" icon={KInfo} title={t.aboutConnection} sub={from}>
                        <Table
                            rows={[
                                card && { name: t.rowVersion, value: server?.server ? m.versionBadge(server.server.name, server.server.version) : card.version },
                                { name: t.rowSource, value: from ?? (own ? tr.catalog.pillOwnSource : t.sourceCatalog), sub: card?.feed },
                                { name: t.rowPlace, value: place },
                                server ? { name: t.rowAddress, value: whereOf(server) } : card?.url && { name: t.rowAddress, value: hostOf(card.url) },
                                card?.checked && { name: t.rowChecked, value: formatDate(card.checked.date, { day: 'numeric', month: 'long', year: 'numeric' }) },
                            ]}
                        />
                    </Fold>
                    {server && <Line icon={KSliders} title={t.toolsAndAccess} sub={windowsWait(server) ? m.windowsWait : t.toolsAndAccessSub} onClick={() => setMore(true)} />}
                </Folds>
                {server && mayManage && (
                    <RowGroup>
                        {server.enabled && <ActRow icon={KPower} title={t.disconnect} disabled={busy !== null} onClick={() => void turnOff()} />}
                        <ActRow icon={KTrash} title={t.remove} danger disabled={busy !== null} onClick={() => void remove()} />
                    </RowGroup>
                )}
            </Frame>
            {more && server && (
                <McpServerWindow
                    server={server}
                    card={card ?? undefined}
                    callback={callback}
                    onClose={() => setMore(false)}
                    onChanged={(fresh) => {
                        onChanged?.(fresh);
                        void read();
                    }}
                />
            )}
        </>
    );
}
