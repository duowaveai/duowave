// Onboarding step 3, «Как ДиВи слышит, думает и говорит» (docs/plans/simpler-hub.md, decision 35). Three sets on
// top: «Как советуем» (hearing and voice here, thinking by a model in the internet: «Кто думает», onb/brain.tsx),
// «Всё через интернет» (one key; the card says what the key covers, the rest stays here) and «Всё на этом
// компьютере» (Ollama or LM Studio, found here or at an address in the home; DuoWave never installs them). Under the
// sets, three lines say where hearing, thinking and voice run; «Сменить» opens a short list, not the settings.
// The calls are the existing ones: /api/v1/speech/variants, /api/v1/speech/cloud, /api/v1/brain (screens/brain-connect.ts).
// On a speaker the step is «Кто думает» only: the speaker hears and speaks by itself.

import { useEffect, useRef, useState } from 'preact/hooks';

import {
    type AsrCard,
    type CloudPart,
    type CloudService,
    type CloudSpeechView,
    type MachineView,
    type ModelsView,
    type PartNow,
    type TtsCard,
    type VariantChange,
    type VariantsView,
    api,
    problemOf,
    talkSpeech,
} from '../../api';
import { useAudio } from '../../audio';
import { tr } from '../../i18n';
import { KCheck, KDownload, KExternal, KPause, KPlay } from '../../kit/icons';
import { Button, Field, Input, Note, Progress } from '../../kit/parts';
import { type BrainConnect, useBrainConnect } from '../brain-connect';
import { WeakComputerNote } from '../set/model';
import { useVariants } from '../variants';
import { Said, Thinks, WhoThinks } from './brain';
import { cloudVoicesShown, voiceTitle } from './cloud-voices';
import { useOnboarding, useStepNav } from './nav';
import { notePick } from './record';
import type { Branch } from './steps';
import '../../ui/onb-mind.css';

/** Why this hearing model, by its name; unknown — no reason. */
export function hearingWhy(model: string): keyof typeof tr.onbHub.mind.why | null {
    const name = model.toLowerCase();
    if (name.includes('parakeet')) return 'parakeet';
    if (name.includes('gigaam')) return 'gigaam';
    if (name.includes('whisper') && /(small|base|tiny)/.test(name)) return 'whisperSmall';
    if (name.includes('whisper')) return 'whisperTurbo';
    return null;
}

/** Why this voice: a voice of the language (Piper, Pokka), or Alba where the language has none. */
export function voiceWhy(card: Pick<TtsCard, 'engine' | 'id' | 'title'>, lang: string): keyof typeof tr.onbHub.mind.why | null {
    if (card.engine === 'pokka') return 'piper';
    if (card.engine !== 'piper') return null;
    if (/alba/i.test(`${card.id} ${card.title}`) && lang !== 'en') return 'alba';
    return 'piper';
}

/** The hearing and voice now, with their reasons; null — not known (no right, an older gateway). */
export function adviceOf(view: ModelsView, lang: string): { hearing?: { card: AsrCard; why: string | null; percent: number | null }; voice?: { card: TtsCard; why: string | null } } {
    const local = view.localAsr;
    const model = local?.model ?? view.asrLoaded;
    const asr = model ? view.asr.find((card) => card.model === model || card.id === model) : view.asr.find((card) => card.active);
    const percent = local?.phase === 'downloading' && local.total > 0 ? Math.round((local.bytes / local.total) * 100) : null;
    const tts = view.tts.find((card) => card.id === view.ttsActive.voiceId || card.voice === view.ttsActive.voiceId) ?? view.tts.find((card) => card.id === view.ttsActive.modelId);
    const why = tr.onbHub.mind.why;
    const hearingKey = asr ? hearingWhy(asr.model) : null;
    const voiceKey = tts ? voiceWhy(tts, lang) : null;
    return {
        hearing: asr ? { card: asr, why: hearingKey ? why[hearingKey] : null, percent } : undefined,
        voice: tts ? { card: tts, why: voiceKey ? why[voiceKey] : null } : undefined,
    };
}

type SetId = 'advised' | 'cloud' | 'local';
const SETS: SetId[] = ['advised', 'cloud', 'local'];
type Variants = ReturnType<typeof useVariants>;

