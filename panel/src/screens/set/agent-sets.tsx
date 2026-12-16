// «Наборы» on the page «Агент», next to «Скиллы» (docs/plans/connections.md, §4 and §5): the home's sets. A set's
// window shows its green line, «Работает с» (each category with its cards, a category with nothing connected offered),
// «Свой сервер» offers, its apps (installed by the set or there before it), its skills, where a person's set came from
// and what of the plugin was not taken; the two removal buttons open the window of the approved scheme (screen 6).
// «Добавить плагин Claude» brings a plugin in as a set. An older gateway answers 404: the section is not shown.

import { useEffect, useRef, useState } from 'preact/hooks';

import { CatalogEntry, McpPreset, McpServer, McpView, SetImport, SetMemberLine, SetRemoval, SetServerOffer, SetView, api, can, problemOf, sessionStore } from '../../api';
import { formatList, tr } from '../../i18n';
import { KPlus } from '../../kit/icons';
import { Button, Chip, DangerRow, Input, Note, Row, Section, SkeletonRows, State, Tile, Toggle } from '../../kit/parts';
import { openInstallWizard } from '../../magicplace/wizard-state';
import { usePanel } from '../../shell/context';
import { Sheet, WinSection } from '../../ui/sheet';
import { AppTile } from '../apps-list';
import { canManage, isBlocked, isInstalled } from '../catalog';
import { ConnectionMark, ConnectionTile, Problem } from '../connectors';
import { AddMcpWindows, McpServerWindow, OwnServerStep, cardFrom, withFrom } from '../mcp';
import '../../kit/areas/set-agent.css';

/** The second removal button and a plugin's folder are the admin's (apps are theirs). */
const isAdmin = (): boolean => can('plugins.manage') && sessionStore.get()?.role === 'admin';

/** The green line of a set (§4 «Text only»): its skills are text, its apps install as usual with their rights. */
export function GreenLine() {
    return (
        <div class="k-note k-set-agent-green" role="note">
            <div>{tr.sets.green}</div>
        </div>
    );
}

/** A set's skill as a feed or the hub gives it: a name, or a name with a description. */
export const skillName = (skill: string | { name: string }): string => (typeof skill === 'string' ? skill : skill.name);

/** `onRead` hears the list each time it is read: «Скиллы» names the set of a skill and rereads when one switches. */
export function SetsSection({ onRead }: { onRead?: (sets: SetView[]) => void }) {
    const t = tr.sets;
    const panel = usePanel();
    const [sets, setSets] = useState<SetView[] | null>(null);
    const [open, setOpen] = useState<string | null>(null);
    const [importing, setImporting] = useState(false);
    const [wanted, setWanted] = useState<string | null>(null);
    const [notice, setNotice] = useState<string | null>(null);
    const reread = () =>
        api.sets()
            .then((read) => setSets(read.sets))
            .catch(() => setSets(null));
    useEffect(() => {
        void reread();
    }, [panel.version]);
    // `#/settings/agent/set:<id>` opens a set's window: the install wizard's «Открыть набор».
    useEffect(() => {
        const asked = panel.openConnector;
        if (!asked?.startsWith('set:')) return;
        setWanted(asked.slice(4));
        panel.connectorOpened();
    }, [panel.openConnector]);
    useEffect(() => {
        if (sets) onRead?.(sets);
    }, [sets]);
    useEffect(() => {
        if (!wanted || !sets?.some((set) => set.id === wanted)) return;
        setOpen(wanted);
        setWanted(null);
    }, [wanted, sets]);
    if (!sets) return null;
    const set = sets.find((entry) => entry.id === open);
    const changed = (fresh?: SetView) => {
        if (fresh) setSets((all) => all && all.map((entry) => (entry.id === fresh.id ? fresh : entry)));
        else void reread();
    };
    return (
        <>
            <Section title={t.title} group>
                <Note>{t.note}</Note>
                {sets.map((entry) => (
                    <Row
                        key={entry.id}
                        icon={<ConnectionTile title={entry.title} />}
                        title={entry.title}
                        sub={`${t.skillsCount(entry.skills.length)} · ${entry.source === 'catalog' ? t.fromCatalog : t.fromPerson}`}
                        value={<State tone={entry.on ? 'ok' : 'off'}>{entry.on ? t.on : t.off}</State>}
                        onClick={() => setOpen(entry.id)}
                    />
                ))}
                {sets.length === 0 && (
                    <Row title={t.none} end={<Button onClick={() => panel.go('magicplace', 'store', undefined, { shelf: 'sets' })}>{t.catalog}</Button>} />
                )}
                <Row
                    icon={
                        <Tile>
                            <KPlus size={16} />
                        </Tile>
                    }
                    title={t.importRow}
                    sub={t.importRowSub}
                    chevron={false}
                    onClick={() => setImporting(true)}
                />
            </Section>
            {notice && (
                <p class="k-sub" role="status">
                    {notice}
                </p>
            )}
            {set && (
                <SetWindow
                    set={set}
                    onClose={() => setOpen(null)}
                    onChanged={changed}
                    onRemoved={() => {
                        setOpen(null);
                        setNotice(t.removed(set.title));
                        void reread();
                    }}
                />
            )}
            {importing && (
                <ImportWindow
                    onClose={() => setImporting(false)}
                    onImported={() => void reread()}
                    onOpen={(id) => {
                        setImporting(false);
                        void reread().then(() => setOpen(id));
                    }}
                />
            )}
        </>
    );
}

