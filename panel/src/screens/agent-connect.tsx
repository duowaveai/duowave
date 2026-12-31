// «Подключить агента» (docs/plans/own-agent/first-version.md, «How it is built» → 7. Panel). An own agent (Hermes,
// OpenClaw or another with an address like OpenAI's) connects by address and key, on this computer or in the cloud: the
// address says which. The window opens from «Агент» and «Подключения» (screens/set/agent.tsx, screens/set/
// connections.tsx). «Проверить и подключить» connects at once: the gateway checks the agent and answers in words. To an
// agent at home the window shows once what to paste into its settings (the address of DuoWave's home line and the key
// to it); then the agent can speak first too. Works are given to the agent by voice and in «Работы».
//
// Here too: the built-in agent on a Mac (docs/plans/own-agent/home-agent.md, stage 1, decisions 12 and 13). DuoWave
// downloads a machine with Linux and Hermes inside, runs it and connects the agent itself. `useOwnAgent` reads its
// state; the page «Агент» and the first steps' step «Агент» (screens/onb/agent.tsx) show it.

import { useState } from 'preact/hooks';

import { AgentConnected, AgentKind, AgentLinkView, AgentSnippet, ApiError, OwnAgentStatus, api, can, problemOf } from '../api';
import { formatNumber, tr } from '../i18n';
import { KPlug } from '../kit/icons';
import { Button, Field, Input, Note, Row, State } from '../kit/parts';
import { useUid } from '../kit/uid';
import { usePoll } from '../poll';
import { usePanel } from '../shell/context';
import { sizeText } from '../ui/needs';
import { Sheet, WinSection } from '../ui/sheet';
import '../kit/areas/set-agent.css';
import { CopyBlock, Problem } from './connectors';
import { ownAgentEvery } from './own-agent-model';

/**
 * Подключённые агенты, перечитанные на перемены шлюза. null — ещё не прочитаны или их не прочитать: список — тому, кто
 * настраивает подключения, а шлюз постарше своих агентов не знает. Тогда нет ни их строк в «Подключениях», ни
 * «Поручить …» в «Работах».
 */
export function useAgentLinks(): { links: AgentLinkView[] | null; reread: () => void } {
    const panel = usePanel();
    const [links, setLinks] = useState<AgentLinkView[] | null>(null);
    const reread = usePoll({
        on: can('connectors.manage'),
        version: panel.version,
        settle: 2000,
        // Не прочитать сейчас — остаётся прежний список.
        read: (signal) =>
            api.agentLinks(signal).then((answer) => {
                if (!signal.aborted) setLinks(answer.links);
            }),
    });
    return { links, reread };
}

/** Встроенный агент, как его прочитал пульт. */
export interface OwnAgentRead {
    /** null — ещё не прочитан, не прочитать сейчас или шлюз его не знает. */
    status: OwnAgentStatus | null;
    /** Первое чтение кончилось (или читать нечего: нет права). До него карточка «Агент» не рисуется. */
    known: boolean;
    /** Шлюз постарше встроенного агента не знает (404): «Подключения» прежние, шага «Агент» нет. */
    gone: boolean;
    /** Ответ действия («Включить», «Выключить»…) — сразу его новое состояние. */
    set: (status: OwnAgentStatus) => void;
}

/** Мегабайт в ходе скачивания: те же, что у «Займёт около … ГБ» (ui/needs.tsx, `sizeText`). */
const MIB = 1024 * 1024;

/**
 * Состояние встроенного агента: раз в 1,5 с, пока идёт перемена, иначе раз в 30 с и по переменам шлюза
 * (own-agent-model.ts). Читает тот, кто настраивает подключения; шлюз постарше отвечает 404 — и больше его не спрашиваем.
 */
export function useOwnAgent(): OwnAgentRead {
    const panel = usePanel();
    const may = can('connectors.manage');
    const [status, setStatus] = useState<OwnAgentStatus | null>(null);
    const [known, setKnown] = useState(false);
    const [gone, setGone] = useState(false);
    usePoll({
        on: may && !gone,
        version: panel.version,
        settle: 2000,
        every: ownAgentEvery(status),
        // Не прочитать сейчас (шлюз перезапускается) — остаётся прежнее состояние.
        read: (signal) =>
            api.ownAgent(signal).then(
                (fresh) => {
                    if (signal.aborted) return;
                    setStatus(fresh);
                    setKnown(true);
                },
                (error) => {
                    if (signal.aborted) return;
                    if (error instanceof ApiError && error.status === 404) setGone(true);
                    setKnown(true);
                },
            ),
    });
    return { status: gone ? null : status, known: !may || known, gone, set: setStatus };
}

/** «Скачиваю машину: 603 из 1 200 МБ», «Запускаю агента», «Работает на этом Mac», слова сбоя. */
export function ownAgentLine(status: OwnAgentStatus): string {
    const t = tr.agentConnect.own;
    const mb = (bytes: number) => formatNumber(Math.round(bytes / MIB));
    switch (status.phase) {
        case 'downloading':
            return status.total > 0 ? t.downloading(mb(status.bytes), mb(status.total)) : t.downloadingSome(mb(status.bytes));
        case 'unpacking':
            return t.unpacking;
        case 'starting':
            return t.starting;
        case 'stopping':
            return t.stopping;
        case 'running':
            return status.on ? t.running : t.stopping;
        case 'failed':
            return status.error ?? t.failed;
        case 'off':
            return status.on ? t.starting : t.off;
        default:
            return status.whyNot ?? '';
    }
}

