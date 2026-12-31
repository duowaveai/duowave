// «Что умеет колонка» (docs/plans/one-interface.md, stage 8: it moved to the speaker's page, «Что уходит в Яндекс»):
// every capability, who answers it (our code, Yandex, both in turn, nobody) and how many it served. A row opens the
// choice; the change goes to the gateway at «Применить». The routes come from the speaker's API (it answers in the
// mode «Алиса» too, to set them up beforehand), the counts from /health.

import { useEffect, useState } from 'preact/hooks';
import { devMode } from '../shell/dev';

import { AccessCatalog, Health, RoutesSetting, api, can, problemOf } from '../api';
import { CAPABILITIES, CapabilityMeta, capabilityIcon } from '../capabilities';
import { capabilityIconComponent } from '../icons';
import { useOpenFolder } from '../folders/open';
import { pairOf } from '../device-word';
import { deviceWord, useHomeDevices } from '../home-devices';
import { ChoiceGroup, ChoiceRow } from '../kit/areas/set-home';
import { sizeWords } from '../kit/file-thumb';
import { KWave } from '../kit/icons';
import { Chip, Note, Row, SearchField, Section, Tile } from '../kit/parts';
import { SaveBar, Sheet } from '../ui/sheet';
import { tr } from '../i18n';

type Tone = 'ok' | 'warn' | undefined;

function routeChip(route: string | undefined): { tone: Tone; label: string } {
    const t = tr.routes;
    switch (route) {
        case 'own':
            return { tone: 'ok', label: t.pillOwn };
        case 'own,yandex':
            return { tone: 'ok', label: t.pillOwnYandex };
        case 'yandex':
            return { tone: 'warn', label: t.pillYandex };
        case 'yandex,own':
            return { tone: 'warn', label: t.pillYandexOwn };
        default:
            return { tone: undefined, label: route === 'off' ? t.pillOff : '—' };
    }
}

const MUSIC = 'music';

/** What the window offers: the values ROUTES understands. For music «свой» is a folder, so the words name it: people
 *  could not guess where it is looked for (29.12.2026). */
const options = (capability: string): Array<{ value: string; note: string }> => [
    { value: 'own', note: capability === MUSIC ? tr.routes.musicOwn : tr.routes.noteOwn },
    { value: 'own,yandex', note: capability === MUSIC ? tr.routes.musicOwnYandex : tr.routes.noteOwnYandex },
    { value: 'yandex', note: tr.routes.noteYandex },
    { value: 'off', note: tr.routes.noteOff },
];

interface Props {
    health: Health | null;
    catalog: AccessCatalog | null;
    /** The list's caption («Что умеет колонка»); who answers is said at each row. */
    title?: string;
    /** Inside a window that names it already: no caption of its own. */
    bare?: boolean;
    /** Closes the window this list is in: a device's stands over every place, the one a row leads to as well. */
    onLeave?: () => void;
}

/** Capabilities come from the gateway's catalog (a new one shows at once), the icons are the panel's. */
function capabilitiesOf(catalog: AccessCatalog | null): CapabilityMeta[] {
    if (!catalog) return CAPABILITIES;
    return catalog.capabilities.map((capability) => ({
        name: capability.id,
        title: capability.title,
        icon: capabilityIcon(capability.id),
    }));
}

/** The home's own music, as the bus names its folder. */
const MUSIC_FOLDER = 'files/home/Music';

/** The folder «свой» plays from: how much is in it, and the way there. A hub without «Папки» (the speaker) has no row. */
function MusicFolder({ from, onSpeaker, onLeave }: { from: string; onSpeaker: boolean; onLeave?: () => void }) {
    const openFolder = useOpenFolder(from);
    const home = useHomeDevices().view;
    const [size, setSize] = useState<Awaited<ReturnType<typeof api.folderSize>> | null>(null);
    useEffect(() => {
        api.folderSize(MUSIC_FOLDER)
            .then(setSize)
            .catch(() => setSize(null));
    }, []);
    // A hub on a speaker has no room for songs: with no computer giving its folder there is nowhere to send a person.
    if (!size || (onSpeaker && !size.files && !size.also)) return null;
    const giver = home?.devices.find((device) => device.kind === 'computer' && device.name === size.also);
    const also = size.also && pairOf(tr.routes.musicAlso, giver ? deviceWord(giver, false) : 'computer')(size.also);
    const lines = [size.files && tr.folders.sizeLine(size.files, sizeWords(size.bytes), size.partial), also];
    return (
        <Section label={tr.routes.musicFolder} group>
            <Row
                icon={
                    <Tile>
                        <KWave size={16} />
                    </Tile>
                }
                title={tr.routes.musicFolder}
                sub={lines.filter(Boolean).join('. ') || tr.routes.musicEmpty}
                onClick={() => {
                    onLeave?.();
                    openFolder(MUSIC_FOLDER);
                }}
            />
        </Section>
    );
}

