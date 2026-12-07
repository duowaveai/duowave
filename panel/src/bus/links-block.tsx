// «Связи» в окне приложения (docs/plans/bus.md, «Пульт»): с кем оно общается и на какой ступени — меняется выбором;
// «Общается с другими» — выключатель («Отдельно»); его режим или режим дома; что оно попросило в манифесте; вопросы,
// что ждут вашего «да»; что оно видит сейчас; последние письма в журнале. Всё решает шлюз: блок только показывает и
// передаёт ваше слово.

import { useEffect, useState } from 'preact/hooks';

import { BusAppView, BusJournalLine, BusLevel, BusLink, BusMode, api, can, problemOf } from '../api';
import { folderTitle } from '../folders/title';
import { tr } from '../i18n';
import { Button, ChipButton, Chips, Note, Select, Toggle } from '../kit/parts';
import { timeAgo } from '../time';
import { SkeletonRows, WinRow, WinSection } from '../ui/sheet';
import { mcpPatternTitle, mcpRightWords, useMcpTitles } from './mcp-titles';
import { busChanged, useBusVersion } from './state';
import { KIND_TITLES, LEVELS, MODE_HINTS, MODE_TITLES, OUTCOME_TITLES, SOURCE_TITLES, levelWord } from './words';
import '../kit/areas/windows.css';

/** Образец адреса словами: `files/home/*` — «все папки дома», `files/home/Photos/*` — «папка «Фото» со всем в ней». */
export function patternTitle(pattern: string, titles: Map<string, string>): string {
    const known = titles.get(pattern);
    if (known) return known;
    if (pattern === '*') return tr.bus.patternAll;
    const mcp = mcpPatternTitle(pattern);
    if (mcp) return mcp;
    const base = pattern.endsWith('/*') ? pattern.slice(0, -2) : pattern;
    const named = titles.get(base);
    if (base === 'files/home') return tr.bus.patternHomeFolders;
    if (base === 'files/home/Connected') return tr.bus.patternConnected;
    if (base === 'files/project') return tr.bus.patternProjects;
    if (base === 'app') return tr.bus.patternApps;
    if (base.startsWith('files/home/')) return tr.bus.patternFolder(named ?? folderTitle(base), pattern.endsWith('/*'));
    if (named) return pattern.endsWith('/*') ? tr.bus.patternNamedAll(named) : named;
    return pattern.endsWith('/*') ? tr.bus.patternAllIn(base) : pattern;
}

/** Право шины из манифеста словами: `call:app/notes` → «звать app/notes». */
function askedWords(right: string, titles: Map<string, string>): string {
    // A home's MCP connection: «Звать подключение «…»», with its title from the connections' list.
    const mcp = mcpRightWords(right);
    if (mcp) return mcp.title;
    const [level, pattern] = right.split(/:(.*)/s, 2) as [BusLevel, string];
    const name = patternTitle(pattern, titles);
    const files = pattern.startsWith('files/');
    const verb: Record<string, string> = {
        see: tr.bus.askSee,
        listen: tr.bus.askListen,
        call: files ? tr.bus.askCallFiles : tr.bus.askCall,
        edit: files ? tr.bus.askEditFiles : tr.bus.askEdit,
    };
    return tr.bus.askedRight(verb[level] ?? level, name);
}

