// What the pages «ДиВи» and «Разговор» share about hearing and voice (docs/plans/settings-simple.md): the state of a part
// that is not ready, the wake word with its window, the model of a character's voice on a Turbo. The rows and the windows
// of who recognizes the speech and who speaks are screens/speech-window.tsx.

import { useEffect, useState } from 'preact/hooks';

import { CharactersView, HomeVoicePlan, PartNow, api, can, problemOf } from '../api';
import { tr } from '../i18n';
import { KChat, KWarn } from '../kit/icons';
import { Button, DangerRow, Note, Progress, Row, Section, Tile } from '../kit/parts';
import { usePanel } from '../shell/context';
import { ask } from '../ui/confirm';
import { Sheet, WinSection } from '../ui/sheet';
import { defaultEngine, engineStatus, fitsDisk, planGb, usableEngines } from '../ui/voice-plan';
import { sentence } from '../voice/talk-key';
import { onComputer } from '../voice-input';
import { aliceOnly, chooseWord, removeWords, restWord, useCallWords } from './call-words';
import { plainTitle } from './speech-rows';
import { shareOf, stateWords } from './variants';
import { KPackage } from './voice-icons';
import { RadioRows } from './voice-input';
import '../kit/areas/set-voice.css';

/**
 * A part that is not ready: its state in words, its problem, and the button that mends it (variants.tsx, `fix`). What this
 * computer has of its own goes by its name, «Pokka Mini: готовится, 45%»: the former voice may speak till then.
 */
export function PartProblem({ part, now, onFix }: { part: 'hearing' | 'voice'; now: PartNow; onFix: (fix: NonNullable<PartNow['fix']>) => void }) {
    const words = stateWords(now);
    if (!words && !now.problem) return null;
    const share = shareOf(now);
    const problem = now.problem && sentence(now.problem);
    const fix = now.fix && now.fix !== 'language' && can('models.manage') ? now.fix : null;
    return (
        <div>
            <Row
                icon={<Tile>{now.state === 'preparing' ? <span class="k-spinner" aria-hidden="true" /> : <KWarn size={16} />}</Tile>}
                title={words ? `${now.side === 'here' ? plainTitle(now.title) : tr.variants.parts[part]}: ${words}` : problem}
                sub={words ? problem : undefined}
                end={
                    fix && (
                        <Button size="sm" onClick={() => onFix(fix)}>
                            {tr.variants.fix[fix]}
                        </Button>
                    )
                }
            />
            {share !== undefined && (
                <div class="k-set-voice-under">
                    <Progress value={share} label={tr.variants.parts[part]} />
                </div>
            )}
        </div>
    );
}

/** The word a speaker answers to now: one of the home's own, else the «Алиса» every Station hears by itself. */
export function useSpeakerWord(): string {
    const { words } = useCallWords();
    return words?.find((word) => word.enabled)?.word ?? tr.wizard.alice;
}

/**
 * The window «Слово-активатор» (finding 11 of the 19.11 test): every word that stands, which one the speaker listens
 * for, «Включить» another (the former one goes off: it listens for one), «Выключить», «Только «Алиса»», «Убрать все
 * слова». An own word comes paired with a character (magicplace/filters.ts); none yet: to the catalog, at the words.
 */
