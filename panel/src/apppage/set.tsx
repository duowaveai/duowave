// The page of a set (docs/plans/app-windows.md, stage 6; docs/plans/connections.md, §4 and §5): what agents learn from
// it, the services it works with, the apps that come with it. A set of the catalog and one a person brought in as a
// Claude plugin have the same page; the second has no catalog entry and says where it came from.

import type { ComponentChildren } from 'preact';
import { useEffect, useState } from 'preact/hooks';

import { type CatalogEntry, type McpPreset, type McpServer, type SetMemberLine, type SetServerOffer, type SetView, api } from '../api';
import { rightNames } from '../bus/rights';
import { formatList, language, tr } from '../i18n';
import { KCheck, KFolder, KPlug, KPower, KSparkle, KText, KTrash, KUser, KShieldCheck, KShield } from '../kit/icons';
import { Button, Row, RowGroup, State } from '../kit/parts';
import { BIG_MB, downloadMb } from '../magicplace/plan';
import { isBlocked, isInstalled } from '../screens/catalog';
import { ConnectionMark, ConnectionTile } from '../screens/connectors';
import { OwnServerStep } from '../screens/mcp';
import { useMcpView } from '../screens/mcp-parts';
import { NotTaken, RemovalWindow, skillName } from '../screens/set/set-parts';
import { usePanel } from '../shell/context';
import { ConnectionPage } from './connection';
import { AboutFold, VersionsFold } from './folds';
import type { PageModel } from './model';
import { ActRow, Beside, Call, Facts, Fold, Folds, Line, Part, Picture, type Fact } from './parts';
import { Blocked, Frame, News, Warnings, besideRun, sizeWords, type Main } from './shared';
import { inOneLine, splitText } from './text';

/** So many skills stand at once, the rest behind «Все N скиллов». */
const SKILLS = 6;

interface Skill {
    name: string;
    title: string;
    line?: string;
    /** The whole of it as its author wrote it (owner's choice 16.12: as is). */
    about?: string;
    off?: boolean;
}

/** The skills of a set: from the home when it is here, else from the catalog; the long texts are the catalog's. */
function skillsOf(page: PageModel, set: SetView | null): Skill[] {
    const list = page.entry?.set;
    const texts = Array.isArray(list?.skillTexts) ? list.skillTexts : [];
    const textOf = (name: string) => texts.find((one) => one.name === name);
    if (set) return set.skills.map((skill) => ({ name: skill.name, title: skill.name, line: skill.description || textOf(skill.name)?.description, about: textOf(skill.name)?.about, off: !skill.on }));
    return (Array.isArray(list?.skills) ? list.skills : []).map((skill) => {
        const name = skillName(skill);
        const said = typeof skill === 'string' ? undefined : skill;
        return { name, title: said?.title ?? name, line: textOf(name)?.description ?? said?.description, about: textOf(name)?.about };
    });
}

/** What an app of the set asks for and downloads: the set's button puts it in and gives it that. */
function costOf(items: CatalogEntry[]): Array<string | null> {
    const names = rightNames([...new Set(items.flatMap((item) => item.permissions ?? []))]);
    const load = items.reduce((sum, item) => sum + downloadMb(item), 0);
    return [names && tr.rights.asks(names), load >= BIG_MB ? tr.appPage.loadsSize(sizeWords(load)) : null];
}

/** The set as the home keeps it; null: it is not here, or the hub is another one. */
function useHomeSet(page: PageModel, given?: SetView | null) {
    const panel = usePanel();
    const [set, setSet] = useState<SetView | null>(given ?? null);
    const on = !page.station;
    const read = async (): Promise<void> => {
        const all = await api.sets().catch(() => null);
        if (all) setSet(all.sets.find((one) => one.id === page.id) ?? null);
    };
    useEffect(() => {
        if (on) void read();
    }, [on, page.id, panel.version, page.run?.state, page.run?.installed]);
    return { set, setSet, read };
}

