// «Все персонажи» (docs/plans/one-interface.md, stage 6; page «Персонаж», `#/settings/character/all`): the installed
// characters, those of the catalog not installed yet, and «Собрать своего» at the end. A character is a manner (its
// text and regulators), a voice and a look (docs/plans/characters.md). The catalog here is the one of «Приложения» →
// «Каталог», cut to characters (screens/catalog.tsx). A row opens the character's card as a window
// (`#/settings/character/<id>`): the greeting, the manner, the voice, «Выбрать», the update, the text and «Удалить».
// A voice without its model opens the window «нужна модель». A link with `?install` opens the catalog's card of a
// character not installed yet; after the install, the character and the window of the model.

import type { ComponentChildren } from 'preact';
import { useEffect, useRef, useState } from 'preact/hooks';

import {
    ActiveCharacter,
    ApiError,
    CatalogEntry,
    CharacterTone,
    CharacterView,
    CharactersView,
    ModelsView,
    PersonaInfo,
    api,
    installApi,
    can,
    isTight,
    needsOf,
    problemOf,
} from '../api';
import { useAudio } from '../audio';
import { tr } from '../i18n';
import { Mark } from '../kit/frame';
import { KApps, KGlobe, KPlay, KPlus, KStop } from '../kit/icons';
import { speaksHere } from '../magicplace/filters';
import {
    Button,
    Chip,
    ChipButton,
    Chips,
    DangerRow,
    IconButton,
    Note,
    Progress,
    Row,
    RowGroup,
    Section,
    Segments,
    SkeletonRows,
    State,
    Tile,
} from '../kit/parts';
import { useLinkedItem, usePanel } from '../shell/context';
import { diffText } from '../ui/diff';
import { Avatar, markOf, safeColor, useMediaUrl } from '../ui/media';
import { useNeedsFlow, voicePill } from '../ui/needs';
import { Sheet } from '../ui/sheet';
import { WidgetProblem, WidgetSkeleton } from '../ui/widget';
import { byMode } from '../words';
import {
    CatalogEntrySheet,
    PackageActions,
    canManage,
    catalogOpen,
    catalogStatus,
    entryPills,
    feedLines,
    isInstalled,
    isBlocked,
    useCatalog,
    useEngines,
    usePackageActions,
} from './catalog';
import { MANNERS, hasManners, mannerOf, mannerTitle, withManner } from './manners';
import { type CharNote, NoteLine, PersonaEditor, PersonaTab } from './persona';
import { OwnVoiceRows, VoiceWizard } from './voice-lab';
import '../kit/areas/set-char.css';

/** The id of «Собрать своего» in the address: `#/settings/character/own`. */
export const OWN = 'own';

/** The gallery itself in the address of the one interface: `#/settings/character/all`. */
export const ALL = 'all';

/** A word under a character: «нужна модель · 4 ГБ», «новая версия». */
interface Tag {
    text: string;
    tone?: 'ok' | 'warn' | 'outline';
}

/** The tone of a former pill class (ui/needs.tsx, screens/catalog.tsx give them): amber asks for a look. */
function tagOf(pill: { text: string; cls: string }): Tag {
    return {
        text: pill.text,
        tone: pill.cls === 'pill-yandex' || pill.cls === 'pill-error' ? 'warn' : pill.cls === 'pill-own' ? 'ok' : undefined,
    };
}

/** A character by the id in the address: its own id (`p-6dbdfc39330b:arthur`, `alice`) or its package's (the site leads so). */
function findCharacter(list: CharacterView[], item: string): CharacterView | undefined {
    return list.find((entry) => entry.id === item) ?? list.find((entry) => entry.package?.id === item);
}

/** The package's new text of the character, if the gateway sent it; else the text of its card (persona.presets). */
function updateText(active: ActiveCharacter | null, persona: PersonaInfo | null, id: string): string | null {
    const update = active?.update;
    if (typeof update === 'string') return update;
    if (update && typeof update === 'object' && update.text) return update.text;
    return persona?.presets.find((preset) => preset.id === id)?.text ?? null;
}

/** The words under a character's row: needs a model, downloads, does not go here, a new version, not from the catalog. */
function characterTags(character: CharacterView, active: ActiveCharacter | null, entry?: CatalogEntry): Tag[] {
    const tags: Tag[] = [];
    const speaking = active?.id === character.id;
    if (entry?.state === 'update' || (speaking && active?.update)) tags.push({ text: tr.characters.newVersion, tone: 'outline' });
    if (character.problem) tags.push({ text: tr.characters.pillDoesntFit });
    const voice = voicePill(character.voice);
    if (voice) tags.push(tagOf(voice));
    // Whose voice it is nobody checked (an own source): said before anything else about the package.
    if (character.voiceOrigin === 'unknown') tags.push({ text: tr.characters.voiceNotChecked, tone: 'warn' });
    else if (character.package && !character.package.verified) tags.push({ text: tr.characters.notFromCatalog });
    return tags.slice(0, 2);
}

/** The words of a row under its line. */
function Tags({ tags }: { tags: Tag[] }) {
    if (tags.length === 0) return null;
    return (
        <span class="k-set-char-tags">
            {tags.map((tag) => (
                <Chip key={tag.text} tone={tag.tone}>
                    {tag.text}
                </Chip>
            ))}
        </span>
    );
}

