// What hears and what speaks in the first steps (docs/plans/onboarding-simple.md): the short lists of «Слух» and
// «Голос», opened from «Расширенные настройки», and why a model was picked. Hearing and voice are picked by the hub
// itself; a person who wants another one takes it here. The calls are the panel's own: /api/v1/speech/variants,
// /api/v1/speech/cloud.

import { useEffect, useState } from 'preact/hooks';

import {
    type AsrCard,
    type CloudPart,
    type CloudServiceView,
    type CloudSpeechView,
    type ModelsView,
    type TtsCard,
    type VariantsView,
    api,
    problemOf,
    talkSpeech,
} from '../../api';
import { useAudio } from '../../audio';
import { formatList, tr } from '../../i18n';
import { KCheck, KDownload, KPause, KPlay } from '../../kit/icons';
import { Button, Input, Progress } from '../../kit/parts';
import { connectService, serviceByKey, servicesOf, voiceTitle } from '../cloud-services';
import { phraseBy, useCloudVoices, whereItGoes } from '../cloud-speech';
import { useVariants } from '../variants';
import { cloudVoicesShown, duowaveVoicesShown } from './cloud-voices';
import '../../ui/onb-mind.css';

type Variants = ReturnType<typeof useVariants>;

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

/**
 * The key pasted here goes to the service it belongs to, and the service answers it at once: one that refuses takes no
 * part. What was wrong, in words; null, it is connected.
 */
async function connectBy(view: CloudSpeechView, part: CloudPart, raw: string): Promise<string | null> {
    const service = serviceByKey(servicesOf(view, part), raw);
    return service ? connectService(api, view, part, service, raw) : tr.onbBrain.step.keyUnknown;
}

/** Whose keys fit here, for the line above the field: the first few, by their names. */
const known = (services: CloudServiceView[]): string => formatList(services.slice(0, 3).map((service) => service.title), 'disjunction');

/** The short list of «Сменить» at «Слух»: three models of the language and hearing through the internet. */
export function HearingList({ view, variants, onDone }: { view: VariantsView; variants: Variants; onDone: () => void }) {
    const s = tr.onbBrain.step;
    const tv = tr.variants;
    const [busy, setBusy] = useState<string | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const [keyOpen, setKeyOpen] = useState(false);
    const [key, setKey] = useState('');
    const speech = useCloudSpeech();
    const services = speech ? servicesOf(speech, 'hearing') : [];
    const typed = serviceByKey(services, key);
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
            if (keyOpen && speech) {
                const refused = await connectBy(speech, 'hearing', key);
                if (refused) return setProblem(refused);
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
                                {row.first ? `${tv.first} · ` : row.better ? `${tv.better} · ` : ''}
                                {row.installed ? tv.downloaded(row.sizeMb) : tv.toDownload(row.sizeMb)}
                            </span>
                        </span>
                        {busy === row.id ? <span class="k-spinner" aria-hidden="true" /> : on && <KCheck size={16} />}
                    </button>
                );
            })}
            <div class="onb-opt is-static">
                <span class="onb-opt-t">
                    <b>{s.hearCloud}</b>
                    {/* DuoWave by subscription hears at this tap, with no key: where the sound goes is said before it. */}
                    <span class="k-sub">{view.duowave?.hearing ? tr.setVoice.duowaveHears : s.keyOfService(known(services))}</span>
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
                    <Input type="password" autocomplete="off" aria-label={s.serviceKey} placeholder={s.serviceKey} value={key} onInput={(e) => setKey((e.target as HTMLInputElement).value)} />
                    <Button type="submit" size="sm" kind="dark" busy={busy === 'cloud'} disabled={!key.trim()}>
                        {s.connect}
                    </Button>
                </form>
            )}
            {/* The key tells whose it is: where the sound will go is said before the press. */}
            {keyOpen && !cloudNow && typed && <p class="k-sub onb-pop-note">{whereItGoes(typed, 'hearing')}</p>}
            {problem && (
                <p class="k-sub onb-problem" role="alert">
                    {problem}
                </p>
            )}
        </div>
    );
}

/** What the hub hears and speaks with through the internet; null while it is read, and where nobody may see it. */
function useCloudSpeech(): CloudSpeechView | null {
    const [cloud, setCloud] = useState<CloudSpeechView | null>(null);
    useEffect(() => {
        let alive = true;
        api.cloudSpeech()
            .then((fresh) => alive && setCloud(fresh))
            .catch(() => undefined);
        return () => {
            alive = false;
        };
    }, []);
    return cloud;
}