/** Where to get Ollama: its own page, in a new tab. */
const INSTALL_URL = 'https://ollama.com/download';
/** Where an OpenAI key is made. */
const OPENAI_KEYS = 'https://platform.openai.com/api-keys';

/** What a key of this service covers besides thinking (decision 35): OpenAI hears and speaks, Groq hears. */
function coverOf(service: string | undefined): { hearing: boolean; voice: boolean } {
    return { hearing: service === 'openai' || service === 'groq', voice: service === 'openai' };
}

/** The parts a set covers, as words: «мышление, слух и голос». */
function partsWords(hearing: boolean, voice: boolean): string {
    const w = tr.onbBrain.step.words;
    const list = [w.thinking, hearing && w.hearing, voice && w.voice].filter(Boolean) as string[];
    return list.length === 1 ? list[0] : `${list.slice(0, -1).join(', ')} ${w.and} ${list[list.length - 1]}`;
}

/** An address as a person types it («192.168.1.20:11434») made whole: the scheme, and /v1 when no path is given. */
function wholeAddress(raw: string): string {
    let url = raw.trim().replace(/\/+$/, '');
    if (!/^https?:\/\//i.test(url)) url = `http://${url}`;
    try {
        const parsed = new URL(url);
        if (parsed.pathname === '/' || parsed.pathname === '') return `${parsed.origin}/v1`;
    } catch {
        // Not an address: the gateway says so.
    }
    return url;
}

function hostOf(url: string): string {
    try {
        return new URL(url).host || url;
    } catch {
        return url;
    }
}

/** A cloud part set to a service for a test, and put back as it was when the test fails. */
async function tryCloudPart(part: CloudPart, url: string, key: string): Promise<boolean> {
    const before = await api.cloudSpeech().catch(() => null);
    try {
        await api.setCloudSpeech({ part, service: 'custom', url, key: key || undefined });
        const answer = await api.checkCloudSpeech(part);
        if (!answer.problem) return true;
    } catch {
        // Falls through to putting it back.
    }
    if (before) {
        const was = before[part];
        await api.setCloudSpeech({ part, service: was.service, model: was.model, voice: was.voice, url: was.url }).catch(() => undefined);
    }
    return false;
}

/** «Всё через интернет»: one field «Вставьте ключ», what the key covers, and «Свой адрес». */
function CloudSet({ brain, variants }: { brain: BrainConnect; variants: Variants }) {
    const t = tr.onbBrain;
    const s = t.step;
    const view = variants.view;
    const [own, setOwn] = useState(false);
    const [url, setUrl] = useState('');
    const [model, setModel] = useState('');
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const [done, setDone] = useState<string | null>(null);
    const service = brain.keyPreset?.id;
    const custom = own || brain.keyUnknown;
    const cover = coverOf(service);

    // Everything already runs through the internet: the card says so, «Другой ключ» opens the field again.
    const allCloud = !!view && view.hearing.side === 'cloud' && view.voice.side === 'cloud' && view.thinking.side === 'cloud';
    const said = done ?? (allCloud && !busy ? s.cloudAll : null);
    if (said)
        return (
            <Said
                mark="ok"
                title={said}
                end={
                    <Button size="sm" kind="ghost" onClick={() => setDone('')}>
                        {s.otherKey}
                    </Button>
                }
            />
        );

    const check = async () => {
        const key = brain.key.trim();
        if (!key) return;
        setBusy(true);
        setProblem(null);
        try {
            if (!custom && brain.keyPreset) {
                const id = brain.keyPreset.id;
                const title = brain.keyPreset.title;
                await brain.saveKey();
                const fresh = await api.brain();
                const answers = fresh.providers.find((row) => row.preset === id && row.id === fresh.choice.fast?.provider);
                if (!answers) return; // The hook's own line says why.
                if (cover.hearing) await api.setCloudSpeech({ part: 'hearing', service: id as CloudService, key });
                if (cover.voice) await api.setCloudSpeech({ part: 'voice', service: 'openai', key });
                const change: VariantChange = cover.hearing && cover.voice ? { variant: 'cloud' } : { hearing: cover.hearing ? 'cloud' : 'here', voice: 'here' };
                variants.set(await api.setVariant(change));
                setDone(s.keyFits(title, partsWords(cover.hearing, cover.voice)));
                return;
            }
            // «Свой адрес»: thinking first; hearing and voice only when a test request shows the service has them.
            const base = wholeAddress(url);
            const host = hostOf(base);
            const provider = await api.addProvider({ preset: 'custom-openai', key, baseUrl: base, title: host });
            const checked = await api.checkProvider(provider.id, model.trim() || undefined);
            if (!checked.ok) {
                await api.removeProvider(provider.id).catch(() => undefined);
                setProblem(checked.problem ?? tr.brain.notWorking);
                return;
            }
            await api.chooseBrain({ fast: { provider: provider.id, model: checked.model ?? model.trim() } });
            await brain.load();
            const hearing = await tryCloudPart('hearing', base, key);
            const voice = await tryCloudPart('voice', base, key);
            variants.set(await api.setVariant({ hearing: hearing ? 'cloud' : 'here', voice: voice ? 'cloud' : 'here' }));
            brain.setKey('');
            setDone(s.keyFits(host, partsWords(hearing, voice)));
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(false);
        }
    };

    const checking = busy || brain.checking?.path === 'key';
    const hookProblem = brain.problem?.path === 'key' ? brain.problem.text : null;
    const note = custom
        ? s.ownNote
        : service
          ? cover.voice
              ? s.coversAll(brain.keyPreset!.title)
              : cover.hearing
                ? s.coversHearing(brain.keyPreset!.title)
                : s.coversThinking(brain.keyPreset!.title)
          : s.keyNote;
    return (
        <form
            class="onb-key"
            onSubmit={(e) => {
                e.preventDefault();
                if (!checking) void check();
            }}
        >
            <div class="onb-inline-form">
                <Field
                    label={s.keyField}
                    note={
                        <>
                            {note}{' '}
                            {!custom && !service && (
                                <a class="k-link" href={OPENAI_KEYS} target="_blank" rel="noopener noreferrer">
                                    {s.whereKey}
                                </a>
                            )}
                        </>
                    }
                >
                    {(id) => (
                        <Input id={id} type="password" autocomplete="off" placeholder={s.keyPlaceholder} value={brain.key} onInput={(e) => brain.setKey((e.target as HTMLInputElement).value)} />
                    )}
                </Field>
                <Button type="submit" kind="dark" busy={checking} disabled={!brain.view || !brain.key.trim() || (custom && !url.trim()) || (!custom && !brain.keyReady)}>
                    {t.keyCheck}
                </Button>
            </div>
            {custom ? (
                <div class="onb-key-more">
                    <Field label={t.keyUrlLabel}>
                        {(id) => <Input id={id} type="url" inputMode="url" autocomplete="off" placeholder={t.keyUrlPlaceholder} value={url} onInput={(e) => setUrl((e.target as HTMLInputElement).value)} />}
                    </Field>
                    <Field label={t.keyModelLabel}>
                        {(id) => <Input id={id} autocomplete="off" placeholder={s.modelPlaceholder} value={model} onInput={(e) => setModel((e.target as HTMLInputElement).value)} />}
                    </Field>
                </div>
            ) : (
                brain.keyFields.length > 0 && (
                    <div class="onb-key-more">
                        {brain.keyFields.map((field) => (
                            <Field key={field.id} label={field.title}>
                                {(id) => (
                                    <Input
                                        id={id}
                                        autocomplete="off"
                                        placeholder={field.placeholder}
                                        value={brain.fields[field.id] ?? ''}
                                        onInput={(e) => brain.setFields((all) => ({ ...all, [field.id]: (e.target as HTMLInputElement).value }))}
                                    />
                                )}
                            </Field>
                        ))}
                    </div>
                )
            )}
            {!brain.keyUnknown && (
                <button type="button" class="k-link k-link-button k-sub" aria-expanded={own} onClick={() => setOwn(!own)}>
                    {own ? s.ownBack : s.own}
                </button>
            )}
            {(problem ?? hookProblem) && (
                <p class="k-sub onb-problem" role="alert">
                    {problem ?? hookProblem}
                </p>
            )}
        </form>
    );
}

/** «Всё на этом компьютере»: the model found here, or «Не нашли» with «Как поставить» and an address in the home. */
function LocalSet({ brain, variants, problem }: { brain: BrainConnect; variants: Variants; problem: string | null }) {
    const s = tr.onbBrain.step;
    const view = variants.view;
    const [open, setOpen] = useState(false);
    const [address, setAddress] = useState('');
    const [busy, setBusy] = useState(false);
    const [said, setSaid] = useState<string | null>(null);
    const working = brain.workingOn('local');
    const found = view?.localBrains ?? [];
    /** A model of the home that is set up but does not answer yet: it answers, and hearing and voice stay here. */
    const answerHere = async () => {
        if (!working) return;
        setSaid(null);
        try {
            await api.chooseBrain({ fast: { provider: working.id, model: working.check?.model ?? working.models[0] } });
            await brain.load();
            variants.set(await api.setVariant({ variant: 'local' }));
        } catch (error) {
            setSaid(problemOf(error));
        }
    };
    const connect = async () => {
        setBusy(true);
        setSaid(null);
        try {
            const base = wholeAddress(address);
            const preset = /:1234(\/|$)/.test(base) ? 'lmstudio' : 'ollama';
            const provider = await api.addProvider({ preset, baseUrl: base });
            const models = await api
                .providerModels(provider.id)
                .then((listed) => listed.models)
                .catch(() => [] as string[]);
            if (!models.length) {
                await api.removeProvider(provider.id).catch(() => undefined);
                setSaid(s.elsewhereNone);
                return;
            }
            await api.chooseBrain({ fast: { provider: provider.id, model: models[0] } });
            await brain.load();
            variants.set(await api.setVariant({ variant: 'local' }).catch(() => api.variants()));
            setAddress('');
            setOpen(false);
        } catch (error) {
            setSaid(problemOf(error));
        } finally {
            setBusy(false);
        }
    };
    return (
        <div class="onb-local">
            {working && view?.thinking.side === 'here' ? (
                <Thinks brain={brain} provider={working} />
            ) : working ? (
                <Said
                    mark="ok"
                    title={s.localFound(working.title)}
                    note={working.check?.model ?? working.models[0]}
                    end={
                        <Button size="sm" kind="dark" onClick={() => void answerHere()}>
                            {s.useIt}
                        </Button>
                    }
                />
            ) : found.length > 0 ? (
                <Said mark="ok" title={s.localFound(found[0].title)} note={found[0].models[0] ?? found[0].baseUrl} />
            ) : (
                <Said
                    mark="warn"
                    title={s.localNone}
                    note={s.localNoneNote}
                    end={
                        <Button size="sm" href={INSTALL_URL} target="_blank" icon={<KExternal size={14} />}>
                            {s.howInstall}
                        </Button>
                    }
                />
            )}
            {problem && (
                <p class="k-sub onb-problem" role="alert">
                    {problem}
                </p>
            )}
            {!working && found.length === 0 &&
                (open ? (
                    <form
                        class="onb-inline-form"
                        onSubmit={(e) => {
                            e.preventDefault();
                            if (address.trim() && !busy) void connect();
                        }}
                    >
                        <Field label={s.elsewhereLabel} note={s.elsewhereNote}>
                            {(id) => (
                                <Input id={id} type="url" inputMode="url" autocomplete="off" placeholder={s.elsewherePlaceholder} value={address} onInput={(e) => setAddress((e.target as HTMLInputElement).value)} />
                            )}
                        </Field>
                        <Button type="submit" kind="dark" busy={busy} disabled={!address.trim()}>
                            {s.connect}
                        </Button>
                    </form>
                ) : (
                    <button type="button" class="k-link k-link-button k-sub" onClick={() => setOpen(true)}>
                        {s.elsewhere}
                    </button>
                ))}
            {said && (
                <p class="k-sub onb-problem" role="alert">
                    {said}
                </p>
            )}
        </div>
    );
}

/** ▶ for a voice: one sound at a time in the whole panel. */
function Play({ id, label, load }: { id: string; label: string; load: () => Promise<Blob> }) {
    const audio = useAudio();
    const playing = audio.playing === id;
    return (
        <button
            type="button"
            class="onb-play"
            aria-pressed={playing}
            aria-label={playing ? tr.voiceLab.stop : tr.voiceLab.listenTo(label)}
            onClick={() => void audio.toggle(id, load).catch(() => undefined)}
        >
            {playing ? <KPause size={12} /> : <KPlay size={12} />}
        </button>
    );
}

/** A phrase in a voice of this computer, or in the voice that answers now. */
const phraseIn = (voice?: { modelId: string; voiceId?: string }) => () => talkSpeech(tr.setVoice.samplePhrase, undefined, voice);

/** The short list of «Сменить» at «Слух»: three models of the language and hearing through the internet. */
function HearingList({ view, variants, onDone }: { view: VariantsView; variants: Variants; onDone: () => void }) {
    const s = tr.onbBrain.step;
    const tv = tr.variants;
    const [busy, setBusy] = useState<string | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const [keyOpen, setKeyOpen] = useState(false);
    const [key, setKey] = useState('');
    const cloudNow = view.hearing.side === 'cloud' && !view.bridge.on;
    const pick = async (id: string) => {
        setBusy(id);
        setProblem(null);
        try {
            if (cloudNow) variants.set(await api.setVariant({ hearing: 'here' }));
            await api.activateAsr(id);
            variants.reread();
            onDone();
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(null);
        }
    };
    const cloud = async () => {
        setBusy('cloud');
        setProblem(null);
        try {
            if (keyOpen) {
                const raw = key.trim();
                const service: CloudService | null = /^gsk_/.test(raw) ? 'groq' : /^sk-/.test(raw) ? 'openai' : null;
                if (!service) {
                    setProblem(s.hearKeyUnknown);
                    return;
                }
                await api.setCloudSpeech({ part: 'hearing', service, key: raw });
            }
            variants.set(await api.setVariant({ hearing: 'cloud' }));
            onDone();
        } catch (error) {
            // No key yet: its field opens right here.
            if (!keyOpen) setKeyOpen(true);
            else setProblem(problemOf(error));
        } finally {
            setBusy(null);
        }
    };
    return (
        <div class="k-menu onb-pop" role="dialog" aria-label={s.hearingList}>
            {view.hearings.slice(0, 3).map((row) => {
                const on = row.serving && !cloudNow;
                return (
                    <button key={row.id} type="button" class="onb-opt" aria-pressed={on} disabled={!!busy} onClick={() => void pick(row.id)}>
                        <span class="onb-opt-t">
                            <b>{row.title}</b>
                            <span class="k-sub">
                                {row.better ? tv.better : tv.first} · {row.installed ? tv.downloaded(row.sizeMb) : tv.toDownload(row.sizeMb)}
                            </span>
                        </span>
                        {busy === row.id ? <span class="k-spinner" aria-hidden="true" /> : on && <KCheck size={16} />}
                    </button>
                );
            })}
            <div class="onb-opt is-static">
                <span class="onb-opt-t">
                    <b>{s.hearCloud}</b>
                    <span class="k-sub">{s.hearCloudSub}</span>
                </span>
                {cloudNow ? (
                    <KCheck size={16} />
                ) : (
                    !keyOpen && (
                        <Button size="sm" busy={busy === 'cloud'} disabled={!!busy} onClick={() => void cloud()}>
                            {tv.choose}
                        </Button>
                    )
                )}
            </div>
            {keyOpen && !cloudNow && (
                <form
                    class="onb-pop-key"
                    onSubmit={(e) => {
                        e.preventDefault();
                        if (key.trim()) void cloud();
                    }}
                >
                    <Input type="password" autocomplete="off" aria-label={s.hearKey} placeholder={s.hearKey} value={key} onInput={(e) => setKey((e.target as HTMLInputElement).value)} />
                    <Button type="submit" size="sm" kind="dark" busy={busy === 'cloud'} disabled={!key.trim()}>
                        {s.connect}
                    </Button>
                </form>
            )}
            {problem && (
                <p class="k-sub onb-problem" role="alert">
                    {problem}
                </p>
            )}
        </div>
    );
}

/** The short list of «Сменить» at «Голос»: the language's voices with ▶; more voices are in the settings. */
function VoiceList({ view, variants, onDone }: { view: VariantsView; variants: Variants; onDone: () => void }) {
    const s = tr.onbBrain.step;
    const tv = tr.variants;
    const [busy, setBusy] = useState<string | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const [cloud, setCloud] = useState<CloudSpeechView | null>(null);
    const [keyOpen, setKeyOpen] = useState(false);
    const [key, setKey] = useState('');
    useEffect(() => {
        let alive = true;
        api.cloudSpeech()
            .then((fresh) => alive && setCloud(fresh))
            .catch(() => undefined);
        return () => {
            alive = false;
        };
    }, []);
    const here = view.voice.side !== 'cloud';
    const pick = async (modelId: string, voiceId: string) => {
        setBusy(voiceId);
        setProblem(null);
        try {
            if (!here) variants.set(await api.setVariant({ voice: 'here' }));
            await api.activateTts(modelId, voiceId, false, true);
            variants.reread();
            onDone();
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(null);
        }
    };
    // The internet's voices: OpenAI's, when its key is in the gateway (the brain's key counts); else one line that
    // asks for the key right here, as «Через интернет» at «Слух».
    const keyThere = !!cloud && cloud.voice.service !== 'custom' && (cloud.voice.keySet || (cloud.hearing.service === 'openai' && cloud.hearing.keySet));
    const current = !here ? cloud?.voice.voice || cloud?.defaults.openaiVoice : undefined;
    const names = cloud ? cloudVoicesShown(cloud.defaults.openaiVoices, current) : [];
    const pickCloud = async (voice: string, given?: string) => {
        setBusy(`cloud:${voice}`);
        setProblem(null);
        try {
            await api.setCloudSpeech({ part: 'voice', service: 'openai', voice, ...(given ? { key: given } : {}) });
            variants.set(await api.setVariant({ voice: 'cloud' }));
            onDone();
        } catch (error) {
            // No key yet: its field opens right here.
            if (!given && !keyOpen) setKeyOpen(true);
            else setProblem(problemOf(error));
        } finally {
            setBusy(null);
        }
    };
    const withKey = () => {
        const raw = key.trim();
        if (!/^sk-/.test(raw)) {
            setProblem(s.voiceKeyUnknown);
            return;
        }
        void pickCloud(cloud?.defaults.openaiVoice ?? 'marin', raw);
    };
    const local = view.voices.slice(0, 4).map((chip) => {
        const on = chip.active && here;
        return (
            <div key={chip.modelId + chip.voiceId} class="onb-opt is-voice">
                {chip.installed ? <Play id={`onb-voice:${chip.modelId}:${chip.voiceId}`} label={chip.title} load={phraseIn({ modelId: chip.modelId, voiceId: chip.voiceId })} /> : (
                    // Not on this computer yet: a plain green arrow, no circle (owner, 19.12); a press picks it, and it downloads.
                    <button
                        type="button"
                        class="onb-play is-get"
                        aria-label={`${chip.title}, ${s.voiceDownload}`}
                        disabled={!!busy}
                        onClick={() => void pick(chip.modelId, chip.voiceId)}
                    >
                        <KDownload size={20} />
                    </button>
                )}
                <button type="button" class="onb-opt-pick" aria-pressed={on} disabled={!!busy} onClick={() => void pick(chip.modelId, chip.voiceId)}>
                    <span class="onb-opt-t">
                        <b>{chip.title}</b>
                        {!chip.installed && <span class="k-sub">{s.voiceDownload}</span>}
                    </span>
                    {busy === chip.voiceId ? <span class="k-spinner" aria-hidden="true" /> : on && <KCheck size={16} />}
                </button>
            </div>
        );
    });
    const online =
        keyThere ? (
            <>
                <p class="k-sub onb-pop-head">{s.voiceCloudHead}</p>
                {names.map((name) => {
                    const on = !here && name === current;
                    const title = voiceTitle(name);
                    return (
                        <div key={name} class="onb-opt is-voice">
                            <Play id={`onb-voice:cloud:${name}`} label={title} load={() => talkSpeech(tr.setVoice.samplePhrase, undefined, { cloud: name })} />
                            <button type="button" class="onb-opt-pick" aria-pressed={on} disabled={!!busy} onClick={() => void pickCloud(name)}>
                                <span class="onb-opt-t">
                                    <b>{title}</b>
                                    <span class="k-sub">{s.voiceCloudSub}</span>
                                </span>
                                {busy === `cloud:${name}` ? <span class="k-spinner" aria-hidden="true" /> : on && <KCheck size={16} />}
                            </button>
                        </div>
                    );
                })}
            </>
        ) : (
            cloud && (
                <>
                    <div class="onb-opt is-static">
                        <span class="onb-opt-t">
                            <b>{s.voiceCloud}</b>
                            <span class="k-sub">{s.voiceCloudKey}</span>
                        </span>
                        {!keyOpen && (
                            <Button size="sm" disabled={!!busy} onClick={() => setKeyOpen(true)}>
                                {tv.choose}
                            </Button>
                        )}
                    </div>
                    {keyOpen && (
                        <form
                            class="onb-pop-key"
                            onSubmit={(e) => {
                                e.preventDefault();
                                if (key.trim()) withKey();
                            }}
                        >
                            <Input type="password" autocomplete="off" aria-label={s.voiceKey} placeholder={s.voiceKey} value={key} onInput={(e) => setKey((e.target as HTMLInputElement).value)} />
                            <Button type="submit" size="sm" kind="dark" busy={!!busy?.startsWith('cloud:')} disabled={!key.trim()}>
                                {s.connect}
                            </Button>
                        </form>
                    )}
                </>
            )
        );
    return (
        <div class="k-menu onb-pop is-up" role="dialog" aria-label={s.voiceList}>
            {here ? (
                <>
                    {local}
                    {online}
                </>
            ) : (
                <>
                    {online}
                    {local}
                </>
            )}
            <p class="k-sub onb-pop-note">{s.voicesMore}</p>
            {problem && (
                <p class="k-sub onb-problem" role="alert">
                    {problem}
                </p>
            )}
        </div>
    );
}

/** The three lines under the sets: what hears, thinks and speaks, and where. */
function Parts({ view, variants, cloudSet }: { view: VariantsView; variants: Variants; cloudSet: boolean }) {
    const s = tr.onbBrain.step;
    const tv = tr.variants;
    const [pop, setPop] = useState<'hearing' | 'voice' | null>(null);
    const box = useRef<HTMLUListElement>(null);
    useEffect(() => {
        if (!pop) return undefined;
        const away = (event: PointerEvent) => {
            if (!box.current?.querySelector('.onb-pop')?.parentElement?.contains(event.target as Node)) setPop(null);
        };
        const esc = (event: KeyboardEvent) => event.key === 'Escape' && setPop(null);
        document.addEventListener('pointerdown', away);
        document.addEventListener('keydown', esc);
        return () => {
            document.removeEventListener('pointerdown', away);
            document.removeEventListener('keydown', esc);
        };
    }, [pop]);
    const line = (name: 'hearing' | 'thinking' | 'voice', part: PartNow) => {
        const none = part.side === 'none' || part.state === 'missing';
        const changeable = name !== 'thinking' && !cloudSet;
        return (
            <li key={name} class="onb-part">
                <b class="onb-part-name">{tv.parts[name]}</b>
                <span class="onb-part-v">
                    <span class="onb-part-title">{none ? (name === 'thinking' ? s.pickAbove : tv.side.none) : part.title}</span>
                    {name === 'voice' && part.state === 'ready' && <Play id="onb-voice:now" label={part.title} load={phraseIn()} />}
                    {part.state === 'preparing' && (
                        <span class="onb-part-prep">
                            <span class="k-sub">{part.progress != null ? tv.preparingPercent(part.progress) : tv.preparing}</span>
                            <Progress value={part.progress ?? undefined} busy={part.progress == null} label={tv.parts[name]} />
                        </span>
                    )}
                    {part.state === 'failed' && <span class="k-sub onb-problem">{part.problem ?? tv.failed}</span>}
                </span>
                <span class={`onb-side is-${part.side}`}>{tv.side[part.side]}</span>
                {changeable ? (
                    <Button size="sm" aria-expanded={pop === name} onClick={() => setPop(pop === name ? null : (name as 'hearing' | 'voice'))}>
                        {s.change}
                    </Button>
                ) : (
                    <span class="onb-part-gap" aria-hidden="true" />
                )}
                {pop === 'hearing' && name === 'hearing' && <HearingList view={view} variants={variants} onDone={() => setPop(null)} />}
                {pop === 'voice' && name === 'voice' && <VoiceList view={view} variants={variants} onDone={() => setPop(null)} />}
            </li>
        );
    };
    return (
        <ul class="onb-parts" ref={box} aria-label={tr.variants.title}>
            {line('hearing', view.hearing)}
            {line('thinking', view.thinking)}
            {line('voice', view.voice)}
        </ul>
    );
}

/** The set the gateway's variant stands for; «Свой» reads as «Как советуем» until the person picks. */
const setOf = (view: VariantsView | null): SetId => (view?.variant === 'cloud' ? 'cloud' : view?.variant === 'local' ? 'local' : 'advised');

export function MindStep({ branch, machine }: { branch: Branch; machine: MachineView | null }) {
    const t = tr.onbBrain;
    const s = t.step;
    const brain = useBrainConnect();
    const variants = useVariants(branch !== 'speaker');
    const { next } = useOnboarding();
    const [picked, setPicked] = useState<SetId | null>(null);
    const [busy, setBusy] = useState<SetId | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    useStepNav(brain.answering ? {} : { secondary: { label: t.later, onClick: next } }, [brain.answering]);

    const view = variants.view;
    // What was advised, for `setup.done`: the gateway's own pick, before the person changes it.
    useEffect(() => {
        const hearing = view?.hearings.find((row) => row.serving);
        const voice = view?.voices.find((chip) => chip.active);
        if (hearing) notePick({ what: 'hearing', advised: hearing.model });
        if (voice) notePick({ what: 'voice', advised: voice.modelId });
    }, [!!view]);

    const sets = branch !== 'speaker' && !variants.missing;
    const set = picked ?? setOf(view);
    const choose = async (id: SetId) => {
        setPicked(id);
        setProblem(null);
        if (!view) return;
        // The cloud set is applied by its key; the others at once when they can be.
        const can = id === 'advised' || (id === 'cloud' ? view.variants.find((row) => row.id === 'cloud')?.available : view.localBrains.length > 0 || view.thinking.side === 'here');
        if (!can || view.variant === id) return;
        setBusy(id);
        try {
            variants.set(await api.setVariant({ variant: id }));
            void brain.load();
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(null);
        }
    };
    const serverCloud = branch === 'server' && !(machine?.kind === 'computer' && machine.tier === 'strong');

    return (
        <div class="onb-mind">
            <header class="onb-mind-head">
                <h1 class="h2" id="onb-mind-h">
                    {s.title}
                </h1>
                {sets && <p class="k-sub">{s.lead}</p>}
            </header>
            {branch === 'computer' && <WeakComputerNote />}
            {serverCloud && <Note tone="warn">{tr.onbHub.mind.cloudOnServer}</Note>}
            {sets ? (
                <>
                    <div class="onb-sets" role="radiogroup" aria-labelledby="onb-mind-h">
                        {SETS.map((id) => (
                            <button
                                key={id}
                                type="button"
                                role="radio"
                                aria-checked={set === id ? 'true' : 'false'}
                                aria-busy={busy === id || undefined}
                                class="onb-set"
                                onClick={() => void choose(id)}
                            >
                                <span class="onb-set-radio" aria-hidden="true" />
                                <span class="onb-set-t">
                                    {s.sets[id]}
                                    {id === 'advised' && <span class="k-chip is-ok onb-who-tag">{s.advisedTag}</span>}
                                </span>
                                <span class="onb-set-s">{s.setsSub[id]}</span>
                            </button>
                        ))}
                    </div>
                    <div class="onb-set-body">
                        {set === 'advised' ? (
                            <>
                                <WhoThinks brain={brain} />
                                {problem && (
                                    <p class="k-sub onb-problem" role="alert">
                                        {problem}
                                    </p>
                                )}
                            </>
                        ) : set === 'cloud' ? (
                            <CloudSet brain={brain} variants={variants} />
                        ) : (
                            <>
                                <h2 class="k-sub onb-cap">{s.localCap}</h2>
                                <LocalSet brain={brain} variants={variants} problem={problem} />
                            </>
                        )}
                    </div>
                    {view && <Parts view={view} variants={variants} cloudSet={set === 'cloud' && view.hearing.side === 'cloud' && view.voice.side === 'cloud'} />}
                </>
            ) : (
                <>
                    <div class="onb-set-body">
                        <WhoThinks brain={brain} />
                    </div>
                    {branch === 'speaker' && <p class="k-sub">{tr.onbHub.mind.speakerHears}</p>}
                </>
            )}
            {!brain.answering && <p class="k-sub onb-mind-foot">{t.noModelNote}</p>}
        </div>
    );
}