/**
 * The face of a character in a row and in a window: the DiVi mark for the built-in one (as on top of every screen),
 * else its picture, or its first letter on its own colour.
 */
export function CharAvatar({
    character,
    title,
    src,
    color,
    size = 32,
}: {
    character?: { id: string; builtin: boolean } | null;
    title: string;
    src?: string | null;
    color?: string | null;
    size?: 32 | 44;
}) {
    const url = useMediaUrl(src);
    if (!url && character?.builtin && character.id === 'alice') return <Mark size={size} />;
    const tint = safeColor(color);
    return (
        <span
            class={`k-set-char-ava${size === 44 ? ' is-lg' : ''}${tint && !url ? ' is-tinted' : ''}`}
            style={tint ? { '--k-set-char-tint': tint } : undefined}
            aria-hidden="true"
        >
            {url ? <img src={url} alt="" /> : (title.trim()[0] ?? '?').toUpperCase()}
        </span>
    );
}

/** ▶ a sample phrase: heard before the install and without the voice's model. One sound plays at a time. */
export function PlaySample({ id, url, label }: { id: string; url?: string | null; label: string }) {
    const audio = useAudio();
    if (!url) return null;
    const key = `media:${id}:${url}`;
    const playing = audio.playing === key;
    return (
        <IconButton
            icon={playing ? KStop : KPlay}
            label={playing ? tr.ui.stop : tr.ui.listen(label)}
            aria-pressed={playing}
            onClick={(event) => {
                event.stopPropagation();
                void audio.toggle(key, () => api.media(url));
            }}
        />
    );
}

/** The regulators of a character, one row each: «Ирония: без шуток · в меру · с искоркой». */
export function Regulators({
    tones,
    positions,
    onPick,
    disabled,
}: {
    tones: CharacterTone[];
    positions: Record<string, number>;
    onPick: (id: string, at: number) => void;
    disabled?: boolean;
}) {
    return (
        <>
            {tones.map((tone) => (
                <div key={tone.id} class="k-row k-set-char-wrap">
                    <span class="k-row-main">
                        <span class="k-row-t">{tone.title}</span>
                    </span>
                    <Segments
                        role="group"
                        size="sm"
                        label={tone.title}
                        value={String(positions[tone.id] ?? tone.default)}
                        onChange={(at) => onPick(tone.id, Number(at))}
                        items={tone.options.map((option, at) => ({ id: String(at), label: option.label, disabled }))}
                    />
                </div>
            ))}
        </>
    );
}

/** The ready manners as chips; the chip whose set the regulators stand at is chosen. */
export function MannerChips({
    positions,
    onPick,
    disabled,
}: {
    positions: Record<string, number>;
    onPick: (positions: Record<string, number>) => void;
    disabled?: boolean;
}) {
    const now = mannerOf(positions);
    return (
        <Chips label={tr.characters.manner}>
            {MANNERS.map((manner) => (
                <ChipButton
                    key={manner.id}
                    selected={now === manner.id}
                    disabled={disabled}
                    onClick={() => onPick(withManner(positions, manner.id))}
                >
                    {mannerTitle(manner.id)}
                </ChipButton>
            ))}
        </Chips>
    );
}

/**
 * The installed characters, the catalog's ones and «Собрать своего», with their windows. `back` is where the address
 * goes when a window closes: the gallery (`all`) on the page «Все персонажи», the page itself otherwise. `windowsOnly`
 * draws the windows alone: the card was opened from the page «Персонаж» and stands over it.
 */
