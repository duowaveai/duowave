// «Персонаж» (docs/plans/one-interface.md, stage 6; `#/settings/character`): who answers, its manner (ready chips and
// «Тонкая настройка» with the regulators), its word, and the way to all characters. Not drawn on the canvas: built
// from the kit by the shape of the drawn settings pages. The model, the voice and the memory are pages of their own
// now («Модель», «Голос и слух», «Память»). The former shell (a Турбо's own panel) keeps the section `character` with
// its deeper places: `CharacterSection` below shows this page and leads to them.

import { useEffect, useRef, useState } from 'preact/hooks';

import { ApiError, CatalogView, CharactersView, api, can, installApi, problemOf } from '../api';
import { tr } from '../i18n';
import { isCallWord } from '../magicplace/filters';
import { Back } from '../kit/frame';
import { KCharacter, KDown, KMemory, KMic, KModel, KWave } from '../kit/icons';
import { Button, Note, Row, RowGroup, Section, SkeletonRows, Tile, Toggle } from '../kit/parts';
import { useLinkedItem, usePanel, useSectionTab } from '../shell/context';
import { readAppVoice, useAppVoice } from '../voice/app-voice';
import { useOnComputer } from '../voice-input';
import { BrainTab } from './brain';
import { aliceOnly, chooseWord, useCallWords } from './call-words';
import { CharAvatar, CharactersTab, MannerChips, OWN, PlaySample, Regulators } from './characters';
import { hasManners, positionsOf } from './manners';
import { type CharNote, NoteLine, PersonaTab } from './persona';
import { MemoryScreen } from './recall';
import { SpendPage, SpendRow } from './spend';
import { VoicePage } from './voice-home';
import '../kit/areas/set-char.css';

export type CharacterTab = 'page' | 'characters' | 'voice' | 'brain' | 'memory';

/**
 * The former shell's «Персонаж» (a Турбо's own panel, `mode: 'legacy'`): this page, and deeper the gallery, the voice,
 * the model and the memory, each with «‹ Персонаж» back. The one interface has these as settings pages of their own.
 */
export function CharacterSection() {
    const panel = usePanel();
    const [tab, setTab] = useSectionTab<CharacterTab>('character', 'page');
    // «Расход» is the third layer of the model (`#/character/brain/spend`): back leads to the model.
    const brainItem = useLinkedItem('character', 'brain');
    const back = (label: string, onClick: () => void) => (
        <div>
            <Back label={label} onClick={onClick} />
        </div>
    );
    if (tab === 'page') {
        const t = tr.characters;
        return (
            <div class="k-page">
                <CharacterPage onAll={() => setTab('characters')} onCard={(id) => panel.go('character', 'characters', id)} />
                <Section title={t.legacyMore} group>
                    <Row
                        icon={
                            <Tile>
                                <KMic size={16} />
                            </Tile>
                        }
                        title={t.voice}
                        sub={t.legacyVoiceSub}
                        onClick={() => setTab('voice')}
                    />
                    <Row
                        icon={
                            <Tile>
                                <KModel size={16} />
                            </Tile>
                        }
                        title={t.brain}
                        sub={t.legacyBrainSub}
                        onClick={() => setTab('brain')}
                    />
                    {can('memory.view') && (
                        <Row
                            icon={
                                <Tile>
                                    <KMemory size={16} />
                                </Tile>
                            }
                            title={t.memory}
                            sub={t.memorySub}
                            onClick={() => setTab('memory')}
                        />
                    )}
                </Section>
            </div>
        );
    }
    if (tab === 'brain' && brainItem.item === 'spend' && can('settings.edit'))
        return (
            <div class="k-page">
                {back(tr.router.spendBack, brainItem.close)}
                <SpendPage />
            </div>
        );
    return (
        <div class="k-page">
            {back(tr.characters.characterWord, () => setTab('page'))}
            {tab === 'characters' && <CharactersTab />}
            {/* The same voice page as in the settings: who speaks, the model, an own voice. */}
            {tab === 'voice' && <VoicePage />}
            {tab === 'brain' && <BrainTab spend={can('settings.edit') && <SpendRow onOpen={() => brainItem.open('spend')} />} />}
            {tab === 'memory' && can('memory.view') && <MemoryScreen />}
        </div>
    );
}