function LinkRow({ link, me, titles, onChanged }: { link: BusLink; me: string; titles: Map<string, string>; onChanged: () => void }) {
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const outgoing = link.from === me;
    const other = outgoing ? link.to : link.from;
    const name = patternTitle(other, titles);
    // A built-in app's right from its install is not a written link: closing it is a link of yours, «не знает».
    const fromInstall = link.source === 'install';
    const run = async (action: () => Promise<unknown>): Promise<void> => {
        setBusy(true);
        setError(null);
        try {
            await action();
            busChanged();
            onChanged();
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    // A row of the window (docs/plans/one-interface.md, stage 9): who and since when on the left, the step of the link
    // and «Убрать» on the right; on a narrow window the controls go under the words.
    return (
        <div class="k-row k-win-x-wrap">
            <div class="k-row-main">
                <span class="k-row-t">{outgoing ? tr.bus.outgoing(name) : tr.bus.incoming(name)}</span>
                <span class="k-row-s">
                    {SOURCE_TITLES[link.source] ?? link.source}
                    {link.at ? ` · ${timeAgo(link.at)}` : ''}
                </span>
                {error && (
                    <span class="k-win-x-line is-error" role="alert">
                        {error}
                    </span>
                )}
            </div>
            <div class="k-row-end">
                <Select
                    class="k-win-x-level"
                    aria-label={tr.bus.levelLabel(name)}
                    value={link.level}
                    disabled={busy}
                    onChange={(e) => void run(() => api.busLink(link.from, link.to, (e.target as HTMLSelectElement).value as BusLevel))}
                >
                    {LEVELS.map((level) => (
                        <option key={level} value={level}>
                            {levelWord(level, link.to)}
                        </option>
                    ))}
                </Select>
                <Button
                    kind="ghost"
                    disabled={busy || (fromInstall && link.level === 'none')}
                    onClick={() => void run(() => (fromInstall ? api.busLink(link.from, link.to, 'none') : api.busUnlink(link.from, link.to)))}
                >
                    {fromInstall ? tr.bus.close : tr.bus.remove}
                </Button>
            </div>
        </div>
    );
}

function JournalLines({ me, titles }: { me: string; titles: Map<string, string> }) {
    const version = useBusVersion();
    const [lines, setLines] = useState<BusJournalLine[] | null>(null);
    useEffect(() => {
        api.busJournal(me, undefined, 20)
            .then((answer) => setLines(answer.lines))
            .catch(() => setLines([]));
    }, [me, version]);
    if (!lines) return <SkeletonRows rows={2} label={tr.bus.readingJournal} />;
    if (lines.length === 0) return <p class="k-sub">{tr.bus.noLetters}</p>;
    return (
        <ul class="k-group k-win-x-log" aria-label={tr.bus.journalTitle}>
            {lines.map((line) => (
                <li key={line.seq}>
                    <span class="k-win-x-log-t">
                        {line.from === me ? tr.bus.outgoing(titles.get(line.to) ?? line.to) : tr.bus.incoming(titles.get(line.from) ?? line.from)} {KIND_TITLES[line.kind] ?? line.kind}{' '}
                        {line.handle}
                    </span>
                    <span class="k-win-x-log-s">
                        {timeAgo(line.at)} · {OUTCOME_TITLES[line.outcome] ?? line.outcome}
                    </span>
                </li>
            ))}
        </ul>
    );
}

/** «Связи» приложения `id` — администратору дома. */
export function LinksBlock({ id }: { id: string }) {
    const version = useBusVersion();
    const me = `app/${id}`;
    const [view, setView] = useState<BusAppView | null>(null);
    const [titles, setTitles] = useState<Map<string, string>>(new Map());
    const [error, setError] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const [journal, setJournal] = useState(false);
    const [nonce, setNonce] = useState(0);
    // Its links and asked rights may name a home's MCP connection: drawn with the connection's title.
    useMcpTitles([...(view?.asked ?? []), ...(view?.links.map((link) => `call:${link.from === me ? link.to : link.from}`) ?? [])]);
    useEffect(() => {
        let alive = true;
        Promise.all([api.busApp(id), api.bus()])
            .then(([app, all]) => {
                if (!alive) return;
                setView(app);
                setTitles(new Map(all.participants.map((participant) => [participant.address, participant.title])));
                setError(null);
            })
            .catch((e) => alive && setError(problemOf(e)));
        return () => {
            alive = false;
        };
    }, [id, version, nonce]);
    if (!can('plugins.manage')) return null;
    if (error && !view) return <Note tone="danger">{tr.bus.linksError(error)}</Note>;
    if (!view)
        return (
            <WinSection title={tr.bus.links}>
                <SkeletonRows rows={2} />
            </WinSection>
        );
    const mode: BusMode = view.mode;
    const run = async (action: () => Promise<unknown>): Promise<void> => {
        setBusy(true);
        setError(null);
        try {
            await action();
            busChanged();
            setNonce((n) => n + 1);
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    const answer = (question: string, yes: boolean) => run(() => api.busAnswer(question, yes));
    const reaches = view.reaches.filter((visible) => visible.address !== me);
    // The app's links in its window (docs/plans/one-interface.md, stage 9): sections with grey captions, framed rows,
    // the switch on the right, the mode as chips, the questions with the dark «Разрешить».
    return (
        <>
            <WinSection
                title={tr.bus.links}
                aside={
                    <Button kind="ghost" size="sm" aria-expanded={journal} onClick={() => setJournal((open) => !open)}>
                        {journal ? tr.bus.hideJournal : tr.bus.journalTitle}
                    </Button>
                }
                group
            >
                <WinRow title={tr.bus.talksToOthers}>
                    <Toggle
                        checked={mode !== 'isolated'}
                        label={tr.bus.talksToOthers}
                        disabled={busy}
                        onChange={(on) => void run(() => api.busMode(me, on ? (view.ownMode ? null : 'rules') : 'isolated'))}
                    />
                </WinRow>
                <div class="k-win-x-stack">
                    {mode !== 'isolated' && (
                        <Chips label={tr.bus.links}>
                            {(['rules', 'free'] as BusMode[]).map((option) => (
                                <ChipButton key={option} selected={mode === option} disabled={busy} onClick={() => void run(() => api.busMode(me, option))}>
                                    {MODE_TITLES[option]}
                                </ChipButton>
                            ))}
                            {view.ownMode && (
                                <Button kind="ghost" disabled={busy} onClick={() => void run(() => api.busMode(me, null))}>
                                    {tr.bus.likeHome}
                                </Button>
                            )}
                        </Chips>
                    )}
                    <span class="k-row-s">
                        {MODE_HINTS[mode]}
                        {view.ownMode ? '' : tr.bus.homeMode}
                    </span>
                </div>
                {view.questions.map((question) => (
                    <div key={question.id} class="k-win-x-stack">
                        <span class="k-row-t">{tr.bus.waitsYes(question.what)}</span>
                        <div class="k-win-x-actions">
                            <Button kind="dark" disabled={busy} onClick={() => void answer(question.id, true)}>
                                {question.kind === 'once' ? tr.bus.allowOnce : tr.bus.allow}
                            </Button>
                            <Button disabled={busy} onClick={() => void answer(question.id, false)}>
                                {tr.bus.deny}
                            </Button>
                        </div>
                    </div>
                ))}
            </WinSection>
            <WinSection title={tr.bus.linksWho} group>
                {view.links.length > 0 ? (
                    view.links.map((link) => <LinkRow key={`${link.from}>${link.to}`} link={link} me={me} titles={titles} onChanged={() => setNonce((n) => n + 1)} />)
                ) : (
                    <WinRow title={tr.bus.noOwnLinks} />
                )}
            </WinSection>
            {view.asked.length > 0 && <p class="k-sub">{tr.bus.asksInManifest(view.asked.map((right) => askedWords(right, titles)).join(', '))}</p>}
            {reaches.length > 0 && (
                <p class="k-sub">
                    {tr.bus.seesNow(
                        reaches
                            .map((visible) => tr.bus.seesItem(visible.title, !visible.handles.some((handle) => handle.allowed && handle.level !== 'see')))
                            .join(', '),
                    )}
                </p>
            )}
            {journal && <JournalLines me={me} titles={titles} />}
            {error && (
                <Note tone="danger">
                    <span role="alert">{error}</span>
                </Note>
            )}
        </>
    );
}