export function SetPage({ page: given, home, onClose, onRemoved }: { page: PageModel; home?: SetView | null; onClose: () => void; onRemoved?: () => void }) {
    const t = tr.appPage;
    const s = tr.sets;
    const panel = usePanel();
    const { set, setSet, read } = useHomeSet(given, home);
    // A person's own set is not a package of the catalog: it is here because the home has it.
    const page: PageModel = set && !given.run ? { ...given, here: true, first: false, title: set.title, stage: !set.on ? 'off' : given.stage === 'update' ? 'update' : 'have' } : given;
    const { entry, run, stage, first } = page;
    const mcp = useMcpView();
    const [all, setAll] = useState(false);
    const [adding, setAdding] = useState<McpPreset | null>(null);
    const [offer, setOffer] = useState<SetServerOffer | null>(null);
    const [removing, setRemoving] = useState<'set' | 'all' | null>(null);
    /** What the set brought, as the hub remembers it: its connections show among its apps. */
    const [members, setMembers] = useState<SetMemberLine[]>([]);
    useEffect(() => {
        if (!set) return setMembers([]);
        api.setRemoval(set.id).then(
            (removal) => setMembers([...removal.goes, ...removal.stays]),
            () => setMembers([]),
        );
    }, [set]);

    const skills = skillsOf(page, set);
    const cards = mcp.view?.presets ?? [];
    const servers = mcp.view?.servers ?? [];
    const cardOf = (id: string): McpPreset | undefined => cards.find((card) => card.id === id) ?? servers.find((server) => server.card?.id === id)?.card;
    const works = (set?.worksWith ?? entry?.set?.worksWith ?? []).map((group) => {
        const mine = group.cards.map(cardOf).filter((card): card is McpPreset => !!card);
        const connected = 'connected' in group ? (group.connected as SetView['worksWith'][number]['connected']) : [];
        const ids = new Set(mine.map((card) => servers.find((server) => server.preset === card.id)?.id));
        return { category: group.category, cards: mine, others: connected.filter((one) => !ids.has(one.id)), closed: connected.some((one) => !one.agents) };
    });
    const services = works.flatMap((group) => group.cards).length;

    // The apps of the set: what comes with it, what is here already, what does not fit and why.
    const appIds = [...new Set([...(set?.apps.map((app) => app.id) ?? []), ...(entry?.set?.apps ?? [])])];
    const apps = appIds.map((id) => {
        const item = page.all.find((one) => one.id === id);
        const mine = set?.apps.find((app) => app.id === id);
        const here = mine?.installed ?? (!!item && isInstalled(item));
        const sub = here
            ? mine
                ? mine.brought
                    ? s.appBrought
                    : s.appBefore
                : s.appThere
            : !item
              ? s.appMissing
              : isBlocked(item)
                ? [s.appNoFit, item.reason].filter(Boolean).join(': ')
                : inOneLine([page.here ? s.appWaits : t.pairWill, ...costOf([item])], language());
        return { id, item, title: item?.title ?? id, sub, here, comes: !here && !!item && !isBlocked(item), brought: !!mine?.brought };
    });
    // «В наборе появилось» (§4 «Updates»): an app the set names that is not here, that it did not bring before and that
    // fits. A newer set installs nothing by itself: the button puts in these alone.
    const fresh = page.here && page.manage && stage !== 'run' ? apps.filter((app) => app.comes && !app.brought) : [];
    const brought = members.filter((member) => member.kind === 'connection');

    const turn = (on: boolean): void => void page.act('on', async () => setSet(await api.switchSet(page.id, on)));
    const update: Main | null = entry?.state === 'update' && page.manage ? { label: tr.magicplace.update, kind: 'accent', act: page.update } : null;
    const main = ((): Main | null => {
        if (stage === 'before') return page.manage ? { label: tr.magicplace.add, busy: page.busy === 'install', disabled: !entry, act: () => void page.install() } : null;
        if (stage === 'failed') return page.manage ? { label: t.retry, act: page.retry } : null;
        if (stage === 'update') return update;
        if (stage === 'off' && set) return { label: tr.magicplace.switchOn, busy: page.busy === 'on', act: () => turn(true) };
        return null;
    })();
    const beside = ((): ComponentChildren => {
        const going = besideRun(page, run?.what === 'update' ? t.readyVersion(entry?.version ?? '') : t.readySet);
        if (going) return going;
        if (stage === 'blocked') return null;
        if (stage === 'before') {
            if (!page.manage) return <Beside>{tr.catalog.onlyAdmin}</Beside>;
            // Its apps come with the same press: what they ask for and download is said before it.
            const said = costOf(apps.flatMap((app) => (app.comes && app.item) || [])).filter(Boolean);
            return (
                <Beside>
                    <span class="k-ap-two">
                        {said[0] ?? t.skillsInside(skills.length)}
                        {said[1] && <small>{said[1]}</small>}
                    </span>
                </Beside>
            );
        }
        if (stage === 'update') return <Beside>{t.updateTo(entry?.version ?? '')}</Beside>;
        if (stage === 'off') return <Beside tone="off">{t.setOff}</Beside>;
        return <Beside tone="ok">{t.setOn}</Beside>;
    })();

    const { line, text } = splitText(entry?.description ?? set?.description);
    const facts: Fact[] = [{ icon: KSparkle, name: t.factInside, value: t.skillsCount(skills.length) }];
    if (services > 0) facts.push({ icon: KPlug, name: t.factWorksWith, value: t.servicesCount(services) });
    const author = entry?.author?.name ?? entry?.publisher;
    if (author && author !== 'DuoWave') facts.push({ icon: KUser, name: t.factAuthor, value: author });
    if (entry && !entry.own) facts.push({ icon: KShieldCheck, name: t.factCatalog, value: 'DuoWave' });
    const where = set?.imported;
    const whereLine =
        where &&
        (where.from === 'github' && where.repo
            ? [s.whereGithub(where.repo), where.path ? s.wherePath(where.path) : '', where.commit ? s.whereCommit(where.commit.slice(0, 7)) : '']
            : [where.from === 'zip' ? s.whereZip : s.whereFolder]
        )
            .concat(s.wherePlugin(where.plugin))
            .filter(Boolean)
            .join(', ');
    /** A service connected from here is noted as the set's: its removal says so. */
    const note = (server: McpServer): void => {
        mcp.reread();
        if (page.here && !page.station)
            void api
                .noteSetMember(page.id, 'connection', server.id)
                .then(setSet)
                .catch(() => undefined);
    };
    // One skill behind «Показать все 7» is shown itself.
    const few = !all && skills.length > SKILLS + 1;
    const shown = few ? skills.slice(0, SKILLS) : skills;

    return (
        <>
            <Frame
                page={page}
                kind="set"
                line={line}
                main={main}
                extra={
                    update && stage === 'off' ? (
                        <Button kind="outline" onClick={update.act}>
                            {update.label}
                        </Button>
                    ) : null
                }
                beside={beside}
                onClose={onClose}
            >
                {stage === 'blocked' && <Blocked page={page} />}
                <News page={page} />
                {fresh.length > 0 && (
                    <Call calm title={t.setNew} text={inOneLine([formatList(fresh.map((app) => app.title)), ...costOf(fresh.flatMap((app) => app.item ?? []))], language())}>
                        <div class="k-ap-call-end">
                            <Button kind="dark" onClick={() => void page.install({ only: fresh.map((app) => app.id) })}>
                                {tr.magicplace.install}
                            </Button>
                        </div>
                    </Call>
                )}
                {(first || page.more.length > 0) && <Warnings page={page} permissions={page.more} />}
                {first && <Facts facts={facts} />}
                {text && <p class="k-ap-text">{text}</p>}
                <p class="k-ap-calm">
                    <KShield size={18} />
                    <span>{apps.length > 0 ? s.green : t.setCalm}</span>
                </p>
                {apps.length + brought.length > 0 && (
                    <Part title={s.appsTitle}>
                        <RowGroup>
                            {apps.map((app) => (
                                <Line
                                    key={app.id}
                                    picture={<Picture id={app.id} title={app.title} image={app.item?.preview?.image ? page.api.mediaPath(app.item.preview.image) : null} kind={app.item?.kind} size={36} />}
                                    title={app.title}
                                    sub={app.sub}
                                    onClick={app.item && page.here ? () => panel.go('magicplace', 'store', app.id) : undefined}
                                />
                            ))}
                            {brought.map((member) => {
                                const server = servers.find((one) => one.id === member.id);
                                return (
                                    <Row
                                        key={member.id}
                                        icon={<ConnectionTile brand={server?.brand} cardIcon={server?.card?.icon} title={member.title} />}
                                        title={member.title}
                                        sub={s.appBrought}
                                        onClick={() => panel.go('settings', 'connections', `mcp:${member.id}`)}
                                    />
                                );
                            })}
                        </RowGroup>
                    </Part>
                )}
                {skills.length > 0 && (
                    <Part title={t.skills}>
                        <RowGroup>
                            {shown.map((skill) => (
                                <SkillLine key={skill.name} skill={skill} />
                            ))}
                            {few && (
                                <button type="button" class="k-row k-row-link k-ap-more" onClick={() => setAll(true)}>
                                    <span class="k-row-main">
                                        <span class="k-row-t">{t.skillsAll(skills.length)}</span>
                                    </span>
                                </button>
                            )}
                        </RowGroup>
                    </Part>
                )}
                {works.some((group) => group.cards.length + group.others.length > 0) && (
                    <Part title={t.services}>
                        <div class="k-ap-works">
                            {works.filter((group) => group.cards.length + group.others.length > 0).map((group) => (
                                <div key={group.category}>
                                    <span>{tr.mcp.categories[group.category] ?? group.category}</span>
                                    <div>
                                        {group.cards.map((card) => (
                                            <Service key={card.id} title={card.title} mark={<ConnectionMark brand={card.brand} cardIcon={card.icon} title={card.title} />} on={servers.some((server) => server.preset === card.id)} onClick={() => setAdding(card)} />
                                        ))}
                                        {group.others.map((one) => (
                                            <Service key={one.id} title={one.title} mark={<ConnectionMark title={one.title} />} on onClick={() => panel.go('settings', 'connections', `mcp:${one.id}`)} />
                                        ))}
                                    </div>
                                    {group.closed && <small>{s.noAgents}</small>}
                                </div>
                            ))}
                        </div>
                        <p class="k-ap-small">{t.servicesNote}</p>
                    </Part>
                )}
                {(set?.servers ?? []).length > 0 && (
                    <Part title={s.serversTitle}>
                        <p class="k-ap-small">{s.serversNote}</p>
                        <RowGroup>
                            {(set?.servers ?? []).map((one) => {
                                const address = one.url ?? [one.command ?? '', ...(one.args ?? [])].join(' ');
                                const there = servers.some((server) =>
                                    one.url ? server.url === one.url : server.command === one.command && (server.args ?? []).join(' ') === (one.args ?? []).join(' '),
                                );
                                return (
                                    <Row
                                        key={one.name}
                                        icon={<ConnectionTile title={one.name} />}
                                        title={one.name}
                                        sub={<span class="k-set-agent-address k-mono">{address}</span>}
                                        end={there ? <State tone="ok">{s.serverAdded}</State> : <Button onClick={() => setOffer(one)}>{s.serverAdd}</Button>}
                                    />
                                );
                            })}
                        </RowGroup>
                    </Part>
                )}
                <Folds>
                    {where && (
                        <Fold folds={page.folds} id="where" icon={KFolder} title={s.whereTitle} sub={whereLine}>
                            {where.notTaken.length > 0 ? <NotTaken lines={where.notTaken} /> : <p class="k-ap-small">{whereLine}</p>}
                        </Fold>
                    )}
                    {page.admin && page.view && stage !== 'run' && <VersionsFold page={page} />}
                    <AboutFold page={page} title={t.aboutSet} />
                </Folds>
                {set && stage !== 'run' && (
                    <>
                        <RowGroup>
                            {set.on && <ActRow icon={KPower} title={t.turnOff} disabled={!!page.busy} onClick={() => turn(false)} />}
                            <ActRow icon={KTrash} title={s.remove} danger disabled={!!page.busy} onClick={() => setRemoving('set')} />
                            {set.brought && page.admin && <ActRow icon={KTrash} title={s.removeAll} danger disabled={!!page.busy} onClick={() => setRemoving('all')} />}
                        </RowGroup>
                        {set.brought && page.admin && <p class="k-ap-foot">{s.removeNote}</p>}
                    </>
                )}
            </Frame>
            {adding && <ConnectionPage card={adding} callback={mcp.view?.callback} onClose={() => setAdding(null)} onAdded={note} onChanged={() => mcp.reread()} />}
            {offer && (
                <OwnServerStep
                    offer={offer}
                    onClose={() => setOffer(null)}
                    onAdded={(server) => {
                        setOffer(null);
                        if (server) note(server);
                    }}
                />
            )}
            {removing && set && (
                <RemovalWindow
                    set={set}
                    all={removing === 'all'}
                    servers={servers}
                    catalog={page.all}
                    onClose={() => setRemoving(null)}
                    onRemoved={() => {
                        setRemoving(null);
                        setSet(null);
                        page.settled();
                        page.changed();
                        (onRemoved ?? (entry ? () => void read() : onClose))();
                    }}
                />
            )}
        </>
    );
}