/** The word of a character's pair in the catalog (`companions`): «Слово «Артур»» → «Артур». */
function pairWordOf(view: CharactersView | null, catalog: CatalogView | null): { id: string; word: string } | null {
    const active = view?.active;
    const character = active?.id ? view?.characters.find((entry) => entry.id === active.id) : undefined;
    const entry = character?.package ? catalog?.packages.find((item) => item.id === character.package?.id) : undefined;
    const ids = (entry?.companions ?? []).map((pair) => pair.id);
    const known = catalog?.packages.find((item) => ids.includes(item.id) && isCallWord(item));
    return known ? { id: known.id, word: /«([^»]+)»/.exec(known.title)?.[1] ?? known.title } : null;
}

/**
 * The page «Персонаж»: the one who answers, its manner and its word. `onAll` opens all characters, `onCard` the card
 * of one (its text, its update, its voice's model).
 */
export function CharacterPage({ onAll, onCard }: { onAll: () => void; onCard: (id: string) => void }) {
    const panel = usePanel();
    const t = tr.characters;
    const [view, setView] = useState<CharactersView | null>(null);
    const [busy, setBusy] = useState<string | null>(null);
    /** What the last press said, next to the part it was made in. */
    const [note, setNote] = useState<{ at: 'manner' | 'word'; note: CharNote } | null>(null);
    const [tuning, setTuning] = useState<boolean | null>(null);
    /** A gateway without characters (an older one): the former choice of a manner stands instead. */
    const [absent, setAbsent] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const alive = useRef(true);
    useEffect(() => () => void (alive.current = false), []);
    const read = (): void => {
        if (!can('station.view')) return;
        void api
            .characters()
            .then((fresh) => {
                if (!alive.current) return;
                setView(fresh);
                setError(null);
            })
            .catch((e) => {
                if (!alive.current) return;
                if (e instanceof ApiError && (e.status === 404 || e.status === 501)) setAbsent(true);
                else setError(problemOf(e));
            });
    };
    useEffect(read, [panel.version]);

    // The word (note 11 of the 19.11 test): on a speaker, the character's pair word from the catalog, whether it is
    // installed and listens; on a computer, the computer's own switch of the word (`word` of the talk voice).
    const computer = useOnComputer();
    const callWords = useCallWords();
    const [catalog, setCatalog] = useState<CatalogView | null>(null);
    useEffect(() => {
        if (!can('station.view') || computer) return;
        void installApi(callWords.station)
            .packagesCatalog()
            .then((fresh) => alive.current && setCatalog(fresh))
            .catch(() => undefined);
    }, [callWords.station, panel.version, computer]);
    const appVoice = useAppVoice();

    const health = panel.health;
    const relay = (health?.panelMode ?? (health?.mode === 'relay' ? 'relay' : 'gateway')) === 'relay';
    const active = view?.active ?? null;
    const character = active?.id ? view?.characters.find((entry) => entry.id === active.id) : undefined;
    const name = relay ? t.alice : (character?.title ?? (active ? t.ownCharacter : t.characterWord));
    const mayEdit = can('persona.edit');

    const act = async (what: string, at: 'manner' | 'word', job: () => Promise<string>): Promise<void> => {
        setBusy(what);
        setNote(null);
        try {
            const said = await job();
            if (alive.current) setNote({ at, note: { notice: said } });
            read();
        } catch (e) {
            if (alive.current) setNote({ at, note: { error: problemOf(e) } });
        } finally {
            if (alive.current) setBusy(null);
        }
    };

    // The manner: the character's regulators apply at once, from the next question; the voice stays as it is.
    const tones = character?.tones ?? [];
    const positions = positionsOf(tones, active?.tones);
    const chips = hasManners(tones);
    const open = tuning ?? !chips;
    const setTones = (next: Record<string, number>) =>
        character &&
        void act('tones', 'manner', async () => {
            await api.chooseCharacter(character.id, { tones: next, voice: false });
            return t.mannerApplied;
        });
    const summary = tones
        .map((tone) => {
            const label = tone.options[positions[tone.id]]?.label;
            return label ? t.toneStep(tone.title, label) : null;
        })
        .filter(Boolean)
        .join(' · ');

    // The speaker's word: the character's pair word, whether it stands and listens.
    const pairWord = pairWordOf(view, catalog);
    const word = pairWord ? callWords.words?.find((entry) => entry.id === pairWord.id) : undefined;
    const findWord = (): void => panel.go('magicplace', 'store', undefined, { kind: 'word' });
    const setWord = (on: boolean) =>
        word &&
        void act(`word:${word.id}`, 'word', async () => {
            if (on) await chooseWord(callWords.station, callWords.words ?? [], word.id);
            else await aliceOnly(callWords.station, [word]);
            callWords.reload();
            return on ? t.wordOnNow(word.word) : t.wordOffNow;
        });
    // The computer's word: its name comes from the installed word app, the switch from the computer's ear.
    const computerWord = callWords.words?.find((entry) => entry.enabled) ?? callWords.words?.[0];
    const setComputerWord = (on: boolean) =>
        void act('word:computer', 'word', async () => {
            await api.setTalkVoice({ word: on });
            await readAppVoice();
            return on ? (computerWord ? t.computerWordOnNow(computerWord.word) : t.computerWordOn) : t.computerWordOffNow;
        });

    const voice = character?.voice;
    const voiceNeeds = !relay && !!voice && (voice.state === 'needs' || voice.state === 'installing');
    const installed = view ? view.characters.length : 0;

    if (absent) return <PersonaTab isAdmin={mayEdit} />;

    return (
        <>
            <Section title={t.whoAnswers}>
                {!view ? (
                    error ? (
                        <Note tone="danger">{error}</Note>
                    ) : (
                        <SkeletonRows rows={2} icon label={t.reading} />
                    )
                ) : (
                    <RowGroup>
                        <Row
                            icon={
                                <CharAvatar
                                    character={character}
                                    station={relay}
                                    title={name}
                                    src={relay ? null : character?.avatar}
                                    color={character?.color}
                                    size={44}
                                />
                            }
                            title={name}
                            sub={relay ? t.relayAnswers : (character?.description ?? t.ownTextDescription)}
                            end={
                                !relay && character ? (
                                    <PlaySample id={character.id} url={character.samples[0]?.url} label={character.title} />
                                ) : undefined
                            }
                        />
                        {voiceNeeds && character && (
                            <Row
                                icon={
                                    <Tile>
                                        <KWave size={16} />
                                    </Tile>
                                }
                                title={voice.state === 'installing' ? t.voiceInstalling : t.voiceNeeds}
                                sub={voice.fallback?.title ? t.voiceFallbackSimilar(voice.fallback.title) : t.voiceFallbackReserve}
                                onClick={() => onCard(character.id)}
                            />
                        )}
                        {!relay && character && active?.update && (
                            <Row title={t.newVersionTitle} sub={t.newVersionSub} onClick={() => onCard(character.id)} />
                        )}
                        <Row
                            icon={
                                <Tile>
                                    <KCharacter size={16} />
                                </Tile>
                            }
                            title={t.allCharacters}
                            sub={t.allCharactersSub}
                            value={installed > 0 ? String(installed) : undefined}
                            onClick={onAll}
                        />
                    </RowGroup>
                )}
            </Section>

            {view && !relay && (
                <Section title={t.manner}>
                    {tones.length > 0 && character ? (
                        <>
                            {chips && <MannerChips positions={positions} disabled={!mayEdit || busy !== null} onPick={setTones} />}
                            {chips && <p class="k-small k-set-char-hint">{t.fromNextQuestion}</p>}
                            <RowGroup>
                                <button type="button" class="k-row k-row-link" aria-expanded={open} onClick={() => setTuning(!open)}>
                                    <span class="k-row-main">
                                        <span class="k-row-t">{t.fineTuning}</span>
                                        <span class="k-row-s">{open ? t.fineTuningSub : summary}</span>
                                    </span>
                                    <KDown size={16} class="k-row-chev k-set-char-disc" />
                                </button>
                                {open && (
                                    <Regulators
                                        tones={tones}
                                        positions={positions}
                                        disabled={!mayEdit || busy !== null}
                                        onPick={(id, at) => setTones({ ...positions, [id]: at })}
                                    />
                                )}
                                <Row title={t.textTitle} sub={t.textAbout} onClick={() => onCard(character.id)} />
                            </RowGroup>
                            {!chips && <p class="k-small k-set-char-hint">{t.fromNextQuestion}</p>}
                        </>
                    ) : (
                        <RowGroup>
                            <Row
                                title={t.textTitle}
                                sub={active?.id === null ? t.ownTextDescription : t.textAbout}
                                onClick={() => onCard(active?.id ?? OWN)}
                            />
                        </RowGroup>
                    )}
                    {note?.at === 'manner' && <NoteLine note={note.note} />}
                    {!mayEdit && <p class="k-small k-set-char-hint">{t.adminChangesCharacter}</p>}
                </Section>
            )}

            {view && !relay && !computer && (
                <Section title={t.word}>
                    <RowGroup>
                        <Row
                            icon={
                                <Tile>
                                    <KWave size={16} />
                                </Tile>
                            }
                            title={word ? t.wordNamed(word.word) : pairWord ? t.wordNamed(pairWord.word) : t.word}
                            sub={word ? (word.enabled ? t.wordListening : t.wordOff) : pairWord ? t.wordNotInstalled : t.wordNone}
                            end={
                                can('plugins.manage') ? (
                                    word ? (
                                        <Toggle
                                            checked={word.enabled}
                                            label={t.wordNamed(word.word)}
                                            busy={busy === `word:${word.id}`}
                                            disabled={busy !== null}
                                            onChange={setWord}
                                        />
                                    ) : (
                                        <Button size="sm" onClick={findWord}>
                                            {t.wordFind}
                                        </Button>
                                    )
                                ) : undefined
                            }
                        />
                    </RowGroup>
                    {note?.at === 'word' && <NoteLine note={note.note} />}
                </Section>
            )}

            {view && !relay && computer && appVoice?.port && (
                <Section title={t.word}>
                    <RowGroup>
                        <Row
                            icon={
                                <Tile>
                                    <KWave size={16} />
                                </Tile>
                            }
                            title={computerWord ? t.wordNamed(computerWord.word) : t.word}
                            sub={
                                appVoice.wordApp || appVoice.word
                                    ? appVoice.word
                                        ? t.computerWordListening
                                        : t.computerWordOff
                                    : t.computerWordNone
                            }
                            end={
                                appVoice.wordApp || appVoice.word ? (
                                    <Toggle
                                        checked={appVoice.word}
                                        label={computerWord ? t.wordNamed(computerWord.word) : t.word}
                                        busy={busy === 'word:computer'}
                                        disabled={!can('station.mode') || busy !== null}
                                        onChange={setComputerWord}
                                    />
                                ) : can('plugins.manage') ? (
                                    <Button size="sm" onClick={findWord}>
                                        {t.wordFind}
                                    </Button>
                                ) : undefined
                            }
                        />
                    </RowGroup>
                    {note?.at === 'word' && <NoteLine note={note.note} />}
                </Section>
            )}
        </>
    );
}
