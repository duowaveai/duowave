// «ДиВи» (docs/plans/settings-simple.md; `#/settings/persona`): who answers, its manner (ready chips; the regulators are in
// the fold), its voice, its word, and the way to all characters.

import type { ComponentChildren } from 'preact';
import { useEffect, useRef, useState } from 'preact/hooks';

import { ApiError, CatalogView, CharactersView, api, can, installApi, problemOf } from '../api';
import { tr } from '../i18n';
import { calledBy } from '../magicplace/called';
import { KWave } from '../kit/icons';
import { More } from '../kit/more';
import { Button, Chip, Note, Row, RowGroup, Section, SkeletonRows, Tile, Toggle } from '../kit/parts';
import { usePanel } from '../shell/context';
import { readAppVoice, useAppVoice } from '../voice/app-voice';
import { useOnComputer } from '../voice-input';
import { chooseWord, restWord, useCallWords } from './call-words';
import { CharAvatar, MannerChips, OWN, PlaySample, Regulators } from './characters';
import { hasManners, positionsOf } from './manners';
import { type CharNote, NoteLine, PersonaTab } from './persona';
import { SaySheet } from './say';
import { WordWindow } from './voice-home';
import '../kit/areas/set-char.css';

/** A speaker's word for the character that answers: its own, from its package or an app apart; `id` — whose switch it is. */
function ownWordOf(view: CharactersView | null, catalog: CatalogView | null): { id: string; word: string } | null {
    const active = view?.active;
    const character = active?.id ? view?.characters.find((entry) => entry.id === active.id) : undefined;
    const entry = character?.package ? catalog?.packages.find((item) => item.id === character.package?.id) : undefined;
    return entry && catalog ? calledBy(entry, catalog.packages, true) : null;
}

/**
 * «ДиВи» without its title: the one who answers, its manner, its voice and its word, then the fold. `onAll` opens all
 * characters, `onCard` the card of one (its text, its update, its voice's model). `voice` — the row of the voice, `after` —
 * what stands between the character and the fold, `rest` — what else the fold holds: a Turbo's own panel has the voice on a page of its own.
 */
