// «Все персонажи» (docs/plans/one-interface.md, stage 6; page «Персонаж», `#/settings/character/all`): the installed
// characters, those of the catalog not installed yet, and «Собрать своего» at the end. A character is a manner (its
// text and regulators), a voice and a look (docs/plans/characters.md). The catalog here is the one of «Приложения» →
// «Каталог», cut to characters (screens/catalog.tsx). A row opens the character's page (apppage/character.tsx,
// `#/settings/character/<id>`), the same before and after it is installed: its manner, its voice and its word together.

import type { ComponentChildren } from 'preact';
import { useEffect, useState } from 'preact/hooks';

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
import { AppPage } from '../apppage/page';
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
    IconButton,
    Note,
    Row,
    RowGroup,
    Section,
    Segments,
    SkeletonRows,
    State,
    Tile,
} from '../kit/parts';
import { useLinkedItem, usePanel } from '../shell/context';
import { Avatar, VoiceMark, safeColor, useMediaUrl } from '../ui/media';
import { useNeedsFlow, voicePill } from '../ui/needs';
import { Sheet } from '../ui/sheet';
import { WidgetProblem, WidgetSkeleton } from '../ui/widget';
import { byMode } from '../words';
import { catalogOpen, catalogStatus, entryPills, feedLines, isInstalled, useCatalog, useEngines } from './catalog';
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

/** A character by the id in the address: its own id (`p-0a1b2c3d4e5f:arthur`, `alice`) or its package's (the site leads so). */
function findCharacter(list: CharacterView[], item: string): CharacterView | undefined {
    return list.find((entry) => entry.id === item) ?? list.find((entry) => entry.package?.id === item);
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
    station,
    title,
    src,
    color,
    size = 32,
}: {
    character?: { id: string; builtin: boolean } | null;
    /** The station's own assistant answers (the mode «Алиса»): its wave, not ДиВи's face. */
    station?: boolean;
    title: string;
    src?: string | null;
    color?: string | null;
    size?: 32 | 44;
}) {
    const url = useMediaUrl(src);
    if (station) {
        return (
            <span class={`k-set-char-ava${size === 44 ? ' is-lg' : ''}`} aria-hidden="true">
                <VoiceMark />
            </span>
        );
    }
    if (!url && character?.builtin) return <Mark size={size} />;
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
function Regulators({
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

/** The ready manners as chips; the chip whose set the regulators stand at is chosen, none when they were moved by hand. */
function MannerChips({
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
 * How a character answers, one block (the owner, 31.12: the chips and the regulators stood far apart, as two different
 * things): the ready manners, a line that says a press sets three regulators, and those regulators right under them. A
 * character with regulators of its own has no ready manners (screens/manners.ts): its regulators stand alone.
 * `children`: what the last press said, or who may change it.
 */
export function MannerBlock({
    title,
    tones,
    positions,
    onPick,
    disabled,
    children,
}: {
    title?: string;
    tones: CharacterTone[];
    positions: Record<string, number>;
    onPick: (positions: Record<string, number>) => void;
    disabled?: boolean;
    children?: ComponentChildren;
}) {
    const ready = hasManners(tones);
    return (
        <div class="k-set-char-manner">
            {(title || ready) && (
                <span class="k-set-char-manner-head">
                    {title && <span class="k-row-t">{title}</span>}
                    {ready && <span class="k-row-s">{tr.setChar.mannersNote}</span>}
                </span>
            )}
            {ready && <MannerChips positions={positions} disabled={disabled} onPick={onPick} />}
            <Regulators tones={tones} positions={positions} disabled={disabled} onPick={(id, at) => onPick({ ...positions, [id]: at })} />
            {children}
        </div>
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
    // Its page goes by the package; a package that brings several characters has a page for each by its own id.
    const alone = !!opened?.package && view.characters.filter((character) => character.package?.id === opened.package?.id).length === 1;
    const pageId = (alone ? opened?.package?.id : opened?.id) ?? openedEntry?.id ?? '';
    const lost = !!item && item !== OWN && !opened && !openedEntry && (!!catalog.view || catalog.absent || !!catalog.error);

    const windows = (
        <>
            {(opened || openedEntry) && (
                <AppPage
                    key={item}
                    id={pageId}
                    station={station}
                    title={opened?.title}
                    given={{ character: true, entry: opened ? entryOf(opened) : openedEntry, all: catalog.view?.packages, onChanged: changed }}
                    onClose={close}
                    onRemoved={close}
                />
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

    return (
        <>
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
                <Avatar src={character?.avatar} title={name} color={character?.color} size="sm" builtin={character?.builtin} />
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