export function WordWindow({ onClose }: { onClose: () => void }) {
    const t = tr.voiceHome;
    const panel = usePanel();
    const { words, reload, station } = useCallWords();
    const fallback = onComputer() ? tr.core.assistant : tr.wizard.alice;
    const mayManage = can('plugins.manage');
    const [busy, setBusy] = useState<string | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const on = words?.find((word) => word.enabled);
    const run = async (key: string, job: () => Promise<void>): Promise<void> => {
        setBusy(key);
        setProblem(null);
        try {
            await job();
        } catch (e) {
            setProblem(problemOf(e));
        } finally {
            setBusy(null);
            reload();
        }
    };
    const removeAll = async (): Promise<void> => {
        if (!words?.length) return;
        const yes = await ask({ title: t.wordRemoveAllTitle, text: t.wordRemoveAllText, ok: t.wordRemoveAll, danger: true });
        if (yes) await run('remove', () => removeWords(station, words));
    };
    return (
        <Sheet title={t.wordTitle} about={on ? t.wordIs(on.word) : t.wordDefault(fallback)} icon={<KChat size={20} />} onClose={onClose}>
            <p class="k-set-voice-note">{words?.length ? t.wordAboutMany : t.wordAbout}</p>
            {!!words?.length && (
                <WinSection title={t.wordsTitle} group>
                    {words.map((word) => (
                        <Row
                            key={word.id}
                            title={tr.models.quoted(word.word)}
                            sub={word.enabled ? t.wordListening : t.wordOff}
                            end={
                                mayManage && (
                                    <Button
                                        size="sm"
                                        busy={busy === word.id}
                                        disabled={busy !== null}
                                        onClick={() => void run(word.id, () => (word.enabled ? restWord(station, word.id) : chooseWord(station, word.id)))}
                                    >
                                        {word.enabled ? t.wordTurnOff : t.wordTurnOn}
                                    </Button>
                                )
                            }
                        />
                    ))}
                </WinSection>
            )}
            <div class="k-chips">
                {mayManage && on && (
                    <Button busy={busy === 'alice'} disabled={busy !== null} onClick={() => void run('alice', () => aliceOnly(station, words ?? []))}>
                        {t.wordAliceOnly(fallback)}
                    </Button>
                )}
                {mayManage && <Button onClick={() => panel.go('magicplace', 'store', undefined, { kind: 'word' })}>{t.wordFind}</Button>}
                {can('persona.edit') && <Button onClick={() => panel.go('character', 'characters')}>{t.wordOpen}</Button>}
            </div>
            {problem && <Note tone="danger">{problem}</Note>}
            {mayManage && !!words?.length && (
                <WinSection group>
                    <DangerRow disabled={busy !== null} onClick={() => void removeAll()}>
                        {t.wordRemoveAll}
                    </DangerRow>
                </WinSection>
            )}
        </Sheet>
    );
}

/**
 * The model of the character's voice on a Turbo: the same choice as in the install wizard (ui/voice-plan.tsx), without
 * the wizard. The centre keeps the choice and tells the Turbo, which installs the model and turns the voice on itself.
 */
function useCharacterVoicePlan() {
    const panel = usePanel();
    const [characters, setCharacters] = useState<CharactersView | null>(null);
    const [plan, setPlan] = useState<HomeVoicePlan | null>(null);
    useEffect(() => {
        let alive = true;
        api.characters()
            .then((fresh) => alive && setCharacters(fresh))
            .catch(() => undefined);
        return () => {
            alive = false;
        };
    }, [panel.version]);
    const id = characters?.active?.id ?? null;
    const character = characters?.characters.find((entry) => entry.id === id);
    // The built-in ones (Alice, ДиВи) have no voice of their own on the computer: nothing to choose.
    const own = !!character && !character.builtin && !!character.package;
    useEffect(() => {
        if (!own || !id) return;
        let alive = true;
        const read = (): void =>
            void api
                .homeVoicePlan({ character: id })
                .then((fresh) => alive && setPlan(fresh))
                .catch(() => alive && setPlan(null));
        read();
        const timer = setInterval(read, 15_000);
        return () => {
            alive = false;
            clearInterval(timer);
        };
    }, [own, id]);
    return { id, character: own ? character : undefined, plan: own ? plan : null, setPlan };
}

/**
 * «Модель голоса «Рик»»: what the character's voice sounds on now, and its window to move it to another model.
 * `section` — in a framed part of its own with this caption (a Turbo's window, «Модели и голоса»).
 */
