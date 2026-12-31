// The short setup of the character (docs/plans/one-interface.md, decision 7; board `PcPersona`): pick the character,
// its manner from ready ones, the voice, and how it thinks; the full pages stay in «Настройки». A window: it opens from
// the character's panel («Настроить персонажа») and by the DiVi on the desk (`openPersona`). The tab «Персонаж» of the
// panel shows the same setup inline.
// - The character: `/api/v1/characters`, chosen as on the character's page (a voice that needs a model opens its window).
// - The manner: ready sets of the three regulators «Ирония», «Теплота», «Подробность» (system_prompt.rs), kept here;
//   «Тонкая настройка» opens the page «ДиВи» of the settings, where the regulators stand under the same chips.
// - The voice: the ready voices of this computer (`/api/v1/speech/variants`). A press chooses the voice and the
//   character says a phrase in it: `POST /api/v1/talk/speech` speaks in the home's voice and takes no other one, so a
//   voice is heard once it is chosen (docs/plans/one-interface-later.md, item 6).
// - «Думать дольше над трудным»: the brain choice's `effort` (only Claude has it), and the row to «Модель».
// «Скорость» is not built (answer 1 of the plan).

import { useEffect, useState } from 'preact/hooks';
import { MANNERS, MANNER_TONES, mannerTitle, type MannerId } from './manners';

import {
    api,
    can,
    isTight,
    needsOf,
    problemOf,
    talkSpeech,
    type BrainView,
    type CharacterView,
    type CharactersView,
    type VariantChipView,
    type VariantsView,
} from '../api';
import { useAudio } from '../audio';
import { closePersona } from '../face/state';
import { tr } from '../i18n';
import { Mark } from '../kit/frame';
import { KMic, KPlay, KPlus } from '../kit/icons';
import { ChipButton, Chips, ChoiceCard, Note, Row, RowGroup, Section, SkeletonRows, Toggle } from '../kit/parts';
import { usePanel } from '../shell/context';
import { useMediaUrl } from '../ui/media';
import { showSettling } from '../magicplace/settling';
import { useNeedsFlow } from '../ui/needs';
import { Sheet } from '../ui/sheet';
import '../kit/areas/face.css';

/** The three regulators of the built-in character (crates/duowave-brain/src/dialog/system_prompt.rs). */
/** The ready manners are the same five chips as on the page «Персонаж» (screens/manners.ts). */
const TONE_IDS = MANNER_TONES;
const mannerName = (id: MannerId): string => mannerTitle(id);

/** The window of the short setup: the character's mark and name, one line, the setup. */
export function PersonaQuick({ part }: { part?: PersonaPart }) {
    const panel = usePanel();
    const [name, setName] = useState<string | null>(null);
    const title = part === 'voice' ? tr.face.voice : part === 'think' ? tr.face.think : (name ?? tr.one.tabPersona);
    return (
        <Sheet
            title={title}
            about={part ? undefined : tr.face.personaAbout}
            icon={<Mark size={36} />}
            onClose={closePersona}
            footer={
                // «Все настройки …» in the window's foot (owner 19.12): it leaves the window for «Настройки».
                <button
                    type="button"
                    class="k-face-quiet k-face-all"
                    onClick={() => {
                        closePersona();
                        panel.go('settings', 'persona');
                    }}
                >
                    {tr.face.allSettings}
                </button>
            }
        >
            <PersonaSetup onName={setName} part={part} />
        </Sheet>
    );
}

/** What the setup reads: the characters, the brain's choice, the voices of this computer. */
function useSetupData(): {
    characters: CharactersView | null;
    brain: BrainView | null;
    voices: VariantsView | null;
    problem: string | null;
    reread: () => void;
    setBrain: (view: BrainView) => void;
    setVoices: (view: VariantsView) => void;
} {
    const panel = usePanel();
    const [characters, setCharacters] = useState<CharactersView | null>(null);
    const [brain, setBrain] = useState<BrainView | null>(null);
    const [voices, setVoices] = useState<VariantsView | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const [again, setAgain] = useState(0);
    useEffect(() => {
        let alive = true;
        if (can('station.view'))
            api.characters()
                .then((view) => {
                    if (!alive) return;
                    setCharacters(view);
                    setProblem(null);
                })
                .catch((error) => alive && setProblem(problemOf(error)));
        // The brain's choice is read by who sees the connections, as on the character's page.
        if (can('connectors.view'))
            api.brain()
                .then((view) => alive && setBrain(view))
                .catch(() => undefined);
        api.variants()
            .then((view) => alive && setVoices(view))
            .catch(() => undefined);
        return () => {
            alive = false;
        };
    }, [panel.version, again]);
    return { characters, brain, voices, problem, reread: () => setAgain((n) => n + 1), setBrain, setVoices };
}