export function CharactersTab({ back = null, windowsOnly = false }: { back?: string | null; windowsOnly?: boolean } = {}) {
    const panel = usePanel();
    const linked = useLinkedItem('character', 'characters');
    // A Турбо's panel installs the home's characters at the hub (as the catalog and the first steps do): its catalog,
    // its pictures, its install wizard for the character, the word, the voice's model and the rights.
    const station = panel.role.role === 'helper' ? panel.role.station?.key : undefined;
    const catalog = useCatalog(station);
    const media = installApi(station).mediaPath;
    const engines = useEngines();
    const [view, setView] = useState<CharactersView | null>(null);
    const [absent, setAbsent] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [persona, setPersona] = useState<PersonaInfo | null>(null);
    /** The link came with `?install`: after the package is installed, open the character and the window of the model. */
    const [intent, setIntent] = useState<string | null>(null);
    const [otherShown, setOtherShown] = useState(false);
    const mayEdit = can('persona.edit');

    const read = async (): Promise<void> => {
        try {
            setView(await api.characters());
            setError(null);
        } catch (e) {
            if (e instanceof ApiError && (e.status === 404 || e.status === 501)) setAbsent(true);
            else setError(problemOf(e));
        }
    };
    const readPersona = (): Promise<void> =>
        api
            .persona()
            .then(setPersona)
            .catch(() => undefined);
    const changed = (): void => {
        void read();
        void readPersona();
        void catalog.reload();
    };
    const actions = usePackageActions(changed, station);

    useEffect(() => {
        void read();
        void readPersona();
    }, [panel.version]);

    // While a character's voice installs, read more often: the row's «качается N %» and the voice line follow it.
    const installing = !!view?.characters.some((entry) => entry.voice.state === 'installing');
    useEffect(() => {
        if (!installing) return;
        const id = setInterval(() => void read(), 2000);
        return () => clearInterval(id);
    }, [installing]);

    // `?install` happens once: the wish is kept and the address loses it (a reload does not open the window again).
    const wantsInstall = 'install' in linked.query;
    useEffect(() => {
        if (!linked.item || !wantsInstall) return;
        setIntent(linked.item);
        linked.settle();
    }, [linked.item, wantsInstall]);

    const open = (id: string) => linked.open(id);
    const close = () => (back ? linked.open(back) : linked.close());

    if (absent) return windowsOnly ? null : <PersonaTab isAdmin={mayEdit} />;
    if (!view) {
        if (windowsOnly) return null;
        return error ? <Note tone="danger">{error}</Note> : <SkeletonRows rows={3} icon label={tr.characters.reading} />;
    }

    const active = view.active;
    const entries = (catalog.view?.packages ?? []).filter((entry) => entry.kind === 'character');
    const entryOf = (character: CharacterView) =>
        character.package ? entries.find((entry) => entry.id === character.package!.id) : undefined;
    // Those the feed keeps hidden (`unlisted`) only with the developer's hidden option, as in the catalog and the first
    // steps; `hidden` the gateway does not send at all, and an installed one stands among the installed above.
    const offeredAll = catalogOpen(catalog.view)
        ? entries.filter((entry) => !isInstalled(entry) && (!entry.unlisted || !!catalog.view?.showHidden))
        : [];
    // Characters in the interface's language; the others behind «На других языках» (owner, 01.12).
    const otherCount = offeredAll.filter((entry) => !speaksHere(entry)).length;
    const offered = otherShown ? offeredAll : offeredAll.filter(speaksHere);
    const status = catalogStatus(catalog);
    const ownSpeaks = !!active && active.id === null;

    // `all` is the gallery itself, not a character.
    const item = linked.item && linked.item !== ALL ? linked.item : null;
    const opened = item && item !== OWN ? findCharacter(view.characters, item) : undefined;
    const openedEntry = item && item !== OWN && !opened ? entries.find((entry) => entry.id === item) : undefined;
    const lost = !!item && item !== OWN && !opened && !openedEntry && (!!catalog.view || catalog.absent || !!catalog.error);

    const windows = (
        <>
            {opened && (
                <CharacterSheet
                    key={opened.id}
                    character={opened}
                    active={active}
                    persona={persona}
                    entry={entryOf(opened)}
                    all={catalog.view?.packages}
                    actions={actions}
                    askNeeds={intent !== null && (intent === opened.id || intent === opened.package?.id)}
                    onAsked={() => setIntent(null)}
                    onPersona={setPersona}
                    onChanged={changed}
                    onClose={close}
                />
            )}
            {openedEntry && (
                <CatalogEntrySheet entry={openedEntry} actions={actions} engines={engines} all={catalog.view?.packages} onClose={close}>
                    {intent === openedEntry.id && !isInstalled(openedEntry) && <p class="k-sub">{tr.characters.afterInstall}</p>}
                </CatalogEntrySheet>
            )}
            {item === OWN && <OwnSheet active={active} persona={persona} onPersona={setPersona} onChanged={changed} onClose={close} />}
            {lost && (
                <Sheet title={tr.characters.notFoundTitle} meta={item ? <Chip>{item}</Chip> : undefined} onClose={close}>
                    <p class="k-text">
                        {catalogOpen(catalog.view)
                            ? tr.characters.notInstalledNorCatalog(item)
                            : tr.characters.notInstalledCatalogDown(item)}
                    </p>
                </Sheet>
            )}
        </>
    );
    if (windowsOnly) return windows;

    const replaced =
        active?.replacedBy && !view.characters.some((character) => character.package?.id === active.replacedBy) ? active.replacedBy : null;

    return (
        <>
            {replaced && (
                <Note tone="warn">
                    <p class="k-text">{tr.characters.majordomoReplaced}</p>
                    <div class="k-set-char-note-actions">
                        <Button size="sm" onClick={() => open(replaced)}>
                            {tr.characters.installArthur}
                        </Button>
                    </div>
                </Note>
            )}

            <Section title={tr.characters.installed}>
                <RowGroup>
                    {view.characters.map((character) => (
                        <Row
                            key={character.id}
                            icon={
                                <CharAvatar character={character} title={character.title} src={character.avatar} color={character.color} />
                            }
                            title={character.title}
                            sub={
                                <>
                                    {character.description}
                                    <Tags tags={characterTags(character, active, entryOf(character))} />
                                </>
                            }
                            value={active?.id === character.id ? <State tone="ok">{tr.characters.speaks}</State> : undefined}
                            onClick={() => open(character.id)}
                        />
                    ))}
                    <Row
                        icon={
                            <Tile>
                                <KPlus size={16} />
                            </Tile>
                        }
                        title={tr.characters.buildOwn}
                        sub={tr.characters.buildOwnLine}
                        value={ownSpeaks ? <State tone="ok">{tr.characters.speaks}</State> : undefined}
                        onClick={() => open(OWN)}
                    />
                </RowGroup>
            </Section>

            {(offered.length > 0 || status || catalog.view) && (
                <Section
                    title={tr.characters.catalog}
                    aside={
                        catalog.view?.configured &&
                        catalog.view.enabled && (
                            <Button size="sm" kind="ghost" busy={catalog.refreshing} onClick={() => void catalog.reload(true)}>
                                {catalog.refreshing ? tr.characters.checking : tr.characters.checkNew}
                            </Button>
                        )
                    }
                >
                    {status && <p class={status.tone === 'warning' ? 'k-small k-set-char-warn' : 'k-small'}>{status.text}</p>}
                    {feedLines(catalog.view).map((line) => (
                        <p key={line} class="k-small k-set-char-warn" role="status">
                            {line}
                        </p>
                    ))}
                    <RowGroup>
                        {offered.map((entry) => (
                            <Row
                                key={entry.id}
                                icon={<CharAvatar title={entry.title} src={entry.preview?.image ? media(entry.preview.image) : null} />}
                                title={entry.title}
                                sub={
                                    <>
                                        {entry.description ?? ''}
                                        <Tags tags={entryPills(entry, engines).slice(0, 2).map(tagOf)} />
                                    </>
                                }
                                onClick={() => open(entry.id)}
                            />
                        ))}
                        {otherCount > 0 && (
                            <Row
                                icon={
                                    <Tile>
                                        <KGlobe size={16} />
                                    </Tile>
                                }
                                title={otherShown ? tr.characters.otherLanguagesHide : tr.characters.otherLanguages(otherCount)}
                                onClick={() => setOtherShown(!otherShown)}
                            />
                        )}
                        {/* The whole catalog of «Приложения», at its characters. */}
                        <Row
                            icon={
                                <Tile>
                                    <KApps size={16} />
                                </Tile>
                            }
                            title={tr.characters.catalogAll}
                            sub={tr.characters.catalogAllSub}
                            onClick={() => panel.go('magicplace', 'store', undefined, { kind: 'character' })}
                        />
                    </RowGroup>
                </Section>
            )}
            {!mayEdit && <p class="k-small">{tr.characters.onlyEditors}</p>}
            {windows}
        </>
    );
}