export function CharacterVoiceRow({ section }: { section?: string } = {}) {
    const t = tr.voiceHome;
    const voice = useCharacterVoicePlan();
    const [open, setOpen] = useState(false);
    if (!voice.character || !voice.plan) return null;
    const plan = voice.plan;
    const choices = usableEngines(plan);
    // «Сейчас»: what is truly installed for the character's voice — the Turbo names it in `plan.chosen` (21.11).
    const current = plan.plan?.chosen ?? plan.chosen ?? null;
    const currentRow = choices.find((choice) => choice.id === current);
    const row = (
        <Row
            icon={
                <Tile>
                    <KPackage size={16} />
                </Tile>
            }
            title={t.modelTitle(voice.character.title)}
            sub={!plan.plan ? t.modelAway : choices.length === 0 ? t.modelNone : currentRow ? t.modelNow(currentRow.title, engineStatus(currentRow)) : undefined}
            onClick={plan.plan && choices.length > 0 ? () => setOpen(true) : undefined}
        />
    );
    return (
        <>
            {section ? (
                <Section title={section} group>
                    {row}
                </Section>
            ) : (
                row
            )}
            {open && <CharacterVoiceWindow voice={voice} onClose={() => setOpen(false)} />}
        </>
    );
}

/** The window of the character voice's model: the models it can sound on, room and memory before the button. */
function CharacterVoiceWindow({ voice, onClose }: { voice: ReturnType<typeof useCharacterVoicePlan>; onClose: () => void }) {
    const t = tr.voiceHome;
    const w = tr.wizard;
    const plan = voice.plan!;
    const [picked, setPicked] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const [note, setNote] = useState<{ ok: boolean; text: string } | null>(null);
    const choices = usableEngines(plan);
    const computer = plan.plan?.computer ?? plan.turbo?.name ?? '';
    const current = plan.plan?.chosen ?? plan.chosen ?? null;
    const engine = picked ?? current ?? defaultEngine(plan);
    const pickedRow = choices.find((choice) => choice.id === engine);
    const tight = choices.filter((choice) => !fitsDisk(choice));
    const apply = async (): Promise<void> => {
        if (!engine || !voice.id) return;
        setBusy(true);
        setNote(null);
        try {
            voice.setPlan(await api.setHomeVoiceEngine({ character: voice.id }, engine));
            setPicked(null);
            setNote({ ok: true, text: t.modelApplied });
        } catch (e) {
            setNote({ ok: false, text: problemOf(e) });
        } finally {
            setBusy(false);
        }
    };
    return (
        <Sheet
            title={t.modelTitle(voice.character!.title)}
            about={computer ? t.modelSub(computer) : undefined}
            icon={<KPackage size={20} />}
            onClose={onClose}
            footer={
                can('models.manage') &&
                pickedRow &&
                engine !== current && (
                    <>
                        <span class="k-win-grow" />
                        <Button kind="dark" busy={busy} onClick={() => void apply()}>
                            {t.modelApply(pickedRow.title)}
                        </Button>
                    </>
                )
            }
        >
            <WinSection title={w.engineSection}>
                <RadioRows
                    label={w.engineSection}
                    value={engine}
                    onPick={(next) => {
                        setPicked(next);
                        setNote(null);
                    }}
                    items={choices.map((choice) => ({
                        id: choice.id,
                        title: [choice.title, choice.recommended && tr.voiceLab.recommended, choice.bestQuality && tr.voiceLab.bestQuality].filter(Boolean).join(' · '),
                        sub: engineStatus(choice),
                        disabled: !fitsDisk(choice),
                        under:
                            choice.state === 'installing' ? (
                                <div class="k-set-voice-under is-inner">
                                    <Progress value={choice.percent ?? 0} label={w.stepModel(choice.title, computer)} />
                                </div>
                            ) : undefined,
                    }))}
                />
            </WinSection>
            {tight.length > 0 && <Note tone="warn">{t.modelNoRoom(tight.map((choice) => choice.title).join(', '), planGb(tight[0].freeDiskMb))}</Note>}
            {/* The one that speaks already has its memory. */}
            {pickedRow && engine !== current && pickedRow.ramFits === false && <Note tone="warn">{w.ramShort(planGb(pickedRow.ramMb), planGb(pickedRow.freeRamMb))}</Note>}
            {plan.turbo && !plan.turbo.up && <Note>{w.turboAway(plan.turbo.name)}</Note>}
            {note && (
                <p class={`k-set-voice-note${note.ok ? ' is-ok' : ' is-error'}`} role={note.ok ? 'status' : 'alert'}>
                    {note.text}
                </p>
            )}
        </Sheet>
    );
}