/** A character's small picture in its card: the DiVi for the built-in one, its avatar, or its first letter. */
function Who({ character }: { character: CharacterView }) {
    const url = useMediaUrl(character.avatar);
    if (character.builtin && !character.avatar) return <Mark size={28} />;
    return (
        <span class="k-face-who-icon" aria-hidden="true">
            {url ? <img src={url} alt="" /> : (character.title.trim()[0] ?? '?').toUpperCase()}
        </span>
    );
}

/**
 * The setup itself: «Персонаж», «Характер», «Голос», «Как думает». Changes take effect at once, without a save button:
 * a chosen chip is the choice. `inline` — inside the character's panel: two characters in a row, not four.
 */
/** One part of the setup, opened from a row of the quick settings (docs/plans/simpler-hub.md, H4); none — all of it. */
export type PersonaPart = 'persona' | 'voice' | 'think';

export function PersonaSetup({ inline, onName, part }: { inline?: boolean; onName?: (name: string) => void; part?: PersonaPart }) {
    const t = tr.face;
    const panel = usePanel();
    const audio = useAudio();
    const data = useSetupData();
    const [busy, setBusy] = useState<string | null>(null);
    const [note, setNote] = useState<{ text: string; failed?: boolean } | null>(null);
    /** Memory is tight for this character's voice: the next press chooses it anyway. */
    const [tight, setTight] = useState<string | null>(null);
    const needs = useNeedsFlow((message) => {
        setNote({ text: message });
        data.reread();
    });
    const active = data.characters?.active ?? null;
    const current = active?.id ? data.characters?.characters.find((entry) => entry.id === active.id) : undefined;
    const name = current?.title ?? tr.onbTry.wake.computer;
    useEffect(() => onName?.(name), [name]);
    const mayCharacter = can('persona.edit');
    // A page of its own takes the screen: the window and the panel close.
    const go = (page: string, item?: string, query?: Record<string, string>) => {
        closePersona();
        panel.go(page === 'catalog' ? 'apps' : 'settings', page === 'catalog' ? 'catalog' : page, item, query ?? {});
    };

    const run = async (key: string, job: () => Promise<string | null>): Promise<void> => {
        setBusy(key);
        setNote(null);
        try {
            const said = await job();
            if (said) setNote({ text: said });
        } catch (error) {
            setNote({ text: problemOf(error), failed: true });
        } finally {
            setBusy(null);
        }
    };

    // ─── The character ───
    const choose = (character: CharacterView) =>
        void run(`who:${character.id}`, async () => {
            if (character.id === active?.id) return null;
            const retry = ({ install, anyway }: { install: boolean; anyway: boolean }) => api.chooseCharacter(character.id, { install, anyway });
            try {
                const result = await api.chooseCharacter(character.id, tight === character.id ? { anyway: true } : {});
                setTight(null);
                data.reread();
                const wanted = result.voice?.needs ?? character.voice.needs;
                if (result.voice?.state === 'needs' && wanted) {
                    if (!can('models.manage')) return tr.characters.spokenReserveRestricted;
                    needs.open({ who: character.title, homeVoice: { character: character.id }, needs: wanted, fallback: character.voice.fallback?.title, retry });
                    return tr.characters.spokenReserveNeeds;
                }
                return result.voice?.pending ? t.chosenInstalling(character.title) : t.chosen(character.title);
            } catch (error) {
                const wanted = needsOf(error);
                if (isTight(error)) {
                    setTight(character.id);
                    return problemOf(error);
                }
                if (wanted && can('models.manage')) {
                    needs.open({ who: character.title, homeVoice: { character: character.id }, needs: wanted, fallback: character.voice.fallback?.title, retry });
                    return null;
                }
                throw error;
            }
        });

    // ─── The manner ───
    const tones = current?.tones ?? [];
    const regulated = TONE_IDS.every((id) => tones.some((tone) => tone.id === id));
    const toneAt = (id: string): number => active?.tones?.[id] ?? tones.find((tone) => tone.id === id)?.default ?? 1;
    const manner = MANNERS.find((entry) => TONE_IDS.every((id) => entry.tones[id] === toneAt(id)))?.id ?? null;
    const setManner = (id: string) =>
        current &&
        void run(`manner:${id}`, async () => {
            const set = MANNERS.find((entry) => entry.id === id)!.tones;
            // Other regulators of the character, if it has more, keep their places.
            const next = Object.fromEntries(tones.map((tone) => [tone.id, tone.id in set ? set[tone.id as keyof typeof set] : toneAt(tone.id)]));
            await api.chooseCharacter(current.id, { tones: next, voice: false });
            data.reread();
            return t.mannerApplied;
        });

    // ─── The voice ───
    const voices = data.voices;
    const here = voices?.voice.side === 'here';
    const sayIn = (chip: VariantChipView) =>
        audio.toggle(`persona-voice:${chip.modelId}:${chip.voiceId}`, () => talkSpeech(t.voicePhrase(name), undefined, { modelId: chip.modelId, voiceId: chip.voiceId }));
    const pickVoice = (chip: VariantChipView) =>
        void run(`voice:${chip.modelId}:${chip.voiceId}`, async () => {
            if (!(chip.active && here)) {
                // The voice of this computer: a voice from the internet gives way to the one chosen here.
                if (voices?.voice.side === 'cloud') data.setVoices(await api.setVariant({ voice: 'here' }));
                const { pending, needsRestart } = await api.activateTts(chip.modelId, chip.voiceId, false, true);
                data.reread();
                if (pending) return t.voiceInstalling(chip.title);
                // The voice is downloaded, but its server does not know it yet: without a restart it is silent.
                if (needsRestart) await api.restartServer('tts');
            }
            await sayIn(chip);
            return null;
        });

    // The character's own voice (from its package): first among the chips, so a voice tried on is easy to give back
    // (owner's hand check 01.12: going back took «Голос и слух» → «Изменить» and a search in the list).
    const ownVoice = current && !current.builtin && current.voice.state !== 'none' ? current.voice : null;
    const ownInUse = !!ownVoice && !(voices?.voices ?? []).some((chip) => chip.active && here);
    const pickOwn = () =>
        current &&
        void run('voice:own', async () => {
            if (!ownInUse) {
                const retry = ({ install, anyway }: { install: boolean; anyway: boolean }) => api.chooseCharacter(current.id, { install, anyway });
                const result = await api.chooseCharacter(current.id, {});
                data.reread();
                const wanted = result.voice?.needs ?? current.voice.needs;
                if (result.voice?.state === 'needs' && wanted) {
                    if (!can('models.manage')) return tr.characters.spokenReserveRestricted;
                    needs.open({ who: current.title, homeVoice: { character: current.id }, needs: wanted, fallback: current.voice.fallback?.title, retry });
                    return null;
                }
                if (result.voice?.pending) return t.voiceInstalling(current.title);
            }
            // The voice is still installing: its window shows how it goes.
            if (ownVoice?.state === 'installing') {
                showSettling();
                return null;
            }
            await audio.toggle('persona-voice:own', () => talkSpeech(t.voicePhrase(name)));
            return null;
        });

    // ─── How it thinks ───
    const brain = data.brain;
    // Only Claude thinks longer by `effort`; the gateway reports it for Claude alone.
    const effort = brain?.status.effort;
    const longer = effort === 'high' || effort === 'xhigh' || effort === 'max';
    const setLonger = (on: boolean) =>
        void run('effort', async () => {
            data.setBrain(await api.chooseBrain({ effort: on ? 'high' : 'low' }));
            return t.thinkApplied;
        });
    const fast = brain?.status.profiles?.fast;
    const provider = fast?.title ?? brain?.providers.find((entry) => entry.id === brain.choice.fast?.provider)?.title;

    if (!data.characters && data.problem) return <Note tone="warn">{data.problem}</Note>;
    if (!data.characters) return <SkeletonRows rows={4} label={tr.ui.loading} />;
    const list = data.characters.characters.filter((entry) => !entry.problem);
    // The order stays as the hub gives it: a pick moves only the ring (owner 19.12), the strip scrolls to the one picked.
    const sorted = list;

    return (
        <div class={`k-face-setup${inline ? ' is-inline' : ''}`}>
            {(!part || part === 'persona') && (
            <>
            <Section title={tr.one.tabPersona}>
                <div
                    class="k-face-who"
                    role="group"
                    aria-label={tr.one.tabPersona}
                    ref={(strip) => strip?.querySelector<HTMLElement>('[aria-pressed="true"]')?.scrollIntoView({ block: 'nearest', inline: 'nearest' })}
                >
                    {sorted.map((character) => (
                        <ChoiceCard
                            key={character.id}
                            selected={character.id === active?.id}
                            disabled={!mayCharacter || busy !== null}
                            title={character.title}
                            sub={character.builtin ? t.builtin : character.description}
                            onClick={() => choose(character)}
                        >
                            <Who character={character} />
                        </ChoiceCard>
                    ))}
                    <button type="button" class="k-face-more" onClick={() => go('catalog', undefined, { kind: 'character' })}>
                        <KPlus size={20} />
                        <span class="k-choice-t">{t.others}</span>
                        <span class="k-choice-s">{t.inCatalog}</span>
                    </button>
                </div>
                {tight && <p class="k-small">{t.chooseAnyway}</p>}
            </Section>

            <Section
                title={t.manner}
                aside={
                    <button type="button" class="k-face-quiet" onClick={() => go('persona')}>
                        {t.fineTuning}
                    </button>
                }
            >
                {regulated ? (
                    <Chips label={t.manner}>
                        {MANNERS.map((entry) => (
                            <ChipButton key={entry.id} selected={manner === entry.id} disabled={!mayCharacter || busy !== null} onClick={() => setManner(entry.id)}>
                                {mannerName(entry.id)}
                            </ChipButton>
                        ))}
                    </Chips>
                ) : (
                    <div class="k-chips">
                        <p class="k-sub">{t.mannerOwn}</p>
                    </div>
                )}
                <p class="k-field-note">{regulated && !manner ? t.mannerCustom : t.fromNext}</p>
            </Section>
            </>
            )}

            {(!part || part === 'voice') && voices && voices.voices.length > 0 && (
                <Section title={part ? undefined : t.voice} label={t.voice}>
                    <Chips label={t.voice}>
                        {ownVoice && (
                            <ChipButton
                                selected={ownInUse}
                                icon={busy === 'voice:own' ? <span class="k-spinner" aria-hidden="true" /> : <KPlay size={16} />}
                                disabled={!can('models.manage') || busy !== null}
                                onClick={pickOwn}
                            >
                                {ownVoice.state === 'installing' ? t.characterVoiceGoing(ownVoice.progress ?? null) : t.characterVoice}
                            </ChipButton>
                        )}
                        {voices.voices.map((chip) => {
                            const key = `${chip.modelId}:${chip.voiceId}`;
                            return (
                                <ChipButton
                                    key={key}
                                    selected={chip.active && here}
                                    icon={busy === `voice:${key}` ? <span class="k-spinner" aria-hidden="true" /> : <KPlay size={16} />}
                                    disabled={!can('models.manage') || busy !== null}
                                    label={t.voiceLabel(chip.title)}
                                    onClick={() => pickVoice(chip)}
                                >
                                    {chip.title}
                                </ChipButton>
                            );
                        })}
                        <ChipButton icon={<KMic size={16} />} onClick={() => go('persona')}>
                            {t.ownVoice}
                        </ChipButton>
                        <button type="button" class="k-face-quiet" onClick={() => go('persona')}>
                            {t.allVoices}
                        </button>
                    </Chips>
                    <p class="k-field-note">{t.voiceHint(name)}</p>
                </Section>
            )}

            {(!part || part === 'think') && (brain || can('station.view')) && (
                <Section title={part ? undefined : t.think} label={t.think}>
                    <RowGroup>
                        {effort !== undefined && (
                            <Row
                                title={t.thinkLonger}
                                sub={t.thinkLongerSub}
                                end={<Toggle checked={longer} label={t.thinkLonger} disabled={!can('models.manage')} busy={busy === 'effort'} onChange={setLonger} />}
                            />
                        )}
                        <Row title={tr.one.pages.thinking.title} sub={t.modelSub} value={provider} onClick={() => go('thinking')} />
                    </RowGroup>
                </Section>
            )}

            {note && (
                <p class={`k-small${note.failed ? ' k-face-trouble' : ''}`} role={note.failed ? 'alert' : 'status'}>
                    {note.text}
                </p>
            )}
            {inline && (
                <button type="button" class="k-face-quiet" onClick={() => go('persona')}>
                    {t.allSettings}
                </button>
            )}
            {needs.dialog}
        </div>
    );
}