/** A connection's or an app's tile in a set's lists. */
function MemberTile({ line, servers, catalog }: { line: Pick<SetMemberLine, 'kind' | 'id' | 'title'>; servers: McpServer[]; catalog: CatalogEntry[] }) {
    if (line.kind === 'connection') {
        const server = servers.find((entry) => entry.id === line.id);
        return <ConnectionTile brand={server?.brand ?? undefined} cardIcon={server?.card?.icon} title={line.title} />;
    }
    const entry = catalog.find((item) => item.id === line.id);
    return <AppTile id={line.id} title={line.title} image={entry?.preview?.image} kind={entry?.kind} />;
}

/**
 * A set's window (§4): what it is and its green line, its skills on or off together, «Работает с», «Свой сервер», its
 * apps, its skills, where it came from, removal. A connection added from here is noted as the set's (`members`).
 */
function SetWindow({ set, onClose, onChanged, onRemoved }: { set: SetView; onClose: () => void; onChanged: (fresh?: SetView) => void; onRemoved: () => void }) {
    const t = tr.sets;
    const admin = isAdmin();
    const [mcp, setMcp] = useState<McpView | null>(null);
    const [catalog, setCatalog] = useState<CatalogEntry[] | null>(null);
    const [busy, setBusy] = useState<string | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [adding, setAdding] = useState<McpPreset | null>(null);
    const [offer, setOffer] = useState<SetServerOffer | null>(null);
    const [server, setServer] = useState<McpServer | null>(null);
    const [removing, setRemoving] = useState<'set' | 'all' | null>(null);
    const readMcp = () =>
        api.mcp()
            .then((view) => {
                setMcp(view);
                setServer((was) => was && (view.servers.find((entry) => entry.id === was.id) ?? null));
            })
            .catch(() => undefined);
    const readCatalog = () =>
        api.packagesCatalog()
            .then((view) => setCatalog(view.packages))
            .catch(() => setCatalog([]));
    useEffect(() => {
        void readMcp();
        void readCatalog();
    }, [set.id]);
    // What the set brought, as the hub remembers it (the removal's lines): its connections show among its apps.
    const [members, setMembers] = useState<SetMemberLine[]>([]);
    useEffect(() => {
        api.setRemoval(set.id).then(
            (removal) => setMembers([...removal.goes, ...removal.stays]),
            () => setMembers([]),
        );
    }, [set]);

    const act = async (key: string, work: () => Promise<SetView | void>) => {
        setBusy(key);
        setError(null);
        try {
            onChanged((await work()) || undefined);
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(null);
        }
    };
    /** The set brought it: a connection added from its window. A server the set names by address only («Свой сервер») the hub may not take. */
    const note = (member: string) =>
        api.noteSetMember(set.id, 'connection', member)
            .then(onChanged)
            .catch(() => onChanged());
    const added = (fresh?: McpServer) => {
        if (fresh) {
            void note(fresh.id);
            setServer(fresh);
        }
        void readMcp();
    };

    const servers = mcp?.servers ?? [];
    const cardOf = (id: string): McpPreset | undefined => mcp?.presets.find((card) => card.id === id) ?? servers.find((entry) => entry.card?.id === id)?.card;
    const serverOf = (card: string) => servers.find((entry) => entry.preset === card);
    const entry = catalog?.find((item) => item.id === set.id);
    // «В наборе появилось» (§4 «Updates»): an app the catalog's set names, newer or not, that is not here, that the set
    // did not bring before and that fits. A newer set installs nothing by itself: the button opens the wizard on these
    // apps alone, each with its rights, and each it installs is noted as the set's.
    const fresh = [...new Set([...(entry?.set?.apps ?? []), ...set.apps.map((app) => app.id)])]
        .filter((id) => !set.apps.some((app) => app.id === id && (app.installed || app.brought)))
        .map((id) => catalog?.find((item) => item.id === id))
        .filter((item): item is CatalogEntry => !!item && !isInstalled(item) && !isBlocked(item));
    const where = set.imported;
    // The set's connections (the scheme's screen 6): the ones it brought, then the ones of its categories there before it.
    const broughtLinks = members.filter((line) => line.kind === 'connection');
    const beforeLinks = set.worksWith
        .flatMap((works) => works.connected)
        .filter((one, at, all) => all.findIndex((other) => other.id === one.id) === at && !broughtLinks.some((line) => line.id === one.id));

    return (
        <>
            <Sheet
                title={set.title}
                about={set.description}
                icon={<ConnectionMark title={set.title} large />}
                meta={
                    <>
                        <Chip>{t.meta(set.skills.length)}</Chip>
                        <Chip>{set.source === 'catalog' ? t.fromCatalog : t.fromPerson}</Chip>
                    </>
                }
                onClose={onClose}
            >
                <GreenLine />
                <Problem text={error} />
                {set.source === 'catalog' && entry?.state === 'update' && (
                    <Note>
                        <div class="k-set-agent-hint">
                            <p>{t.newer}</p>
                            <div class="k-set-agent-hint-actions">
                                <Button busy={busy === 'update'} disabled={busy !== null} onClick={() => void act('update', () => api.updatePackage(set.id).then(() => readCatalog()))}>
                                    {t.update}
                                </Button>
                            </div>
                        </div>
                    </Note>
                )}
                <div class="k-group">
                    <Row
                        title={t.switchTitle}
                        sub={t.switchSub}
                        end={<Toggle checked={set.on} label={t.switchTitle} busy={busy === 'on'} disabled={busy !== null} onChange={(on) => void act('on', () => api.switchSet(set.id, on))} />}
                    />
                </div>

                {set.worksWith.length > 0 && (
                    <WinSection title={t.worksTitle} aside={t.worksAside}>
                        {set.worksWith.map((works) => {
                            const cards = works.cards.map(cardOf).filter((card): card is McpPreset => !!card);
                            const mine = new Set(cards.map((card) => serverOf(card.id)?.id).filter(Boolean));
                            const others = works.connected.filter((one) => !mine.has(one.id));
                            if (cards.length === 0 && others.length === 0) return null;
                            return (
                                <div key={works.category} class="k-set-agent-works">
                                    <p class="k-field-label">{tr.mcp.categories[works.category] ?? works.category}</p>
                                    {works.connected.length === 0 && cards.length > 0 && (
                                        <p class="k-sub">{t.offer(t.want[works.category] ?? t.want.other, formatList(cards.map((card) => card.title), 'disjunction'))}</p>
                                    )}
                                    <div class="k-group">
                                        {cards.map((card) => (
                                            <Row
                                                key={card.id}
                                                icon={<ConnectionTile brand={card.brand} cardIcon={card.icon} title={card.title} />}
                                                title={card.title}
                                                sub={
                                                    works.connected.some((one) => one.id === serverOf(card.id)?.id && !one.agents)
                                                        ? t.noAgents
                                                        : withFrom(card.description, cardFrom(card))
                                                }
                                                end={serverOf(card.id) ? <State tone="ok">{t.connected}</State> : <Button onClick={() => setAdding(card)}>{t.connect}</Button>}
                                            />
                                        ))}
                                        {others.map((one) => (
                                            <Row
                                                key={one.id}
                                                icon={<MemberTile line={{ kind: 'connection', id: one.id, title: one.title }} servers={servers} catalog={[]} />}
                                                title={one.title}
                                                sub={one.agents ? undefined : t.noAgents}
                                                end={<State tone="ok">{t.connected}</State>}
                                            />
                                        ))}
                                    </div>
                                </div>
                            );
                        })}
                    </WinSection>
                )}

                {(set.servers ?? []).length > 0 && (
                    <WinSection title={t.serversTitle}>
                        <p class="k-sub">{t.serversNote}</p>
                        <div class="k-group">
                            {(set.servers ?? []).map((offered) => {
                                const line = offered.url ?? [offered.command ?? '', ...(offered.args ?? [])].join(' ');
                                const there = servers.some((entry) =>
                                    offered.url ? entry.url === offered.url : entry.command === offered.command && (entry.args ?? []).join(' ') === (offered.args ?? []).join(' '),
                                );
                                return (
                                    <Row
                                        key={offered.name}
                                        icon={<ConnectionTile title={offered.name} />}
                                        title={offered.name}
                                        sub={<span class="k-set-agent-address k-mono">{line}</span>}
                                        end={there ? <State tone="ok">{t.serverAdded}</State> : <Button onClick={() => setOffer(offered)}>{t.serverAdd}</Button>}
                                    />
                                );
                            })}
                        </div>
                    </WinSection>
                )}

                {(set.apps.length > 0 || fresh.length > 0 || broughtLinks.length > 0 || beforeLinks.length > 0) && (
                    <WinSection title={t.appsTitle} aside={t.appsAside}>
                        {fresh.length > 0 && entry && (
                            <Note>
                                <div class="k-set-agent-hint">
                                    <p>{t.appsNew(formatList(fresh.map((item) => `«${item.title}»`)))}</p>
                                    {canManage('app') && (
                                        <div class="k-set-agent-hint-actions">
                                            <Button
                                                kind="dark"
                                                onClick={() =>
                                                    void openInstallWizard(
                                                        entry,
                                                        () => (onChanged(), void readCatalog()),
                                                        false,
                                                        undefined,
                                                        false,
                                                        fresh.map((item) => item.id),
                                                    )
                                                }
                                            >
                                                {t.appsInstall}
                                            </Button>
                                        </div>
                                    )}
                                </div>
                            </Note>
                        )}
                        <div class="k-group">
                            {set.apps.map((app) => {
                                const item = catalog?.find((one) => one.id === app.id);
                                const title = item?.title ?? app.id;
                                const sub = app.installed
                                    ? app.brought
                                        ? t.appBrought
                                        : t.appBefore
                                    : !item
                                      ? catalog
                                          ? t.appMissing
                                          : undefined
                                      : isBlocked(item)
                                        ? [t.appNoFit, item.reason].filter(Boolean).join(': ')
                                        : t.appWaits;
                                return <Row key={app.id} icon={<AppTile id={app.id} title={title} image={item?.preview?.image} kind={item?.kind} />} title={title} sub={sub} />;
                            })}
                            {broughtLinks.map((line) => (
                                <Row key={line.id} icon={<MemberTile line={line} servers={servers} catalog={[]} />} title={line.title} sub={`${t.connection} · ${t.appBrought}`} />
                            ))}
                            {beforeLinks.map((one) => (
                                <Row
                                    key={one.id}
                                    icon={<MemberTile line={{ kind: 'connection', id: one.id, title: one.title }} servers={servers} catalog={[]} />}
                                    title={one.title}
                                    sub={`${t.connection} · ${t.appBefore}`}
                                />
                            ))}
                        </div>
                    </WinSection>
                )}

                <WinSection title={t.skillsTitle(set.skills.length)}>
                    <div class="k-group">
                        {set.skills.map((skill) => (
                            <Row key={skill.name} title={skill.name} sub={skill.description || undefined} value={skill.on ? undefined : t.off} />
                        ))}
                    </div>
                    <p class="k-small">{t.skillsNote}</p>
                </WinSection>

                {where && (
                    <WinSection title={t.whereTitle}>
                        <p class="k-sub">
                            {(where.from === 'github' && where.repo
                                ? [t.whereGithub(where.repo), where.path ? t.wherePath(where.path) : '', where.commit ? t.whereCommit(where.commit.slice(0, 7)) : '']
                                : [where.from === 'zip' ? t.whereZip : t.whereFolder]
                            )
                                .concat(t.wherePlugin(where.plugin))
                                .filter(Boolean)
                                .join(', ')}
                        </p>
                        {where.notTaken.length > 0 && <NotTaken lines={where.notTaken} />}
                    </WinSection>
                )}

                <WinSection title={t.removeTitle}>
                    <div class="k-group">
                        <DangerRow onClick={() => setRemoving('set')}>{t.remove}</DangerRow>
                        {set.brought && admin && <DangerRow onClick={() => setRemoving('all')}>{t.removeAll}</DangerRow>}
                    </div>
                    {set.brought && admin && <p class="k-small">{t.removeNote}</p>}
                </WinSection>
            </Sheet>
            {adding && mcp && (
                <AddMcpWindows
                    presets={mcp.presets}
                    callback={mcp.callback}
                    start={adding}
                    onClose={() => setAdding(null)}
                    onAdded={(fresh) => {
                        setAdding(null);
                        added(fresh);
                    }}
                />
            )}
            {offer && (
                <OwnServerStep
                    offer={offer}
                    onClose={() => setOffer(null)}
                    onAdded={(fresh) => {
                        setOffer(null);
                        added(fresh);
                    }}
                />
            )}
            {server && (
                <McpServerWindow
                    server={server}
                    callback={mcp?.callback ?? ''}
                    onClose={() => setServer(null)}
                    onChanged={(fresh) => {
                        if (fresh) setServer(fresh);
                        void readMcp();
                    }}
                />
            )}
            {removing && (
                <RemovalWindow
                    set={set}
                    all={removing === 'all'}
                    servers={servers}
                    catalog={catalog ?? []}
                    onClose={() => setRemoving(null)}
                    onRemoved={onRemoved}
                />
            )}
        </>
    );
}

