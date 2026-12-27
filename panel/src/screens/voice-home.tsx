// «Голос и слух» (docs/plans/one-interface.md, stage 6; board `SetVoice`): the parts «Слух» and «Голос», laid out with
// the kit. One page holds the voice: the former «Настройки» → «Голос» and «Слух» and the tab «Голос» of «Персонаж».
// - «Слух»: where speech is recognised (on the computer or in the cloud), the hearing models with their download, all
//   the models in a window, the wake word, and «Где работает»: which device hears now, leading to its page.
// - «Голос»: where the answers are voiced, whose voice answers on a speaker, the answer's voice with «Послушать» and
//   all the voices in a window, the character voice's model on a Turbo, the own voice and «Сказать текст».
// The former shell (a Turbo's own panel, a speaker's window through this computer) shows the same parts on its pages
// «Слух» and «Голос»; through the speaker's window the computer's own models open as its page in a frame.

import { useEffect, useState } from 'preact/hooks';

import { CharactersView, HomeVoice, HomeVoicePlan, PartNow, VariantsView, WhereRow, api, can, problemOf, talkSpeech } from '../api';
import { useHelpers } from '../helpers';
import { centreOf, useHomeDevices, useThisDevice } from '../home-devices';
import { tr } from '../i18n';
import { KCharacter, KChat, KCheck, KDevices, KGlobe, KUser, KWave, KWarn } from '../kit/icons';
import { Button, Chip, DangerRow, Note, Progress, Row, Section, Segments, SkeletonRows, Tile, Toggle } from '../kit/parts';
import { usePanel } from '../shell/context';
import { ask } from '../ui/confirm';
import { Sheet, WinSection } from '../ui/sheet';
import { defaultEngine, engineStatus, fitsDisk, planGb, usableEngines } from '../ui/voice-plan';
import { VIA } from '../via';
import { onComputer, useOnComputer } from '../voice-input';
import { WaitingCard } from '../voice/pending-voice';
import { aliceOnly, chooseWord, removeWords, restWord, useCallWords } from './call-words';
import { CloudSpeechWindow } from './cloud-speech';
import { languageName, localAsrLine, localAsrPercent, useLocalAsr } from './local-asr';
import { deviceName } from './device-parts';
import { HearingModelsWindow, HomeVoiceRow, OwnVoiceWindow, VoicesWindow, listenOf, useModels } from './models';
import { SaySheet } from './say';
import { useVariants } from './variants';
import { KPackage, KSound } from './voice-icons';
import { AlwaysMicRow, MicKeySection, OwnVoiceRow, RadioRows, VoicesApartRow } from './voice-input';
import { ListenButton } from './voice-lab';
import { useWhereChoice } from './where-choice';
import '../kit/areas/set-voice.css';

/** Who gives the ability now (`/api/v1/helpers` → `now`) and what the helper said of it: the model, the voice, languages. */
export function useWhere(ability: 'voice' | 'hearing'): { row?: WhereRow; details?: { model?: string; voice?: string; languages?: string[] } } {
    const { view } = useHelpers();
    const row = view?.now.find((entry) => entry.ability === ability);
    const helper =
        row?.by === 'helper'
            ? view?.helpers.find((entry) => entry.id === row.helper)
            : row?.by === 'here'
              ? view?.helpers.find((entry) => entry.builtin)
              : undefined;
    return { row, details: helper?.abilities.find((entry) => entry.id === ability)?.details };
}

/**
 * «Где работает» (later-note, item 4): which device hears or speaks now. With more than this computer to do it, the row
 * opens the choice of the device (stage 10, item 6); else it leads to the device's page. A cloud leads to its settings.
 */
