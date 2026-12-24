// What a set's page (apppage/set.tsx) and the group «Наборы» of «Мои» (agent-sets.tsx) share (docs/plans/connections.md,
// §4 and §5): the green line of its texts, what of a plugin was not taken, the window of the approved scheme (screen 6)
// that says what goes and what stays before a set is removed.

import { useEffect, useState } from 'preact/hooks';

import { CatalogEntry, McpServer, SetMemberLine, SetRemoval, SetView, api, can, problemOf, sessionStore } from '../../api';
import { formatList, tr } from '../../i18n';
import { Button, Row, SkeletonRows } from '../../kit/parts';
import { Sheet, WinSection } from '../../ui/sheet';
import { AppTile } from '../apps-list';
import { ConnectionTile, Problem } from '../connectors';
import '../../kit/areas/set-agent.css';

/** The second removal button and a plugin's folder are the admin's (apps are theirs). */
export const isAdmin = (): boolean => can('plugins.manage') && sessionStore.get()?.role === 'admin';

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

/** A connection's or an app's tile in a set's lists. */
export function MemberTile({ line, servers, catalog }: { line: Pick<SetMemberLine, 'kind' | 'id' | 'title'>; servers: McpServer[]; catalog: CatalogEntry[] }) {
    if (line.kind === 'connection') {
        const server = servers.find((entry) => entry.id === line.id);
        return <ConnectionTile brand={server?.brand ?? undefined} cardIcon={server?.card?.icon} title={line.title} />;
    }
    const entry = catalog.find((item) => item.id === line.id);
    return <AppTile id={line.id} title={line.title} image={entry?.preview?.image} kind={entry?.kind} />;
}

/** What of a plugin was not taken: a plain line, then the paths as the hub names them. */
export function NotTaken({ lines }: { lines: string[] }) {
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
export function RemovalWindow({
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
