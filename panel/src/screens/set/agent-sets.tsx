// «Наборы» on the page «Агент», next to «Скиллы» (docs/plans/connections.md, §4 and §5): the home's sets. One opens
// its page (apppage/set.tsx), the same as in the catalog. «Добавить плагин Claude» brings a plugin in as a set. An older
// gateway answers 404: the section is not shown.

import { useEffect, useRef, useState } from 'preact/hooks';

import { SetImport, SetView, api, problemOf } from '../../api';
import { AppPage } from '../../apppage/page';
import { tr } from '../../i18n';
import { KPlus } from '../../kit/icons';
import { Button, Input, Note, Row, Section, State, Tile } from '../../kit/parts';
import { usePanel } from '../../shell/context';
import { Sheet, WinSection } from '../../ui/sheet';
import { ConnectionTile, Problem } from '../connectors';
import { GreenLine, NotTaken, isAdmin } from './set-parts';
import '../../kit/areas/set-agent.css';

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
    // `#/settings/agent/set:<id>` opens a set's window: the install wizard's «Открыть набор». Since the simpler hub the
    // sets are a group of «Мои», and that address leads to `#/cube/mine/set:<id>`.
    useEffect(() => {
        const asked = panel.openConnector;
        if (!asked?.startsWith('set:')) return;
        setWanted(asked.slice(4));
        panel.connectorOpened();
    }, [panel.openConnector]);
    const linkedSet = panel.link.section === 'cube' && panel.link.item?.startsWith('set:') ? panel.link.item.slice(4) : null;
    useEffect(() => {
        if (linkedSet) setWanted(linkedSet);
    }, [linkedSet]);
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
                <AppPage
                    id={set.id}
                    title={set.title}
                    given={{ set, onChanged: () => void reread() }}
                    onClose={() => setOpen(null)}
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