export function CharacterPage({
    onAll,
    onCard,
    voice: voiceRow,
    after,
    rest,
}: {
    onAll: () => void;
    onCard: (id: string) => void;
    voice?: ComponentChildren;
    after?: ComponentChildren;
    rest?: ComponentChildren;
}) {
    const panel = usePanel();
    const t = tr.characters;
    const [view, setView] = useState<CharactersView | null>(null);
    const [busy, setBusy] = useState<string | null>(null);
    /** What the last press said, next to the part it was made in. */
    const [note, setNote] = useState<{ at: 'manner' | 'word'; note: CharNote } | null>(null);
    const [window, setWindow] = useState<'say' | 'word' | null>(null);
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

    // The word (note 11 of the 19.11 test): on a speaker, the character's own word by the catalog, whether it is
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
    const setTones = (next: Record<string, number>) =>
        character &&
        void act('tones', 'manner', async () => {
            await api.chooseCharacter(character.id, { tones: next, voice: false });
            return t.mannerApplied;
        });
    // The speaker's word: the character's own, whether something here hears it and it listens.
    const ownWord = ownWordOf(view, catalog);
    const word = ownWord ? callWords.words?.find((entry) => entry.id === ownWord.id) : undefined;
    const findWord = (): void => (ownWord ? panel.go('magicplace', 'store', ownWord.id) : panel.go('magicplace', 'store', undefined, { kind: 'word' }));
    const setWord = (on: boolean) =>
        word &&
        void act(`word:${word.id}`, 'word', async () => {
            if (on) await chooseWord(callWords.station, word.id);
            else await restWord(callWords.station, word.id);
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

    if (absent) return <PersonaTab isAdmin={mayEdit} />;

    const p = tr.setPages.divi;
    // The word's switch: this computer's own ear on a computer, the character's word on a speaker.
    const wordRow = !view || relay ? null : computer ? (
        appVoice?.port && (
            <Row
                icon={
                    <Tile>
                        <KWave size={16} />
                    </Tile>
                }
                title={computerWord ? p.answerTo(computerWord.word) : t.word}
                sub={appVoice.wordApp || appVoice.word ? p.answerToSub : t.computerWordNone}
                end={
                    appVoice.wordApp || appVoice.word ? (
                        <>
                            <Chip>{p.experiment}</Chip>
                            <Toggle
                                checked={appVoice.word}
                                label={computerWord ? p.answerTo(computerWord.word) : t.word}
                                busy={busy === 'word:computer'}
                                disabled={!can('station.mode') || busy !== null}
                                onChange={setComputerWord}
                            />
                        </>
                    ) : can('plugins.manage') ? (
                        <Button size="sm" onClick={findWord}>
                            {t.wordFind}
                        </Button>
                    ) : undefined
                }
            />
        )
    ) : (
        <Row
            icon={
                <Tile>
                    <KWave size={16} />
                </Tile>
            }
            title={word ? t.wordNamed(word.word) : ownWord ? t.wordNamed(ownWord.word) : t.word}
            sub={word ? (word.enabled ? t.wordListening : t.wordOff) : ownWord ? t.wordNotInstalled : t.wordNone}
            end={
                can('plugins.manage') ? (
                    word ? (
                        <Toggle checked={word.enabled} label={t.wordNamed(word.word)} busy={busy === `word:${word.id}`} disabled={busy !== null} onChange={setWord} />
                    ) : (
                        <Button size="sm" onClick={findWord}>
                            {t.wordFind}
                        </Button>
                    )
                ) : undefined
            }
        />
    );

    return (
        <>
            {!view ? (
                error ? (
                    <Note tone="danger">{error}</Note>
                ) : (
                    <SkeletonRows rows={2} icon label={t.reading} />
                )
            ) : (
                <RowGroup label={p.character}>
                    <div class="k-set-char-hero">
                        <CharAvatar character={character} station={relay} title={name} src={relay ? null : character?.avatar} color={character?.color} size={44} />
                        <div class="k-set-char-hero-main">
                            <h2 class="k-h3">{name}</h2>
                            <p class="k-sub">{relay ? t.relayAnswers : (character?.description ?? t.ownTextDescription)}</p>
                        </div>
                        <div class="k-set-char-hero-end">
                            {!relay && character && <PlaySample id={character.id} url={character.samples[0]?.url} label={character.title} />}
                            <Button size="sm" onClick={onAll}>
                                {p.change}
                            </Button>
                        </div>
                    </div>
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
                    {!relay && character && active?.update && <Row title={t.newVersionTitle} sub={t.newVersionSub} onClick={() => onCard(character.id)} />}
                    {!relay && chips && (
                        <div class="k-set-char-manner">
                            <span class="k-row-t">{p.manner}</span>
                            <MannerChips positions={positions} disabled={!mayEdit || busy !== null} onPick={setTones} />
                            {note?.at === 'manner' && <NoteLine note={note.note} />}
                            {!mayEdit && <p class="k-small">{t.adminChangesCharacter}</p>}
                        </div>
                    )}
                    {voiceRow}
                    {wordRow}
                </RowGroup>
            )}
            {/* The character's list did not come: its voice is still here to change. */}
            {!view && error && voiceRow && (
                <Section label={p.voiceAndWord} group>
                    {voiceRow}
                </Section>
            )}
            {note?.at === 'word' && <NoteLine note={note.note} />}

            {after}

            {view && (
                <More id="persona" inside={rest ? p.more : p.moreShort}>
                    {!relay && (
                        <Section title={p.character} group>
                            {tones.length > 0 && character && (
                                <Regulators tones={tones} positions={positions} disabled={!mayEdit || busy !== null} onPick={(id, at) => setTones({ ...positions, [id]: at })} />
                            )}
                            <Row title={t.textTitle} sub={active?.id === null ? t.ownTextDescription : t.textAbout} onClick={() => onCard(character?.id ?? active?.id ?? OWN)} />
                        </Section>
                    )}
                    {!chips && note?.at === 'manner' && <NoteLine note={note.note} />}
                    <Section title={p.voiceAndWord} group>
                        <Row title={tr.say.rowTitle} sub={p.saySub} onClick={() => setWindow('say')} />
                        {!relay && <Row title={p.otherWord} sub={p.otherWordSub} onClick={() => setWindow('word')} />}
                    </Section>
                    {rest}
                </More>
            )}
            {window === 'say' && <SaySheet health={panel.health} debug={panel.debug} onClose={() => setWindow(null)} />}
            {window === 'word' && <WordWindow onClose={() => setWindow(null)} />}
        </>
    );
}