/** The short list of «Сменить» at «Голос»: the language's voices with ▶; more voices are in the settings. */
export function VoiceList({ view, variants, onDone }: { view: VariantsView; variants: Variants; onDone: () => void }) {
    const s = tr.onbBrain.step;
    const tv = tr.variants;
    const [busy, setBusy] = useState<string | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const cloud = useCloudSpeech();
    const [keyOpen, setKeyOpen] = useState(false);
    const [key, setKey] = useState('');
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
    // The internet's voices: of the service that speaks, else of the first one whose key is in the gateway (the brain's
    // key counts); else one line that asks for a key right here, as «Через интернет» at «Слух».
    const byDuowave = cloud?.voice.service === 'duowave';
    const services = cloud ? servicesOf(cloud, 'voice') : [];
    const speaks = services.find((service) => service.id === cloud?.voice.service);
    const keyed = cloud?.voice.service === 'custom' ? undefined : speaks?.keySet ? speaks : services.find((service) => service.keySet);
    const typed = serviceByKey(services, key);
    const { voices: named } = useCloudVoices(cloud, keyed, '', keyed?.keySet);
    const current = !here && keyed && keyed.id === speaks?.id ? cloud?.voice.voice || keyed.voice?.voice : undefined;
    // DuoWave's voices by subscription (docs/plans/cloud-subscription.md, stage 5): no key and no download.
    const given = cloud?.duowave?.voice.offered ? cloud.duowave : undefined;
    const duowaveNow = !here && byDuowave ? cloud?.voice.voice || given?.defaultVoice : undefined;
    const pickDuowave = async (voice: string) => {
        setBusy(`duowave:${voice}`);
        setProblem(null);
        try {
            await api.setCloudSpeech({ part: 'voice', service: 'duowave', voice });
            variants.set(await api.setVariant({ voice: 'cloud' }));
            onDone();
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(null);
        }
    };
    const throughCloud = async (mark: string, first: () => Promise<string | null>) => {
        setBusy(`cloud:${mark}`);
        setProblem(null);
        try {
            const refused = await first();
            if (refused) return setProblem(refused);
            variants.set(await api.setVariant({ voice: 'cloud' }));
            onDone();
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(null);
        }
    };
    const pickCloud = (service: CloudServiceView, voice: string) =>
        throughCloud(voice, async () => {
            await api.setCloudSpeech({ part: 'voice', service: service.id, voice });
            return null;
        });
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
    const subscribed = given && given.voices.length > 0 && (
        <>
            <p class="k-sub onb-pop-head">{s.voiceDuowaveHead}</p>
            {duowaveVoicesShown(given.voices, (view.language ?? '').split('-')[0], duowaveNow).map((voice) => {
                const on = voice.id === duowaveNow;
                return (
                    <div key={voice.id} class="onb-opt is-voice">
                        {voice.sampleUrl && <Play id={`onb-voice:duowave:${voice.id}`} label={voice.title} load={() => api.cloudVoiceSample(voice.id)} />}
                        <button type="button" class="onb-opt-pick" aria-pressed={on} disabled={!!busy} onClick={() => void pickDuowave(voice.id)}>
                            <span class="onb-opt-t">
                                <b>{voice.title}</b>
                            </span>
                            {busy === `duowave:${voice.id}` ? <span class="k-spinner" aria-hidden="true" /> : on && <KCheck size={16} />}
                        </button>
                    </div>
                );
            })}
            <p class="k-sub onb-pop-note">{tr.cloudSpeech.duowaveVoiceGoes}</p>
        </>
    );
    const online =
        keyed ? (
            <>
                <p class="k-sub onb-pop-head">{s.voiceCloudHead}</p>
                {cloudVoicesShown(named, current).map(({ id, title: name }) => {
                    const on = !here && id === current;
                    const title = voiceTitle(name);
                    return (
                        <div key={id} class="onb-opt is-voice">
                            <Play id={`onb-voice:cloud:${id}`} label={title} load={phraseBy(keyed.id, id)} />
                            <button type="button" class="onb-opt-pick" aria-pressed={on} disabled={!!busy} onClick={() => void pickCloud(keyed, id)}>
                                <span class="onb-opt-t">
                                    <b>{title}</b>
                                    <span class="k-sub">{s.voiceBy(keyed.title)}</span>
                                </span>
                                {busy === `cloud:${id}` ? <span class="k-spinner" aria-hidden="true" /> : on && <KCheck size={16} />}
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
                            <span class="k-sub">{s.keyOfService(known(services))}</span>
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
                                if (key.trim()) void throughCloud('key', () => connectBy(cloud, 'voice', key));
                            }}
                        >
                            <Input type="password" autocomplete="off" aria-label={s.serviceKey} placeholder={s.serviceKey} value={key} onInput={(e) => setKey((e.target as HTMLInputElement).value)} />
                            <Button type="submit" size="sm" kind="dark" busy={!!busy?.startsWith('cloud:')} disabled={!key.trim()}>
                                {s.connect}
                            </Button>
                        </form>
                    )}
                    {keyOpen && typed && <p class="k-sub onb-pop-note">{whereItGoes(typed, 'voice')}</p>}
                </>
            )
        );
    return (
        <div class="k-menu onb-pop is-up" role="dialog" aria-label={s.voiceList}>
            {here ? (
                <>
                    {local}
                    {subscribed}
                    {online}
                </>
            ) : (
                <>
                    {subscribed}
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