function WhereNowRow({ ability, onCloud }: { ability: 'voice' | 'hearing'; onCloud: () => void }) {
    const t = tr.setVoice;
    const panel = usePanel();
    const { row } = useWhere(ability);
    const devices = useHomeDevices();
    const centre = centreOf(devices.view);
    const mine = useThisDevice(devices.view, panel.health);
    // «Где работает» as a choice (stage 10, item 6): with more than this computer to do it, a window to pick the device.
    const choice = useWhereChoice(ability);
    if (!row) return null;
    const here = row.by === 'here';
    const device = here ? centre : row.by === 'helper' ? devices.view?.devices.find((entry) => entry.id === `turbo:${row.helper}`) : undefined;
    const value =
        here && (!centre || mine?.id === centre.id)
            ? tr.one.thisComputer
            : device
              ? device.name
              : row.by === 'helper'
                ? (row.name ?? row.helper ?? '')
                : row.by === 'cloud'
                  ? t.whereCloud
                  : row.by === 'yandex'
                    ? t.whereYandex
                    : t.whereNone;
    const open =
        row.by === 'cloud'
            ? onCloud
            : device
              ? () => panel.go('settings', 'devices', device.id)
              : row.by === 'here' || row.by === 'helper' || row.by === 'yandex'
                ? () => panel.go('settings', 'devices')
                : undefined;
    return (
        <>
            <Row
                compact
                icon={
                    <Tile>
                        <KDevices size={16} />
                    </Tile>
                }
                title={t.where}
                value={value}
                onClick={choice.offered ? choice.open : open}
            />
            {choice.window}
        </>
    );
}

/** Is the voice given by another device than the hearing: then «Голос» has its own «Где работает». */
function useVoiceElsewhere(): boolean {
    const hearing = useWhere('hearing').row;
    const voice = useWhere('voice').row;
    return !!voice && !!hearing && (voice.by !== hearing.by || voice.helper !== hearing.helper);
}

/** «На компьютере · В облаке» for hearing or voice (the variants of docs/plans/onboarding-computer.md, part F). */
function SideRow({
    part,
    view,
    busy,
    onPick,
}: {
    part: 'hearing' | 'voice';
    view: VariantsView;
    busy: boolean;
    onPick: (side: 'here' | 'cloud') => void;
}) {
    const t = tr.setVoice;
    const side = view[part].side;
    const label = part === 'hearing' ? t.whereHear : t.whereSpeak;
    return (
        <div class="k-row k-set-voice-wrap is-seg">
            <Tile>{part === 'hearing' ? <KWave size={16} /> : <KSound size={16} />}</Tile>
            <span class="k-row-main">
                <span class="k-row-t">{label}</span>
            </span>
            <span class="k-row-end">
                <Segments<'here' | 'cloud'>
                    role="group"
                    size="sm"
                    label={part === 'hearing' ? t.whereHearLabel : t.whereSpeakLabel}
                    value={side === 'cloud' ? 'cloud' : side === 'here' ? 'here' : ('' as 'here')}
                    onChange={(next) => next !== side && onPick(next)}
                    items={[
                        { id: 'here', label: t.sideHere, disabled: busy || !can('models.manage') },
                        { id: 'cloud', label: t.sideCloud, disabled: busy || !can('models.manage') },
                    ]}
                />
            </span>
        </div>
    );
}

/** A part that is not ready: its state in words, its problem, and the button that mends it (variants.tsx, `fix`). */
function PartProblem({ part, now, onFix }: { part: 'hearing' | 'voice'; now: PartNow; onFix: (fix: NonNullable<PartNow['fix']>) => void }) {
    const words = now.state === 'preparing' ? (now.progress != null ? tr.variants.preparingPercent(now.progress) : tr.variants.preparing) : now.state === 'failed' ? tr.variants.failed : null;
    if (!words && !now.problem) return null;
    const fix = now.fix && now.fix !== 'language' && can('models.manage') ? now.fix : null;
    return (
        <div>
            <Row
                icon={
                    <Tile>
                        <KWarn size={16} />
                    </Tile>
                }
                title={words ? `${tr.variants.parts[part]}: ${words}` : tr.variants.parts[part]}
                sub={now.problem}
                end={
                    fix && (
                        <Button size="sm" onClick={() => onFix(fix)}>
                            {tr.variants.fix[fix]}
                        </Button>
                    )
                }
            />
            {now.state === 'preparing' && now.progress != null && (
                <div class="k-set-voice-under">
                    <Progress value={now.progress} label={tr.variants.parts[part]} />
                </div>
            )}
        </div>
    );
}