/** The character's own voice: ready, sounds alike (a spare one) and why, installs. */
function VoiceLine({ character, onInstall }: { character: CharacterView; onInstall?: () => void }) {
    const voice = character.voice;
    const fallback = voice.fallback?.title;
    const similar = fallback ? tr.characters.voiceFallbackSimilar(fallback) : tr.characters.voiceFallbackReserve;
    let title: string;
    let sub: string | null = null;
    switch (voice.state) {
        case 'ready':
            title = tr.characters.voiceReady;
            break;
        case 'needs':
            title = tr.characters.voiceNeeds;
            sub = similar;
            break;
        case 'installing':
            title = tr.characters.voiceInstalling;
            sub = similar;
            break;
        case 'unsupported':
            title = tr.characters.voiceUnsupported;
            sub = [voice.reason, similar].filter(Boolean).join('. ');
            break;
        case 'fallback':
            title = tr.characters.voiceFallback;
            sub = [similar, voice.reason].filter(Boolean).join('. ');
            break;
        default:
            title = tr.characters.voiceNone;
            sub = tr.characters.voiceNoneSub;
    }
    return (
        <Section title={tr.characters.voice} group>
            <div class="k-row k-set-char-wrap">
                <span class="k-row-main">
                    <span class="k-row-t">{title}</span>
                    {sub && <span class="k-row-s">{sub}</span>}
                    {voice.state === 'installing' && voice.progress !== undefined && (
                        <span class="k-set-char-progress">
                            <Progress value={voice.progress} label={tr.characters.installingModel} />
                        </span>
                    )}
                </span>
                {voice.state === 'needs' && onInstall && (
                    <Button size="sm" onClick={onInstall}>
                        {tr.characters.installReal}
                    </Button>
                )}
            </div>
        </Section>
    );
}

/** The character's pair in the catalog (`companions`): its word, later its voice; installing one offers the other. */
function Pairs({ entry, all, actions }: { entry?: CatalogEntry; all?: CatalogEntry[]; actions: PackageActions }) {
    const pairs = (entry?.companions ?? []).flatMap((pair) => {
        const other = all?.find((item) => item.id === pair.id);
        return other ? [{ pair, other }] : [];
    });
    if (pairs.length === 0) return null;
    return (
        <Section title={tr.characters.pairTitle}>
            <RowGroup>
                {pairs.map(({ pair, other }) => {
                    const installed = isInstalled(other);
                    const status = !installed
                        ? tr.characters.pairMissing
                        : other.asleep
                          ? tr.characters.pairAsleep
                          : other.on === false
                            ? tr.characters.pairOff
                            : tr.characters.pairOn;
                    const busy = actions.busy[other.id];
                    const reason = !installed && isBlocked(other) ? other.reason : null;
                    return (
                        <div key={other.id} class="k-set-char-item">
                            <Row
                                title={other.title}
                                sub={pair.why ?? undefined}
                                value={status}
                                end={
                                    !installed && !isBlocked(other) && canManage(other.kind) ? (
                                        <Button
                                            size="sm"
                                            busy={busy === 'install'}
                                            disabled={!!busy}
                                            onClick={() => void actions.install(other)}
                                        >
                                            {tr.characters.pairInstall}
                                        </Button>
                                    ) : undefined
                                }
                            />
                            {(reason || actions.notes[other.id]) && (
                                <div class="k-set-char-item-note">
                                    {reason && <p class="k-small k-set-char-warn">{reason}</p>}
                                    <NoteLine note={actions.notes[other.id]} />
                                </div>
                            )}
                        </div>
                    );
                })}
            </RowGroup>
        </Section>
    );
}