export function RoutesScreen({ health, catalog, title = tr.routes.whoAnswers, bare = false, onLeave }: Props) {
    const served = health?.skills?.served;
    const implemented = health?.skills?.implemented;
    const mayEdit = can('routes.edit');
    const [filter, setFilter] = useState('');
    const [sheet, setSheet] = useState<CapabilityMeta | null>(null);
    /** Chosen and not applied yet: «станет … вместо …» waits for «Применить». */
    const [pending, setPending] = useState<string | null>(null);
    const [setting, setSetting] = useState<RoutesSetting | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [saving, setSaving] = useState(false);
    const close = (): void => {
        setSheet(null);
        setPending(null);
    };
    // The routes from the speaker's API; the counts from /health.
    useEffect(() => {
        api.routes()
            .then(setSetting)
            .catch(() => setSetting(null));
    }, [health]);
    const routes = setting?.routes ?? health?.skills?.routes;
    const isDefault = setting?.isDefault ?? null;
    const own = health?.panelMode === 'own';
    if (!routes) return <Section title={bare ? undefined : title} label={title}>{<Note>{tr.routes.waitingGateway}</Note>}</Section>;
    const needle = filter.trim().toLowerCase();
    const rows = capabilitiesOf(catalog).filter((capability) => !needle || capability.title.toLowerCase().includes(needle));
    /** The change goes to the gateway; the chip follows from the /health poll (≤3 s). */
    const apply = async (capability: CapabilityMeta, value: string) => {
        setSaving(true);
        setError(null);
        try {
            const result = await api.setRoutes({ ...routes, [capability.name]: value });
            setSetting({ routes: result.routes, isDefault: false });
            close();
            if (result.problems.length) setError(result.problems.join(' '));
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setSaving(false);
        }
    };
    const notes = [
        health?.mode === 'relay' ? tr.routes.relayNote : '',
        own ? tr.routes.ownNote : '',
        mayEdit ? tr.routes.mayEditNote : tr.routes.adminOnlyNote,
        // `.env` and the default are the system's words: only in the developer layer (docs/plans/panel-rebuild.md).
        devMode() ? `${tr.routes.envDefault}${isDefault === false ? tr.routes.envChanged : isDefault === true ? tr.routes.envIsDefault : ' '}` : '',
        tr.routes.count(rows.length),
    ].join('');
    return (
        <Section title={bare ? undefined : title} label={title}>
            <SearchField value={filter} onInput={setFilter} placeholder={tr.routes.search} label={tr.routes.searchLabel} />
            {rows.length === 0 ? (
                <Note>{tr.routes.nothingFound}</Note>
            ) : (
                <div class="k-group">
                    {rows.map((capability) => {
                        const route = routes[capability.name];
                        const chip = routeChip(route);
                        const counts = served?.[capability.name];
                        const mine = counts?.own ?? 0;
                        const yandex = counts?.yandex ?? 0;
                        const hasOwn = implemented?.[capability.name] === true;
                        const Icon = capabilityIconComponent(capability.icon);
                        return (
                            <Row
                                key={capability.name}
                                icon={
                                    <Tile>
                                        <Icon size={16} />
                                    </Tile>
                                }
                                title={capability.title}
                                sub={!served ? '—' : mine + yandex > 0 ? tr.routes.served(mine, yandex) : hasOwn ? tr.routes.noRequests : tr.routes.noOwnImplementation}
                                value={<Chip tone={chip.tone}>{chip.label}</Chip>}
                                label={`${capability.title}: ${chip.label}${mayEdit ? tr.routes.changeSuffix : ''}`}
                                onClick={() => setSheet(capability)}
                            />
                        );
                    })}
                </div>
            )}
            <p class="k-sub">{notes}</p>
            {error && <Note tone="danger">{error}</Note>}
            {sheet && (
                <Sheet
                    title={sheet.title}
                    meta={<Chip tone={routeChip(routes[sheet.name]).tone}>{routeChip(routes[sheet.name]).label}</Chip>}
                    onClose={close}
                    footer={
                        pending ? (
                            <SaveBar
                                dirty
                                busy={saving}
                                what={tr.routes.willBecome(routeChip(pending).label, routeChip(routes[sheet.name]).label)}
                                saveLabel={tr.routes.apply}
                                onRevert={() => setPending(null)}
                                onSave={() => void apply(sheet, pending)}
                            />
                        ) : undefined
                    }
                >
                    <ChoiceGroup label={tr.routes.sheetLabel(sheet.title)}>
                        {options(sheet.name).map((option) => {
                            const current = routes[sheet.name] === option.value;
                            const marked = pending === option.value || (current && !pending);
                            return (
                                <ChoiceRow
                                    key={option.value}
                                    checked={marked}
                                    disabled={saving || !mayEdit}
                                    title={routeChip(option.value).label}
                                    sub={
                                        own && option.value.includes('yandex') ? (
                                            <span class="k-set-home-lines">
                                                <span>{option.note}</span>
                                                <span>{tr.routes.withoutYandexInOwn}</span>
                                            </span>
                                        ) : (
                                            option.note
                                        )
                                    }
                                    onPick={() => setPending(current ? null : option.value)}
                                />
                            );
                        })}
                    </ChoiceGroup>
                    {sheet.name === MUSIC && <MusicFolder from={title} onSpeaker={health?.placement?.role === 'station'} onLeave={onLeave} />}
                    {!mayEdit && <p class="k-sub">{tr.routes.adminOnly}</p>}
                </Sheet>
            )}
        </Section>
    );
}