type HearingWindow = 'models' | 'cloud' | 'word' | null;

/**
 * «Слух»: where speech is recognised, the models with their download, all the models in a window, the wake word and
 * where it works. On a computer the rows come from the variants (`/api/v1/speech/variants`); a gateway without them (on
 * the speaker itself, or older) shows the row to the models' window, which holds the cloud's hearing there.
 */
function HearingSection({ anchor }: { anchor?: preact.Ref<HTMLDivElement> }) {
    const t = tr.setVoice;
    const panel = usePanel();
    const variants = useVariants();
    const view = variants.view;
    const [local] = useLocalAsr();
    const [open, setOpen] = useState<HearingWindow>(null);
    const [cloudProblem, setCloudProblem] = useState<string | null>(null);
    const [busy, setBusy] = useState<string | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const hearingHere = !!view && (view.hearing.side !== 'cloud' || view.bridge.on);

    const change = async (patch: Parameters<typeof api.setVariant>[0], key: string): Promise<boolean> => {
        setBusy(key);
        setProblem(null);
        try {
            variants.set(await api.setVariant(patch));
            return true;
        } catch (error) {
            if (patch.hearing === 'cloud') {
                // No key for the cloud yet: its window, with the gateway's words.
                setCloudProblem(problemOf(error));
                setOpen('cloud');
            } else setProblem(problemOf(error));
            return false;
        } finally {
            setBusy(null);
        }
    };
    const activate = async (id: string) => {
        if (!view) return;
        if (!hearingHere && !(await change({ hearing: 'here' }, id))) return;
        setBusy(id);
        try {
            await api.activateAsr(id);
            variants.reread();
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(null);
        }
    };
    const fix = (what: NonNullable<PartNow['fix']>) => {
        if (what === 'brain') return panel.go('settings', 'model');
        if (what === 'key') return setOpen('cloud');
        if (what === 'windows') return void api.openWindowsSecurity().catch(() => undefined);
        if (what === 'retry')
            return void api
                .restartServer('asr')
                .then(variants.reread)
                .catch((error) => setProblem(problemOf(error)));
        if (what === 'cloud') return void change({ hearing: 'cloud' }, 'side');
    };

    // The variants come with the page: until then grey rows of the same height, not rows of another gateway.
    if (!view && !variants.missing)
        return (
            <div ref={anchor} id="voice-hearing" class="k-set-voice-anchor">
                <Section title={t.hearing}>
                    <SkeletonRows rows={5} icon label={t.reading} />
                </Section>
            </div>
        );
    return (
        <div ref={anchor} id="voice-hearing" class="k-set-voice-anchor">
            <Section title={t.hearing} group>
                {view && <SideRow part="hearing" view={view} busy={busy === 'side'} onPick={(side) => void change({ hearing: side }, 'side')} />}
                {view && <PartProblem part="hearing" now={view.hearing} onFix={fix} />}
                {view && (view.bridge.possible || view.bridge.on) && (
                    <Row
                        title={t.bridge}
                        sub={view.bridge.on ? tr.variants.bridgeOn : undefined}
                        end={<Toggle checked={view.bridge.on} label={t.bridge} disabled={!can('models.manage') || busy === 'bridge'} onChange={(on) => void change({ bridge: on }, 'bridge')} />}
                    />
                )}
                {view?.hearing.side === 'cloud' && !view.bridge.on && (
                    <Row
                        compact
                        icon={
                            <Tile>
                                <KGlobe size={16} />
                            </Tile>
                        }
                        title={t.cloudService}
                        value={view.hearing.title}
                        onClick={() => {
                            setCloudProblem(null);
                            setOpen('cloud');
                        }}
                    />
                )}
                {view?.hearings.map((row) => {
                    const chosen = row.serving && hearingHere;
                    const note = row.serving ? t.modelServing : row.better ? t.modelBetter : t.modelFirst;
                    const mine = local && local.model === row.model;
                    const downloading = mine && local.phase === 'downloading';
                    return (
                        <div key={row.id}>
                            <Row
                                icon={
                                    <Tile>
                                        <KPackage size={16} />
                                    </Tile>
                                }
                                title={row.title}
                                sub={t.modelSub(note, row.sizeMb)}
                                end={
                                    chosen ? (
                                        <Chip tone="ok">
                                            <KCheck size={12} />
                                            {t.modelReady}
                                        </Chip>
                                    ) : can('models.manage') ? (
                                        <Button busy={busy === row.id || !!downloading} aria-label={row.installed ? t.chooseModel(row.title) : t.downloadModel(row.title)} onClick={() => void activate(row.id)}>
                                            {row.installed ? t.choose : t.download}
                                        </Button>
                                    ) : undefined
                                }
                            />
                            {mine && local.phase !== 'ready' && local.phase !== 'idle' && (
                                <div class="k-set-voice-under">
                                    {downloading && <Progress value={localAsrPercent(local)} label={tr.localAsr.progressLabel} />}
                                    <p class={`k-set-voice-note${local.phase === 'failed' ? ' is-error' : ''}`}>{local.phase === 'failed' ? (local.error ?? tr.localAsr.notStarted) : localAsrLine(local)}</p>
                                </div>
                            )}
                        </div>
                    );
                })}
                {local?.language && local.needs && (
                    <Row
                        icon={
                            <Tile>
                                <KWarn size={16} />
                            </Tile>
                        }
                        title={t.languageNeeds(languageName(local.language))}
                        sub={t.languageNeedsSub}
                        onClick={() => setOpen('models')}
                    />
                )}
                <Row
                    compact
                    icon={
                        <Tile>
                            <KPackage size={16} />
                        </Tile>
                    }
                    title={view ? t.allHearing : t.hearingModels}
                    onClick={() => setOpen('models')}
                />
                <WordRow onOpen={() => setOpen('word')} />
                <AlwaysMicRow />
                <OwnVoiceRow />
                <VoicesApartRow />
                <WhereNowRow ability="hearing" onCloud={() => setOpen('cloud')} />
            </Section>
            {problem && <Note tone="danger">{problem}</Note>}
            {/* Through the pass: this computer's own models, at its own gateway (one-interface-devices.md, D7). */}
            {open === 'models' &&
                (VIA ? (
                    <HearingModelsWindow own onClose={() => setOpen(null)} />
                ) : (
                    <HearingModelsWindow onClose={() => setOpen(null)} />
                ))}
            {open === 'cloud' && (
                <CloudSpeechWindow
                    part="hearing"
                    problem={cloudProblem}
                    onClose={() => setOpen(null)}
                    // Opened because «В облаке» was refused for want of a key: once the key is saved the note goes and
                    // the side the person asked for is taken (owner's checks 20.12: the note stayed over «работает»).
                    onChanged={() => {
                        if (!cloudProblem) return variants.reread();
                        setCloudProblem(null);
                        void change({ hearing: 'cloud' }, 'side');
                    }}
                />
            )}
            {open === 'word' && <WordWindow onClose={() => setOpen(null)} />}
        </div>
    );
}

