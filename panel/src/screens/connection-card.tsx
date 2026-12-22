// A connection's card (docs/plans/simpler-hub.md, decision 10 and C2): what «Мои» opens for a connected MCP server. The
// mark and title, «Вход выполнен» or «Нужно войти» (the gateway knows the sign-in's state, not the account), the switch
// «Агенту можно» first, what its tools can do, which of them always ask, «Войти заново» and «Отключить». «Подробнее»
// opens today's window with its tabs (screens/mcp.tsx).

import { useEffect, useState } from 'preact/hooks';

import { api, can, problemOf, type McpPreset, type McpServer } from '../api';
import { tr } from '../i18n';
import { Button, Note, Row, Section, State, Toggle, type Tone } from '../kit/parts';
import { ask } from '../ui/confirm';
import { Sheet } from '../ui/sheet';
import { ConnectionMark } from './connectors';
import { mcpState } from './mcp';

/** How many of its tools the card names; the rest is «и ещё N». */
const NAMED = 6;

/** The sign-in line: a server that signs in by OAuth is in or needs to be; another one says its state. */
export function signInOf(server: McpServer): { tone: Tone; word: string } {
    const t = tr.hub;
    if (!server.enabled) return { tone: 'off', word: t.cardOff };
    if (server.auth === 'oauth') return server.state === 'login' ? { tone: 'warn', word: t.cardNeedsSignIn } : { tone: 'ok', word: t.cardSignedIn };
    return mcpState(server.state);
}

/** Its tools as words: the ones on, without those only its own windows call. */
const shownTools = (server: McpServer) => server.tools.filter((tool) => tool.on && !tool.appOnly);

/** A tool asks before it runs when it deletes or costs money (crates/duowave-apps/src/mcp/mcp_service.rs). */
const asksFirst = (server: McpServer) => shownTools(server).filter((tool) => tool.destructive || tool.paid);

export function ConnectionCard({
    server,
    card,
    onMore,
    onClose,
    onChanged,
}: {
    server: McpServer;
    card?: McpPreset;
    onMore: () => void;
    onClose: () => void;
    onChanged: (fresh?: McpServer) => void;
}) {
    const t = tr.hub;
    const mayManage = can('connectors.manage');
    const [busy, setBusy] = useState<string | null>(null);
    const [error, setError] = useState<string | null>(null);
    /** The sign-in goes on in the browser: the server is read again by itself, so its end shows here. */
    const [signingIn, setSigningIn] = useState(false);
    useEffect(() => {
        if (!signingIn) return;
        const timer = window.setInterval(() => onChanged(), 3000);
        const stop = window.setTimeout(() => window.clearInterval(timer), 180_000);
        return () => {
            window.clearInterval(timer);
            window.clearTimeout(stop);
        };
    }, [signingIn]);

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
    /** «Войти заново»: the service's page in a new window, opened on the press (one opened later is taken for a popup). */
    const signInAgain = async () => {
        setBusy('login');
        setError(null);
        const page = window.open('about:blank', '_blank');
        try {
            const result = await api.loginMcp(server.id, true);
            if (result.url) {
                if (page) page.location.href = result.url;
                else window.location.assign(result.url);
                setSigningIn(true);
            } else {
                page?.close();
                onChanged();
            }
        } catch (e) {
            page?.close();
            setError(problemOf(e));
        } finally {
            setBusy(null);
        }
    };
    const turnOff = async () => {
        if (!(await ask({ title: t.cardTurnOffTitle(server.title), text: t.cardTurnOffText, ok: t.cardTurnOff }))) return;
        void act('enabled', () => api.updateMcpServer(server.id, { enabled: false }));
    };

    const sign = signInOf(server);
    const tools = shownTools(server);
    const asks = asksFirst(server);
    const named = tools.slice(0, NAMED);
    const oauth = server.auth === 'oauth';
    return (
        <Sheet
            title={server.title}
            icon={<ConnectionMark brand={server.brand} cardIcon={(server.card ?? card)?.icon} title={server.title} large />}
            meta={<State tone={sign.tone}>{sign.word}</State>}
            onClose={onClose}
            footer={
                <>
                    <Button kind="plain" onClick={onMore}>
                        {t.cardMore}
                    </Button>
                    <span class="k-win-grow" />
                    {mayManage && oauth && server.enabled && (
                        // Not signed in yet: «Войти» is the one thing to do, so it is the dark button.
                        <Button kind={server.state === 'login' ? 'dark' : undefined} busy={busy === 'login'} disabled={busy !== null && busy !== 'login'} onClick={() => void signInAgain()}>
                            {server.state === 'login' ? t.cardSignIn : t.cardSignInAgain}
                        </Button>
                    )}
                    {mayManage &&
                        (server.enabled ? (
                            <Button busy={busy === 'enabled'} disabled={busy !== null && busy !== 'enabled'} onClick={() => void turnOff()}>
                                {t.cardTurnOff}
                            </Button>
                        ) : (
                            <Button kind="dark" busy={busy === 'enabled'} disabled={busy !== null && busy !== 'enabled'} onClick={() => void act('enabled', () => api.updateMcpServer(server.id, { enabled: true }))}>
                                {t.cardTurnOn}
                            </Button>
                        ))}
                </>
            }
        >
            {error && <Note tone="danger">{error}</Note>}
            <Section group>
                <Row
                    title={t.cardAgents}
                    sub={t.cardAgentsSub}
                    end={
                        <Toggle
                            checked={server.agents}
                            label={t.cardAgents}
                            disabled={!mayManage || (busy !== null && busy !== 'agents')}
                            busy={busy === 'agents'}
                            onChange={(on) => void act('agents', () => api.updateMcpServer(server.id, { agents: on }))}
                        />
                    }
                />
            </Section>
            <Section title={t.cardCan} group>
                {named.length === 0 ? (
                    <Row title={t.cardCanNone} />
                ) : (
                    named.map((tool) => <Row key={tool.name} title={tool.title || tool.name} sub={tool.description || undefined} compact />)
                )}
                {tools.length > named.length && <Row title={t.cardCanMore(tools.length - named.length)} onClick={onMore} compact />}
            </Section>
            {asks.length > 0 && (
                <Section title={t.cardAsks} group>
                    {asks.map((tool) => (
                        <Row key={tool.name} title={tool.title || tool.name} sub={tool.paid ? t.cardAsksPaid : t.cardAsksChanges} compact />
                    ))}
                </Section>
            )}
        </Sheet>
    );
}