/** The card of a character: its face and greeting, the manner, the voice, «Выбрать», the update, the text, «Удалить». */
function CharacterSheet({
    character,
    active,
    persona,
    entry,
    all,
    actions,
    askNeeds,
    onAsked,
    onPersona,
    onChanged,
    onClose,
}: {
    character: CharacterView;
    active: ActiveCharacter | null;
    persona: PersonaInfo | null;
    entry?: CatalogEntry;
    /** The whole catalog: the pair of the character (its word) is found in it. */
    all?: CatalogEntry[];
    actions: PackageActions;
    /** Came by an «install» link: the voice needs a model, so its window opens at once. */
    askNeeds: boolean;
    onAsked: () => void;
    onPersona: (persona: PersonaInfo) => void;
    onChanged: () => void;
    onClose: () => void;
}) {
    const speaking = active?.id === character.id;
    const mayEdit = can('persona.edit');
    const mayVoice = can('models.manage');
    const initialTones = (): Record<string, number> =>
        Object.fromEntries(character.tones.map((tone) => [tone.id, (speaking ? active?.tones?.[tone.id] : undefined) ?? tone.default]));
    const [tones, setTones] = useState<Record<string, number>>(initialTones);
    const [busy, setBusy] = useState<'choose' | 'tones' | 'update' | 'text' | null>(null);
    const [note, setNote] = useState<CharNote>({});
    /** Memory is tight (428): the gateway's words, and the next «Выбрать» goes anyway. */
    const [tight, setTight] = useState<string | null>(null);
    const [tuning, setTuning] = useState(false);
    const [draft, setDraft] = useState('');
    const editor = useRef<HTMLTextAreaElement | null>(null);
    const needs = useNeedsFlow((message) => {
        setNote({ notice: message });
        onChanged();
    });

    const tonesChanged = speaking && character.tones.some((tone) => (active?.tones?.[tone.id] ?? tone.default) !== tones[tone.id]);

    /** The window «нужна модель»: «Скачать и включить» chooses with the install; the spare voice chooses without the model. */
    const askModel = (chosen: boolean): void => {
        const wanted = character.voice.needs;
        if (!wanted) return;
        needs.open({
            who: character.title,
            homeVoice: { character: character.id },
            needs: wanted,
            fallback: character.voice.fallback?.title,
            retry: ({ install, anyway }) => api.chooseCharacter(character.id, { tones, install, anyway }),
            onFallback: chosen ? undefined : () => api.chooseCharacter(character.id, { tones }),
        });
    };

    // By a link with `?install`: a voice that needs a model opens its window at once; otherwise the card with «Выбрать».
    useEffect(() => {
        if (!askNeeds) return;
        onAsked();
        if (character.voice.state === 'needs' && mayEdit && mayVoice) askModel(speaking);
    }, [askNeeds]);

    const choose = async (what: 'choose' | 'tones' | 'update', voice = true): Promise<void> => {
        if (!mayEdit) return;
        setBusy(what);
        setNote({});
        try {
            const result = await api.chooseCharacter(character.id, {
                tones,
                ...(tight !== null ? { anyway: true } : {}),
                ...(voice ? {} : { voice: false }),
            });
            setTight(null);
            const state = result.voice?.state;
            const wanted = result.voice?.needs ?? character.voice.needs;
            if (voice && state === 'needs' && wanted && !mayVoice) setNote({ notice: tr.characters.spokenReserveRestricted });
            else if (voice && state === 'needs' && wanted) {
                setNote({ notice: tr.characters.spokenReserveNeeds });
                needs.open({
                    who: character.title,
                    homeVoice: { character: character.id },
                    needs: wanted,
                    fallback: character.voice.fallback?.title,
                    retry: ({ install, anyway }) => api.chooseCharacter(character.id, { tones, install, anyway }),
                });
            } else if (what === 'update') setNote({ notice: tr.characters.updated });
            else if (what === 'tones') setNote({ notice: tr.characters.toneApplied });
            else setNote({ notice: result.voice?.pending ? tr.characters.chosenModelInstalling : tr.characters.chosen });
            onChanged();
        } catch (e) {
            const wanted = needsOf(e);
            if (isTight(e)) setTight(problemOf(e));
            else if (wanted && mayVoice)
                needs.open({
                    who: character.title,
                    homeVoice: { character: character.id },
                    needs: wanted,
                    fallback: character.voice.fallback?.title,
                    retry: ({ install, anyway }) => api.chooseCharacter(character.id, { tones, install, anyway }),
                });
            else setNote({ error: problemOf(e) });
        } finally {
            setBusy(null);
        }
    };

    const saveText = async (): Promise<void> => {
        setBusy('text');
        setNote({});
        try {
            // A text edits this character (it stays chosen); an empty one returns to the standard.
            onPersona(draft.trim() ? await api.setCharacterText(character.id, draft.trim()) : await api.setPersonaText(''));
            setNote({ notice: draft.trim() ? tr.characters.savedSpeaks(character.title) : tr.characters.textCleared });
            onChanged();
        } catch (e) {
            setNote({ error: problemOf(e) });
        } finally {
            setBusy(null);
        }
    };

    const openTuning = (): void => {
        setTuning((open) => !open);
        setDraft(speaking ? (persona?.persona ?? '') : (persona?.presets.find((preset) => preset.id === character.id)?.text ?? ''));
    };

    // The window of the model stands instead of the card, not over it: Esc and a press outside close one window.
    if (needs.dialog) return needs.dialog;

    const greeting = character.samples[0];
    const fresh = speaking && active?.update ? updateText(active, persona, character.id) : null;
    const diff = fresh && persona ? diffText(persona.persona, fresh) : null;
    const removing = actions.busy[character.package?.id ?? ''];
    const removable = !!character.package && canManage('character');

    // The main button below: the one who answers gets «Применить манеру» once the regulators moved; another one gets «Выбрать».
    // The one dark button stands on the right of the window's bottom line.
    const footer = speaking ? (
        tonesChanged && mayEdit ? (
            <>
                <span class="k-win-grow" />
                <Button kind="dark" busy={busy === 'tones'} onClick={() => void choose('tones', false)}>
                    {tr.characters.applyTone}
                </Button>
            </>
        ) : undefined
    ) : mayEdit ? (
        <>
            <span class="k-win-grow" />
            <Button kind="dark" busy={busy === 'choose'} disabled={!!character.problem} onClick={() => void choose('choose')}>
                {tight !== null ? tr.characters.chooseAnyway : tr.characters.choose}
            </Button>
        </>
    ) : undefined;

    const tags: ComponentChildren[] = [];
    if (speaking)
        tags.push(
            <Chip key="speaks" tone="ok">
                {tr.characters.speaks}
            </Chip>,
        );
    if (character.voiceOrigin === 'unknown')
        tags.push(
            <Chip key="voice" tone="warn">
                {tr.characters.voiceNotChecked}
            </Chip>,
        );
    if (character.package && !character.package.verified) tags.push(<Chip key="source">{tr.characters.notFromCatalog}</Chip>);
    if (character.builtin) tags.push(<Chip key="builtin">{tr.characters.builtin}</Chip>);
    if (character.package) tags.push(<Chip key="version">{tr.characters.versionMeta(character.package.version)}</Chip>);
    if (character.package?.license) tags.push(<Chip key="license">{character.package.license}</Chip>);

    return (
        <Sheet
            title={character.title}
            icon={<CharAvatar character={character} title={character.title} src={character.avatar} color={character.color} size={44} />}
            meta={tags.length ? <>{tags}</> : undefined}
            onClose={onClose}
            footer={footer}
        >
            {character.problem && <Note tone="danger">{character.problem}</Note>}
            {character.voiceOrigin === 'unknown' && <Note tone="warn">{tr.characters.unknownVoiceOwner}</Note>}
            {character.description && <p class="k-text">{character.description}</p>}
            {greeting && (
                <div class="k-set-char-greeting">
                    <PlaySample id={`sheet:${character.id}`} url={greeting.url} label={character.title} />
                    <p class="k-text">{tr.characters.quoted(greeting.text)}</p>
                </div>
            )}
            {tight && <Note tone="warn">{tight}</Note>}
            <NoteLine note={note} />
            <NoteLine note={character.package ? actions.notes[character.package.id] : undefined} />

            {character.tones.length > 0 && (
                <Section title={tr.characters.manner}>
                    {hasManners(character.tones) && <MannerChips positions={tones} disabled={!mayEdit} onPick={setTones} />}
                    <RowGroup>
                        <Regulators
                            tones={character.tones}
                            positions={tones}
                            disabled={!mayEdit}
                            onPick={(id, at) => setTones((now) => ({ ...now, [id]: at }))}
                        />
                    </RowGroup>
                    {!speaking && mayEdit && <p class="k-small">{tr.characters.mannerWithChoice}</p>}
                </Section>
            )}

            <VoiceLine
                character={character}
                onInstall={mayEdit && mayVoice && character.voice.needs ? () => askModel(speaking) : undefined}
            />

            <Pairs entry={entry} all={all} actions={actions} />

            {entry?.state === 'update' && (
                <Section title={tr.characters.inCatalogVersion(entry.version)} group>
                    <Row
                        title={tr.characters.downloadNewTitle}
                        sub={tr.characters.downloadsNew}
                        end={
                            canManage('character') ? (
                                <Button
                                    size="sm"
                                    busy={actions.busy[entry.id] === 'update'}
                                    disabled={!!actions.busy[entry.id]}
                                    onClick={() => void actions.update(entry.id, entry.title)}
                                >
                                    {tr.characters.downloadNew}
                                </Button>
                            ) : undefined
                        }
                    />
                </Section>
            )}

            {speaking && active?.update && (
                <Section title={tr.characters.newVersionOtherCharacter}>
                    {diff ? (
                        <div class="k-set-char-diff" aria-label={tr.characters.whatChanges}>
                            {diff.map((part, at) => (
                                <span key={at} class={`is-${part.op}`}>
                                    {part.op === 'del' ? '− ' : part.op === 'add' ? '+ ' : ''}
                                    {part.text}
                                </span>
                            ))}
                        </div>
                    ) : (
                        <p class="k-sub">{tr.characters.readingChanges}</p>
                    )}
                    <p class="k-small">
                        {active.edited ? tr.characters.editedKept : ''}
                        {tr.characters.untilUpdate}
                    </p>
                    {mayEdit && (
                        <div>
                            <Button size="sm" busy={busy === 'update'} onClick={() => void choose('update', false)}>
                                {tr.characters.update}
                            </Button>
                        </div>
                    )}
                </Section>
            )}

            <Section
                title={tr.characters.textTitle}
                aside={
                    <Button size="sm" kind="ghost" aria-expanded={tuning} disabled={!persona} onClick={openTuning}>
                        {tuning ? tr.characters.hideText : tr.characters.showText}
                    </Button>
                }
            >
                {!tuning && <p class="k-sub">{tr.characters.textAbout}</p>}
                {tuning &&
                    (speaking && mayEdit ? (
                        <>
                            {active?.edited && <p class="k-small">{tr.characters.editedByHand}</p>}
                            <PersonaEditor
                                editorRef={editor}
                                label={tr.characters.characterText(character.title)}
                                draft={draft}
                                onDraft={setDraft}
                                busy={busy === 'text'}
                                onSave={() => void saveText()}
                            />
                        </>
                    ) : draft ? (
                        <>
                            <pre class="k-set-char-pre">{draft}</pre>
                            <p class="k-small">{mayEdit ? tr.characters.editOnlySpeaking : tr.characters.adminChangesCharacter}</p>
                        </>
                    ) : (
                        <p class="k-small">{tr.characters.fullTextLater}</p>
                    ))}
            </Section>

            {removable && (
                <div class="k-group k-set-char-danger">
                    <DangerRow
                        disabled={!!removing}
                        onClick={() =>
                            void actions.remove(character.package!.id, character.title, 'character').then((done) => {
                                if (done) onClose();
                            })
                        }
                    >
                        {tr.characters.remove}
                    </DangerRow>
                </div>
            )}
        </Sheet>
    );
}