/** «Слово-активатор»: the word the speaker (or the computer's ear) answers to now. */
export function WordRow({ onOpen }: { onOpen: () => void }) {
    const { words } = useCallWords();
    const on = words?.find((word) => word.enabled);
    const fallback = onComputer() ? tr.core.assistant : tr.wizard.alice;
    return (
        <Row
            compact
            icon={
                <Tile>
                    <KChat size={16} />
                </Tile>
            }
            title={tr.voiceHome.wordTitle}
            value={on ? on.word : fallback}
            onClick={onOpen}
        />
    );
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

type VoiceWindow = 'voices' | 'own' | 'say' | 'cloud' | null;

/** The name of the voice that answers now, short, for the row «Голос ответа»; `cloud` — a cloud voice answers. */
function useVoiceName(view: VariantsView | null, loading: boolean): { name: string; cloud: boolean } {
    const t = tr.setVoice;
    const panel = usePanel();
    const [home, setHome] = useState<HomeVoice | null>(null);
    const { row, details } = useWhere('voice');
    // Without a speaker (the mode «Микрофон», or no speaker yet) there is no Alice's voice: the speaker gave it.
    const stationless = useOnComputer() || panel.noStation;
    useEffect(() => {
        if (view) return;
        let alive = true;
        api.homeVoice()
            .then((fresh) => alive && setHome(fresh))
            .catch(() => undefined);
        return () => {
            alive = false;
        };
    }, [panel.version, !!view]);
    if (loading) return { name: '', cloud: false };
    if (view) return { name: view.voice.side === 'none' || !view.voice.title ? t.noVoice : view.voice.title, cloud: view.voice.side === 'cloud' };
    // The speaker chose Alice or the cloud: so it is, whoever gives the voice; otherwise the one who gives it now.
    const chosen = home && (home.offered || home.cloud) ? home.chosen : null;
    if (chosen === 'alice' && !stationless) return { name: t.aliceVoice, cloud: false };
    if (chosen === 'cloud' || row?.by === 'cloud') return { name: t.cloudVoice, cloud: true };
    if (row?.by === 'helper' || row?.by === 'here') return { name: details?.voice ?? (chosen === 'computer' ? home?.voice : undefined) ?? t.computerVoice, cloud: false };
    return { name: stationless ? t.noVoice : t.aliceVoice, cloud: false };
}

/**
 * «Голос»: where the answers are voiced, whose voice answers on a speaker, the answer's voice with «Послушать», the
 * character voice's model on a Turbo, the own voice, «Сказать текст» and, when another device speaks than hears, where
 * it works. `waiting` — the card of a voice that waits for the owner stands above (the former page «Голос»).
 */
export function VoiceParts({ waiting = true }: { waiting?: boolean }) {
    const t = tr.setVoice;
    const panel = usePanel();
    const variants = useVariants();
    // The speaker that leans on this hub (the centre is a speaker): its voice is chosen in its window (owner 19.12).
    const centre = centreOf(useHomeDevices().view);
    const speaker = centre?.kind === 'station' ? centre : undefined;
    const view = variants.view;
    const models = useModels({ every: 15_000 });
    const elsewhere = useVoiceElsewhere();
    const loading = !view && !variants.missing;
    const { name, cloud } = useVoiceName(view, loading);
    const [open, setOpen] = useState<VoiceWindow>(null);
    const [cloudProblem, setCloudProblem] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const [listenProblem, setListenProblem] = useState<string | null>(null);

    const pickSide = async (side: 'here' | 'cloud') => {
        setBusy(true);
        setProblem(null);
        try {
            variants.set(await api.setVariant({ voice: side }));
        } catch (error) {
            if (side === 'cloud') {
                setCloudProblem(problemOf(error));
                setOpen('cloud');
            } else setProblem(problemOf(error));
        } finally {
            setBusy(false);
        }
    };
    const fix = (what: NonNullable<PartNow['fix']>) => {
        if (what === 'brain') return panel.go('settings', 'model');
        if (what === 'key') return setOpen('cloud');
        if (what === 'voice') return setOpen('voices');
        if (what === 'windows') return void api.openWindowsSecurity().catch(() => undefined);
        if (what === 'retry')
            return void api
                .restartServer('tts')
                .then(variants.reread)
                .catch((error) => setProblem(problemOf(error)));
        if (what === 'cloud') return void pickSide('cloud');
    };
    // «Послушать» (later-note, item 6): a sample when the voice has one, else a phrase in the voice that answers now
    // (`/api/v1/talk/speech` takes no voice, so other voices without a sample have no button).
    const phrase = async (): Promise<Blob> => {
        setListenProblem(null);
        try {
            return await talkSpeech(t.samplePhrase);
        } catch (error) {
            setListenProblem(problemOf(error));
            throw error;
        }
    };
    const listen = cloud ? { id: 'phrase:cloud', load: phrase } : listenOf(models, phrase);

    if (loading)
        return (
            <>
                {waiting && <WaitingCard />}
                <Section title={t.voice}>
                    <SkeletonRows rows={4} icon label={t.reading} />
                </Section>
            </>
        );
    return (
        <>
            {waiting && <WaitingCard />}
            <Section title={t.voice} group>
                {view && <SideRow part="voice" view={view} busy={busy} onPick={(side) => void pickSide(side)} />}
                {view && <PartProblem part="voice" now={view.voice} onFix={fix} />}
                {speaker && <HomeVoiceRow name={deviceName(speaker, false)} onOpen={() => panel.go('settings', 'devices', speaker.id)} />}
                <div>
                    <div class="k-row k-set-voice-wrap">
                        <Tile>
                            <KCharacter size={16} />
                        </Tile>
                        <span class="k-row-main">
                            <span class="k-row-t">{t.answerVoice}</span>
                        </span>
                        <span class="k-row-value">{name}</span>
                        <span class="k-row-end">
                            {listen && <ListenButton id={listen.id} label={name} load={listen.load} />}
                            <Button onClick={() => setOpen('voices')}>{t.change}</Button>
                        </span>
                    </div>
                    {listenProblem && (
                        <div class="k-set-voice-under">
                            <p class="k-set-voice-note is-error" role="alert">
                                {listenProblem}
                            </p>
                        </div>
                    )}
                </div>
                {view && (
                    <Row
                        compact
                        icon={
                            <Tile>
                                <KGlobe size={16} />
                            </Tile>
                        }
                        title={tr.cloudSpeech.voiceWindow}
                        value={view.voice.side === 'cloud' ? view.voice.title : undefined}
                        onClick={() => {
                            setCloudProblem(null);
                            setOpen('cloud');
                        }}
                    />
                )}
                <CharacterVoiceRow />
                <Row
                    icon={
                        <Tile>
                            <KUser size={16} />
                        </Tile>
                    }
                    title={tr.voiceLab.ownVoice}
                    sub={tr.voiceHome.ownRowSub}
                    onClick={() => setOpen('own')}
                />
                <Row
                    icon={
                        <Tile>
                            <KChat size={16} />
                        </Tile>
                    }
                    title={tr.say.rowTitle}
                    sub={tr.say.rowSub}
                    onClick={() => setOpen('say')}
                />
                {elsewhere && <WhereNowRow ability="voice" onCloud={() => setOpen('cloud')} />}
            </Section>
            {problem && <Note tone="danger">{problem}</Note>}
            {open === 'voices' &&
                (VIA ? (
                    <VoicesWindow own onClose={() => setOpen(null)} />
                ) : (
                    <VoicesWindow onClose={() => setOpen(null)} quick={view ? { view, onChanged: variants.reread } : undefined} />
                ))}
            {open === 'own' &&
                (VIA ? (
                    <OwnVoiceWindow own onClose={() => setOpen(null)} />
                ) : (
                    <OwnVoiceWindow onClose={() => setOpen(null)} />
                ))}
            {open === 'say' && <SaySheet health={panel.health} debug={panel.debug} onClose={() => setOpen(null)} />}
            {open === 'cloud' && (
                <CloudSpeechWindow
                    part="voice"
                    problem={cloudProblem}
                    onClose={() => setOpen(null)}
                    // As for hearing: the key saved, the note goes and the voice goes to the cloud as asked.
                    onChanged={() => {
                        if (!cloudProblem) return variants.reread();
                        setCloudProblem(null);
                        void pickSide('cloud');
                    }}
                />
            )}
        </>
    );
}

/**
 * «Микрофон и клавиша» and «Слух» (board `SetVoice`): the microphone and the talk key where this window can listen,
 * then hearing. `anchor` — `#/settings/voice/hearing` scrolls to it.
 */
export function HearingParts({ anchor }: { anchor?: preact.Ref<HTMLDivElement> }) {
    return (
        <>
            <MicKeySection />
            <HearingSection anchor={anchor} />
        </>
    );
}

/** The former shell's page «Слух» (a Turbo's own panel, a speaker's window): the same parts. */
export function HearingPage() {
    return <HearingParts />;
}

/** The former shell's page «Голос» and the former tab «Голос» of «Персонаж»: the same parts, the waiting voice on top. */
export function VoicePage() {
    return <VoiceParts />;
}