/** A skill: its name and what it is for; a press opens the whole of it, as its author wrote it. */
function SkillLine({ skill }: { skill: Skill }) {
    const words = (
        <span class="k-row-main">
            <span class="k-row-t">{skill.title}</span>
            {skill.line && <span class="k-row-s">{skill.line}</span>}
        </span>
    );
    const off = skill.off && <span class="k-ap-small">{tr.sets.off}</span>;
    if (!skill.about)
        return (
            <div class="k-row k-ap-line">
                <span class="k-ap-line-i">
                    <KText size={18} />
                </span>
                {words}
                {off}
            </div>
        );
    return (
        <details class="k-ap-fold is-skill">
            <summary class="k-row k-ap-line">
                <span class="k-ap-line-i">
                    <KText size={18} />
                </span>
                {words}
                {off}
            </summary>
            <p class="k-ap-skill">{skill.about}</p>
        </details>
    );
}

/** A service as a small round pill with its mark; a tick says the home has it. A press opens its page. */
function Service({ title, mark, on, onClick }: { title: string; mark: ComponentChildren; on: boolean; onClick: () => void }) {
    return (
        <button type="button" class="k-ap-service" onClick={onClick}>
            <i aria-hidden="true">{mark}</i>
            {title}
            {on && (
                <>
                    <KCheck size={14} />
                    <span class="k-hide">{tr.magicplace.connected}</span>
                </>
            )}
        </button>
    );
}