/** What of a plugin was not taken: a plain line, then the paths as the hub names them. */
function NotTaken({ lines }: { lines: string[] }) {
    const t = tr.sets;
    return (
        <>
            <p class="k-field-label">{t.notTakenTitle}</p>
            <p class="k-small">{t.notTakenNote}</p>
            <ul class="k-set-agent-points k-set-agent-address k-mono">
                {lines.map((line) => (
                    <li key={line}>{line}</li>
                ))}
            </ul>
        </>
    );
}

/**
 * The removal window (§4, the scheme's screen 6): the skills that go, then the icons and titles of what goes and of what
 * stays, each kept one with its reason. «Удалить набор» keeps every app and connection; «Удалить набор и его
 * приложения» takes what this set brought and no other set needs.
 */
function RemovalWindow({
    set,
    all,
    servers,
    catalog,
    onClose,
    onRemoved,
}: {
    set: SetView;
    all: boolean;
    servers: McpServer[];
    catalog: CatalogEntry[];
    onClose: () => void;
    onRemoved: () => void;
}) {
    const t = tr.sets;
    const [removal, setRemoval] = useState<SetRemoval | null>(null);
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    useEffect(() => {
        api.setRemoval(set.id)
            .then(setRemoval)
            .catch((e) => setError(problemOf(e)));
    }, [set.id]);
    const go = async () => {
        setBusy(true);
        setError(null);
        try {
            await api.removeSet(set.id, all);
            onRemoved();
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    const why = (line: SetMemberLine): string | undefined =>
        line.why === 'before' ? t.whyBefore : line.why === 'needed' ? t.whyNeeded(line.by ?? '') : line.why === 'built_in' ? t.whyBuiltIn : undefined;
    const going = all && removal ? removal.goes : [];
    const kept = removal ? (all ? removal.stays : [...removal.goes, ...removal.stays]) : [];
    const signIns = going.filter((line) => line.kind === 'connection').map((line) => line.title);
    const back = all
        ? [set.source === 'person' ? t.backPlugin : '', t.backAll, signIns.length > 0 ? t.backSignIn(formatList(signIns)) : ''].filter(Boolean).join(' ')
        : set.source === 'catalog'
          ? t.backCatalog
          : t.backPlugin;
    const row = (line: SetMemberLine, sub?: string) => (
        <Row key={`${line.kind}:${line.id}`} icon={<MemberTile line={line} servers={servers} catalog={catalog} />} title={line.title} sub={sub} />
    );
    return (
        <Sheet
            title={all ? t.removeAllAsk : t.removeAsk(set.title)}
            about={all ? t.removeAllAskText : t.removeAskText}
            onClose={onClose}
            footer={
                <>
                    <span class="k-win-grow" />
                    <Button kind="ghost" onClick={onClose}>
                        {t.cancel}
                    </Button>
                    <Button kind="danger" busy={busy} disabled={!removal || busy} onClick={() => void go()}>
                        {all ? t.removeAllOk : t.remove}
                    </Button>
                </>
            }
        >
            {!removal && !error && <SkeletonRows rows={3} label={t.reading} />}
            {removal && (
                <>
                    <WinSection title={t.goesSkills(removal.skills.length)}>
                        <ul class="k-set-agent-points">
                            {removal.skills.map((name) => (
                                <li key={name}>{name}</li>
                            ))}
                        </ul>
                    </WinSection>
                    {going.length > 0 && (
                        <WinSection title={t.goesApps(going.length)} group>
                            {going.map((line) => row(line, line.kind === 'connection' ? t.goesConnection : t.goesApp))}
                        </WinSection>
                    )}
                    {kept.length > 0 && (
                        <WinSection title={all ? t.stays(kept.length) : t.staysApps(kept.length)} group>
                            {kept.map((line) => row(line, all ? why(line) : undefined))}
                        </WinSection>
                    )}
                    <p class="k-small">{back}</p>
                </>
            )}
            <Problem text={error} />
        </Sheet>
    );
}

/** Where the person's plugin comes from, as the hub answered: a list to pick one of it is posted again the same way. */
type From = { github: string } | { zip: File } | { folder: string };

/**
 * «Добавить плагин Claude» (§5): a GitHub link, a `.zip`, or for the admin a folder of a computer hub. A marketplace's
 * list asks to pick one plugin; one that lives in another repository is read from its own link. After it: the set and
 * what of the plugin was not taken, said plainly.
 */
export function ImportWindow({ onClose, onImported, onOpen }: { onClose: () => void; onImported: (set: SetView) => void; onOpen?: (id: string) => void }) {
    const t = tr.sets;
    const panel = usePanel();
    // The folder way: the admin's, and only where the hub is a computer (the hub refuses it on the speaker).
    const folderWay = isAdmin() && panel.health?.placement?.role !== 'station';
    const [link, setLink] = useState('');
    const [folder, setFolder] = useState('');
    const [busy, setBusy] = useState<string | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [answer, setAnswer] = useState<SetImport | null>(null);
    const [from, setFrom] = useState<From | null>(null);
    const archive = useRef<HTMLInputElement>(null);
    const send = async (key: string, way: From, plugin?: string, commit?: string) => {
        setBusy(key);
        setError(null);
        try {
            const result =
                'zip' in way
                    ? await api.importSetZip(way.zip, plugin)
                    : 'github' in way
                      ? await api.importSet({ github: way.github, ...(plugin ? { plugin } : {}), ...(commit ? { commit } : {}) })
                      : await api.importSet({ folder: way.folder, ...(plugin ? { plugin } : {}) });
            setFrom(way);
            setAnswer(result);
            if (result.status === 'imported') onImported(result.set);
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(null);
        }
    };
    const again = () => {
        setAnswer(null);
        setFrom(null);
        setError(null);
    };
    const imported = answer?.status === 'imported' ? answer : null;
    const choose = answer?.status === 'choose' ? answer : null;
    return (
        <Sheet
            title={t.importTitle}
            about={t.importAbout}
            onClose={onClose}
            footer={
                imported ? (
                    <>
                        <Button onClick={again}>{t.importAgain}</Button>
                        <span class="k-win-grow" />
                        {onOpen && (
                            <Button kind="dark" onClick={() => onOpen(imported.set.id)}>
                                {t.importOpen}
                            </Button>
                        )}
                    </>
                ) : undefined
            }
        >
            {imported ? (
                <>
                    <p class="k-lead" role="status">
                        {t.importDone(imported.set.title)} {t.importSkills(imported.set.skills.length)}
                    </p>
                    <GreenLine />
                    {imported.notTaken.length > 0 && <NotTaken lines={imported.notTaken} />}
                </>
            ) : choose && from ? (
                <>
                    <p class="k-sub">{t.importChoose}</p>
                    <div class="k-group">
                        {choose.plugins.map((plugin) => (
                            <Row
                                key={plugin.name}
                                title={plugin.title}
                                sub={[plugin.description, plugin.link ? t.importElsewhere(plugin.link) : ''].filter(Boolean).join(' · ') || undefined}
                                end={
                                    <Button
                                        busy={busy === plugin.name}
                                        disabled={busy !== null}
                                        onClick={() => void (plugin.link ? send(plugin.name, { github: plugin.link }) : send(plugin.name, from, plugin.name, choose.commit))}
                                    >
                                        {t.importPick}
                                    </Button>
                                }
                            />
                        ))}
                    </div>
                    <div>
                        <Button kind="ghost" onClick={again}>
                            {t.cancel}
                        </Button>
                    </div>
                </>
            ) : (
                <>
                    <WinSection title={t.importGithub}>
                        <form
                            class="k-set-agent-find"
                            onSubmit={(event) => {
                                event.preventDefault();
                                if (link.trim()) void send('github', { github: link.trim() });
                            }}
                        >
                            <Input aria-label={t.importGithub} placeholder={t.importGithubPlaceholder} value={link} spellcheck={false} onInput={(event) => setLink(event.currentTarget.value)} />
                            <Button type="submit" kind="dark" busy={busy === 'github'} disabled={!link.trim() || busy !== null}>
                                {t.importGo}
                            </Button>
                        </form>
                        <p class="k-small">{t.importGithubNote}</p>
                    </WinSection>
                    <WinSection title={t.importZip}>
                        <div>
                            <Button busy={busy === 'zip'} disabled={busy !== null} onClick={() => archive.current?.click()}>
                                {busy === 'zip' ? t.importReading : t.importZipPick}
                            </Button>
                            <input
                                ref={archive}
                                type="file"
                                accept=".zip,application/zip"
                                hidden
                                onChange={(event) => {
                                    const input = event.currentTarget as HTMLInputElement;
                                    const file = input.files?.[0];
                                    input.value = '';
                                    if (file) void send('zip', { zip: file });
                                }}
                            />
                        </div>
                        <p class="k-small">{t.importZipNote}</p>
                    </WinSection>
                    {folderWay && (
                        <WinSection title={t.importFolder}>
                            <form
                                class="k-set-agent-find"
                                onSubmit={(event) => {
                                    event.preventDefault();
                                    if (folder.trim()) void send('folder', { folder: folder.trim() });
                                }}
                            >
                                <Input mono aria-label={t.importFolder} placeholder={t.importFolderPlaceholder} value={folder} spellcheck={false} onInput={(event) => setFolder(event.currentTarget.value)} />
                                <Button type="submit" busy={busy === 'folder'} disabled={!folder.trim() || busy !== null}>
                                    {t.importGo}
                                </Button>
                            </form>
                            <p class="k-small">{t.importFolderNote}</p>
                        </WinSection>
                    )}
                    {busy && busy !== 'zip' && (
                        <p class="k-sub" role="status">
                            {t.importReading}
                        </p>
                    )}
                </>
            )}
            <Problem text={error} />
        </Sheet>
    );
}