/** «Собрать своего»: an own text of the character and an own voice of the voice lab (or a new recording). */
function OwnSheet({
    active,
    persona,
    onPersona,
    onChanged,
    onClose,
}: {
    active: ActiveCharacter | null;
    persona: PersonaInfo | null;
    onPersona: (persona: PersonaInfo) => void;
    onChanged: () => void;
    onClose: () => void;
}) {
    const mayEdit = can('persona.edit');
    const mayVoice = can('models.manage');
    const own = !!active && active.id === null;
    const [draft, setDraft] = useState(() => (own ? (persona?.persona ?? '') : ''));
    const [saving, setSaving] = useState(false);
    const [note, setNote] = useState<CharNote>({});
    const [models, setModels] = useState<ModelsView | null>(null);
    /** The voices cannot be read: a gateway without own voices (on a speaker, absent) or an error. */
    const [noVoices, setNoVoices] = useState<{ absent: boolean; text: string } | null>(null);
    const [voiceNotes, setVoiceNotes] = useState<Record<string, CharNote>>({});
    const [voiceBusy, setVoiceBusy] = useState<Record<string, boolean>>({});
    const [tightFor, setTightFor] = useState<string | null>(null);
    const [wizard, setWizard] = useState(false);

    const readModels = (): void =>
        void api
            .models()
            .then((fresh) => {
                setModels(fresh);
                setNoVoices(null);
            })
            .catch((e) => setNoVoices({ absent: e instanceof ApiError && e.status === 501, text: problemOf(e) }));
    useEffect(readModels, []);
    // The text came after the window: put it in while nothing was written in the field.
    useEffect(() => {
        if (own && persona && !draft) setDraft(persona.persona);
    }, [persona]);

    const needs = useNeedsFlow((message) => {
        setNote({ notice: message });
        readModels();
    });

    const save = async (): Promise<void> => {
        setSaving(true);
        setNote({});
        try {
            onPersona(await api.setPersonaText(draft.trim()));
            setNote({ notice: draft.trim() ? tr.characters.spokenYours : tr.characters.returnedToStandard });
            onChanged();
        } catch (e) {
            setNote({ error: problemOf(e) });
        } finally {
            setSaving(false);
        }
    };

    const activate = async (cardId: string): Promise<void> => {
        const card = models?.tts.find((entry) => entry.id === cardId);
        if (!card) return;
        if (card.state === 'needs' && card.needs) {
            needs.open({
                who: card.title,
                needs: card.needs,
                ownId: card.own?.id,
                retry: ({ install, anyway }) => api.activateTts(cardId, undefined, anyway, install),
            });
            return;
        }
        setVoiceBusy((all) => ({ ...all, [cardId]: true }));
        setVoiceNotes((all) => ({ ...all, [cardId]: { notice: tr.characters.loadingVoiceModel } }));
        try {
            await api.activateTts(cardId, undefined, tightFor === cardId);
            setTightFor(null);
            setVoiceNotes((all) => ({ ...all, [cardId]: { notice: tr.characters.speaksCard(card.title) } }));
            readModels();
        } catch (e) {
            const wanted = needsOf(e);
            if (isTight(e)) {
                setTightFor(cardId);
                setVoiceNotes((all) => ({ ...all, [cardId]: { warning: tr.characters.voiceNotEnabled(problemOf(e)) } }));
            } else if (wanted) {
                setVoiceNotes((all) => ({ ...all, [cardId]: {} }));
                needs.open({
                    who: card.title,
                    needs: wanted,
                    ownId: card.own?.id,
                    retry: ({ install, anyway }) => api.activateTts(cardId, undefined, anyway, install),
                });
            } else setVoiceNotes((all) => ({ ...all, [cardId]: { error: problemOf(e) } }));
        } finally {
            setVoiceBusy((all) => ({ ...all, [cardId]: false }));
        }
    };

    // The voice wizard and the window of the model stand instead of this window: one window at a time.
    if (wizard)
        return (
            <VoiceWizard
                onClose={() => {
                    setWizard(false);
                    readModels();
                }}
            />
        );
    if (needs.dialog) return needs.dialog;

    const ownCards = models?.tts.filter((card) => card.group === 'own') ?? [];
    return (
        <Sheet
            title={tr.characters.buildOwn}
            about={tr.characters.buildOwnAbout}
            icon={<KPlus size={20} />}
            meta={own ? <Chip tone="ok">{tr.characters.speaks}</Chip> : undefined}
            onClose={onClose}
        >
            <Section title={tr.characters.textTitle}>
                {mayEdit ? (
                    <PersonaEditor
                        label={tr.characters.ownCharacter}
                        draft={draft}
                        onDraft={setDraft}
                        busy={saving}
                        onSave={() => void save()}
                        placeholder={tr.characters.ownPlaceholder}
                    />
                ) : (
                    <Note>{tr.characters.adminChangesCharacter}</Note>
                )}
                <NoteLine note={note} />
            </Section>
            <Section title={tr.characters.voice}>
                {noVoices ? (
                    <Note tone={noVoices.absent ? undefined : 'danger'}>
                        {noVoices.absent ? tr.characters.ownVoiceOnComputer(noVoices.text) : noVoices.text}
                    </Note>
                ) : !models ? (
                    <SkeletonRows rows={2} label={tr.characters.readingVoices} />
                ) : (
                    <>
                        {ownCards.length > 0 && (
                            <OwnVoiceRows
                                cards={ownCards}
                                isAdmin={mayVoice}
                                notes={voiceNotes}
                                busy={voiceBusy}
                                onActivate={(cardId) => void activate(cardId)}
                                tightFor={tightFor}
                                onChanged={readModels}
                            />
                        )}
                        {ownCards.length === 0 && (
                            <p class="k-sub">{byMode(tr.characters.noOwnVoicesStation, tr.characters.noOwnVoicesDevice)}</p>
                        )}
                        {mayVoice && (
                            <div>
                                <Button icon={<KPlus size={16} />} onClick={() => setWizard(true)}>
                                    {tr.characters.recordVoice}
                                </Button>
                            </div>
                        )}
                    </>
                )}
            </Section>
        </Sheet>
    );
}