/** «Займёт около 5,9 ГБ памяти и 4 ГБ ОЗУ, пока работает.» Шлюз не сказал — null. */
export function ownAgentNeeds(status: OwnAgentStatus): string | null {
    if (!status.diskMb || !status.ramMb) return null;
    return tr.agentConnect.own.needs(sizeText(status.diskMb), sizeText(status.ramMb));
}

/** Lines for an agent's settings: ready ones for its kind; another agent gets the address and the key on two lines. */
function snippetOf(kind: AgentKind, snippet: AgentSnippet): string {
    const ready = kind === 'hermes' ? snippet.hermes : kind === 'openclaw' ? snippet.openclaw : '';
    return (ready?.trim() ? ready : `${snippet.url}\n${snippet.token}`).trimEnd();
}

/** The name of an address for an agent in a container: Docker, Docker on Linux, WSL. */
function boxLabel(t: typeof tr.agentConnect, place: string): string {
    if (place === 'wsl') return t.boxWsl;
    if (place === 'docker-linux') return t.boxDockerLinux;
    return t.boxDocker;
}

/**
 * «Подключить агента»: the address and the key, where to take them, «Проверить и подключить» (the dark button).
 * Connected: the agent's answer and, to an agent at home, the lines for its settings with the key, shown once.
 * `onConnected` reads the list of agents again.
 */
/** A way to find the address and the key: the words, then the settings to write. */
function WhereLine({ text, code }: { text: string; code: string }) {
    return (
        <>
            <span>{text}</span>
            <span class="k-set-agent-code k-mono">{code}</span>
        </>
    );
}

export function AgentConnectSheet({ onClose, onConnected }: { onClose: () => void; onConnected: () => void }) {
    const t = tr.agentConnect;
    const formId = useUid();
    const [address, setAddress] = useState('');
    const [key, setKey] = useState('');
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [done, setDone] = useState<AgentConnected | null>(null);
    const ready = !!address.trim() && !!key.trim();
    const connect = () => {
        if (!ready || busy) return;
        setBusy(true);
        setError(null);
        api.connectAgent(address.trim(), key.trim())
            .then((connected) => {
                setKey('');
                setDone(connected);
                onConnected();
            })
            .catch((e) => setError(problemOf(e)))
            .finally(() => setBusy(false));
    };
    const icon = <KPlug size={20} />;

    if (done) {
        const text = done.snippet ? snippetOf(done.link.kind, done.snippet) : '';
        return (
            <Sheet title={t.title} icon={icon} meta={<State tone="ok">{done.line}</State>} onClose={onClose}>
                {done.snippet ? (
                    <WinSection title={t.speakTitle}>
                        <p class="k-sub">{t.speakPaste}</p>
                        <CopyBlock text={text} label={t.snippetLabel} rows={Math.min(text.split('\n').length + 1, 14)} />
                        <p class="k-field-note">{t.keyOnce}</p>
                    </WinSection>
                ) : (
                    !done.link.home && <Note>{t.cloudOnly}</Note>
                )}
                {done.snippet?.boxes?.length ? (
                    <WinSection title={t.boxesTitle}>
                        <p class="k-sub">{t.boxesLead}</p>
                        {done.snippet.boxes.map((box) => (
                            <CopyBlock key={box.place} text={box.url} label={boxLabel(t, box.place)} rows={1} />
                        ))}
                    </WinSection>
                ) : null}
            </Sheet>
        );
    }

    // The dark button at the bottom is the form's (form=): Enter in a field checks and connects too.
    return (
        <Sheet
            title={t.title}
            icon={icon}
            onClose={onClose}
            footer={
                <>
                    <span class="k-win-grow" />
                    <Button kind="dark" type="submit" form={formId} busy={busy} disabled={!ready}>
                        {busy ? t.checking : t.connect}
                    </Button>
                </>
            }
        >
            <p class="k-lead">{t.lead}</p>
            <form
                id={formId}
                class="k-set-agent-fields"
                noValidate
                onSubmit={(event) => {
                    event.preventDefault();
                    connect();
                }}
            >
                <Field label={t.address}>
                    {(id) => (
                        <Input
                            id={id}
                            inputMode="url"
                            autocomplete="off"
                            spellcheck={false}
                            placeholder="http://127.0.0.1:8642"
                            value={address}
                            onInput={(event) => setAddress(event.currentTarget.value)}
                        />
                    )}
                </Field>
                <Field label={t.key}>
                    {(id) => <Input id={id} type="password" autocomplete="off" spellcheck={false} value={key} onInput={(event) => setKey(event.currentTarget.value)} />}
                </Field>
            </form>
            <WinSection title={t.whereTitle} group>
                {/* The settings to write stand apart, in mono: they are copied, not read. */}
                <Row title="Hermes" sub={<WhereLine text={t.whereHermes} code={'API_SERVER_ENABLED=true\nAPI_SERVER_KEY=…'} />} top />
                <Row title="OpenClaw" sub={<WhereLine text={t.whereOpenclaw} code="gateway.http.endpoints.chatCompletions.enabled: true" />} top />
            </WinSection>
            <Problem text={error} />
        </Sheet>
    );
}
