// «Спросить ИИ» (docs/plans/one-interface.md, stage 7): a test chat with the same model and the same MCP tools the voice
// has, without the speaker. It shows which tool the model called, with what, and what came back: by that a server's
// hint is fixed where it matters. Opened from a server's window in «Подключения» and from «Модель». A call with a
// window (MCP Apps, docs/plans/mcp-apps.md) shows it under the tool's row; the window's words are the next question.

import { useEffect, useRef, useState } from 'preact/hooks';

import { ApiError, AskEvent, askBrain, problemOf } from '../api';
import { formatNumber, tr } from '../i18n';
import { KSparkle } from '../kit/icons';
import { Button, Chip, Input } from '../kit/parts';
import { McpView } from '../mcp-view/view';
import { Sheet } from '../ui/sheet';
import { byMode } from '../words';
import '../kit/areas/set-agent.css';

/** One line of the talk: a question, the model's answer, a tool's step, a note. */
type Line =
    | { kind: 'question'; text: string }
    | { kind: 'answer'; text: string; ms?: number }
    | {
          kind: 'tool';
          name: string;
          server?: string;
          input: Record<string, unknown>;
          result?: { content: string; isError: boolean; outside: boolean; view?: string };
      }
    | { kind: 'note'; text: string; error?: boolean };

/** «mcp_home__HassTurnOn» → «HassTurnOn». */
const toolTitle = (name: string): string => name.split('__').pop() ?? name;

export function AskSheet({ onClose }: { onClose: () => void }) {
    const t = tr.ask;
    const [lines, setLines] = useState<Line[]>([]);
    const [text, setText] = useState('');
    const [busy, setBusy] = useState(false);
    const [meta, setMeta] = useState<string | null>(null);
    const fresh = useRef(true);
    const abort = useRef<AbortController | null>(null);
    const end = useRef<HTMLDivElement>(null);

    useEffect(() => () => abort.current?.abort(), []);
    useEffect(() => end.current?.scrollIntoView({ block: 'end' }), [lines]);

    const apply = (event: AskEvent): void => {
        setLines((all) => {
            const next = [...all];
            const last = next[next.length - 1];
            switch (event.type) {
                case 'start':
                    setMeta(t.meta(event.model || t.metaModel, event.provider ?? '', event.tools));
                    return next;
                case 'text':
                    if (last?.kind === 'answer') next[next.length - 1] = { ...last, text: `${last.text} ${event.text}`.trim(), ms: last.ms ?? event.ms };
                    else next.push({ kind: 'answer', text: event.text, ms: event.ms });
                    return next;
                case 'tool':
                    next.push({ kind: 'tool', name: event.name, server: event.server, input: event.input });
                    return next;
                case 'result': {
                    const index = next.map((line) => line.kind === 'tool' && line.name === event.name && !line.result).lastIndexOf(true);
                    if (index >= 0) {
                        const line = next[index] as Extract<Line, { kind: 'tool' }>;
                        next[index] = { ...line, result: { content: event.content, isError: event.isError, outside: event.outside, view: event.view } };
                    }
                    return next;
                }
                case 'error':
                    next.push({ kind: 'note', text: event.message, error: true });
                    return next;
                default:
                    return next;
            }
        });
    };

    // A window's words that came while the model answered: asked once it is done.
    const waiting = useRef<string[]>([]);

    /** The question in the line, or a window's words (`given`): those leave the line as it is. */
    const send = async (given?: string) => {
        const question = (given ?? text).trim();
        if (!question) return;
        if (busy) {
            if (given) waiting.current.push(question);
            return;
        }
        if (given === undefined) setText('');
        setBusy(true);
        setLines((all) => [...all, { kind: 'question', text: question }]);
        const controller = new AbortController();
        abort.current = controller;
        try {
            await askBrain(question, fresh.current, apply, controller.signal);
            fresh.current = false;
        } catch (e) {
            if (!controller.signal.aborted) {
                setLines((all) => [...all, { kind: 'note', text: e instanceof ApiError ? problemOf(e) : t.unreachable, error: true }]);
            }
        } finally {
            setBusy(false);
            const next = waiting.current.shift();
            if (next && !controller.signal.aborted) void send(next);
        }
    };

    const restart = () => {
        abort.current?.abort();
        waiting.current = [];
        fresh.current = true;
        setLines([]);
        setMeta(null);
    };

    return (
        <Sheet
            title={t.title}
            about={meta ?? byMode(t.aboutStation, t.aboutComputer)}
            icon={<KSparkle size={20} />}
            onClose={onClose}
            footer={
                <form
                    class="k-set-agent-ask"
                    onSubmit={(event) => {
                        event.preventDefault();
                        void send();
                    }}
                >
                    <Input aria-label={t.questionLabel} placeholder={t.placeholder} value={text} onInput={(event) => setText(event.currentTarget.value)} />
                    {lines.length > 0 && <Button onClick={restart}>{t.restart}</Button>}
                    <Button kind="dark" type="submit" busy={busy} disabled={!text.trim()}>
                        {t.ask}
                    </Button>
                </form>
            }
        >
            <div role="log" aria-live="polite" class="k-set-agent-log">
                {!lines.length && <p class="k-lead">{byMode(t.introStation, t.introComputer)}</p>}
                {lines.map((line, index) => {
                    if (line.kind === 'question')
                        return (
                            <p key={index} class="k-set-agent-q">
                                {line.text}
                            </p>
                        );
                    if (line.kind === 'answer')
                        return (
                            <div key={index} class="k-set-agent-a">
                                <p>{line.text}</p>
                                {line.ms !== undefined && <span class="k-small">{t.firstWord(formatNumber(line.ms / 1000, { minimumFractionDigits: 1, maximumFractionDigits: 1 }))}</span>}
                            </div>
                        );
                    if (line.kind === 'tool')
                        return (
                            <div key={index} class="k-set-agent-call">
                                <span class="k-set-agent-call-head">
                                    <span class="k-mono">{toolTitle(line.name)}</span>
                                    {line.server && <Chip>{line.server}</Chip>}
                                    {line.result?.outside && <Chip tone="warn">{t.outsideText}</Chip>}
                                    {!line.result && <span class="k-spinner" role="status" aria-label={t.waitingServer} />}
                                </span>
                                <span class="k-set-agent-mono">{JSON.stringify(line.input)}</span>
                                {line.result && <span class={`k-set-agent-mono ${line.result.isError ? 'is-error' : 'is-text'}`}>{line.result.content}</span>}
                                {line.result?.view && (
                                    <McpView id={line.result.view} text={line.result.content} server={line.server} tool={toolTitle(line.name)} flat closeOnLeave onPhrase={(phrase) => void send(phrase)} />
                                )}
                            </div>
                        );
                    return (
                        <p key={index} role={line.error ? 'alert' : 'status'} class={`k-set-agent-status${line.error ? ' is-error' : ''}`}>
                            {line.text}
                        </p>
                    );
                })}
                <div ref={end} />
            </div>
        </Sheet>
    );
}