/**
 * «Сейчас отвечает: Артур» on the desk: a built-in widget of `desk.widgets`; it opens the character's card. The desk
 * keeps its widgets' look until a later design round (docs/plans/one-interface.md, decision 5).
 */
export function NowAnsweringCard() {
    const panel = usePanel();
    // Undefined while it reads, null when the read failed (docs/plans/desk-widgets.md, «Loading, empty, error»).
    const [view, setView] = useState<CharactersView | null | undefined>(undefined);
    const [again, setAgain] = useState(0);
    useEffect(() => {
        let alive = true;
        void api
            .characters()
            .then((fresh) => alive && setView(fresh))
            .catch(() => alive && setView((old) => old ?? null));
        return () => {
            alive = false;
        };
    }, [panel.version, again]);
    if (view === undefined) return <WidgetSkeleton />;
    if (view === null) return <WidgetProblem retry={() => setAgain((n) => n + 1)} />;
    const active = view.active;
    if (!active) return null;
    const character = active.id ? view.characters.find((entry) => entry.id === active.id) : undefined;
    const name = character?.title ?? (active.id ? active.id : tr.characters.ownLowerCase);
    const voice = character ? voicePill(character.voice) : null;
    return (
        <section class="card glass" aria-label={tr.characters.whoAnswers}>
            <button type="button" class="now-char" onClick={() => panel.go('character', 'characters', character?.id ?? OWN)}>
                <Avatar src={character?.avatar} title={name} color={character?.color} size="sm" mark={markOf(character)} />
                <span class="now-char-text">
                    <span class="t-meta">{tr.characters.nowAnswering}</span>
                    <span class="char-name">{name}</span>
                </span>
                {voice ? (
                    <span class={`pill ${voice.cls}`}>{voice.text}</span>
                ) : active.update ? (
                    <span class="pill pill-agent">{tr.characters.newVersion}</span>
                ) : null}
            </button>
        </section>
    );
}
