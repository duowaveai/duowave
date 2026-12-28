// Hearing and voice through a cloud (gateway/src/speech/cloud_speech.rs, docs/plans/speaker-alone.md, stage 1): the
// home hears and speaks through OpenAI, Groq or an own address, without a computer's models and without Yandex. The
// OpenAI and Groq key is shared with «Мышление»: the one pasted there fits here. The key is kept in the gateway's
// vault. A change works from the next phrase, with no restart. Laid out with the kit (docs/plans/one-interface.md,
// stage 6): a part of a window, or the window «Слух в облаке» / «Голос в облаке» of «Голос и слух».

import { useEffect, useState } from 'preact/hooks';

import { CloudPart, CloudPartView, CloudService, CloudSpeechView, api, can, problemOf } from '../api';
import { tr } from '../i18n';
import { KGlobe } from '../kit/icons';
import { Button, Field, Input, Note, Select, State } from '../kit/parts';
import { Sheet, WinSection } from '../ui/sheet';
import { VoiceProviders } from './voice-providers';
import '../kit/areas/set-voice.css';

const KEY_PAGES: Partial<Record<CloudService, string>> = {
    openai: 'https://platform.openai.com/api-keys',
    groq: 'https://console.groq.com/keys',
};

const SERVICE_NAMES: Record<CloudService, string> = { openai: 'OpenAI', groq: 'Groq', custom: '', off: '' };

interface Draft {
    service: CloudService;
    model: string;
    voice: string;
    url: string;
    key: string;
}

const draftOf = (part: CloudPartView): Draft => ({
    service: part.service,
    model: part.model ?? '',
    voice: part.voice ?? '',
    url: part.url ?? '',
    key: '',
});

/** What the cloud part is called for people: «OpenAI», «Groq», «Свой адрес». */
export const cloudServiceName = (service: CloudService): string => tr.cloudSpeech[service];

/** One part, hearing or voice. `start`: the service its form begins with, chosen in the window before. `onChanged`: the gateway took the change (the voice's choice reads itself again). */
export function CloudSpeechCard({ part, start, onChanged }: { part: CloudPart; start?: CloudService; onChanged?: () => void }) {
    const t = tr.cloudSpeech;
    const [view, setView] = useState<CloudSpeechView | null>(null);
    const [draft, setDraft] = useState<Draft | null>(null);
    const [busy, setBusy] = useState<'save' | 'check' | null>(null);
    const [note, setNote] = useState<{ ok?: string; error?: string }>({});
    const manage = can('models.manage');

    const apply = (fresh: CloudSpeechView): void => {
        setView(fresh);
        setDraft(draftOf(fresh[part]));
    };
    const first = (fresh: CloudSpeechView): void => {
        apply(fresh);
        if (start && fresh[part].service !== start) setDraft({ service: start, model: '', voice: '', url: '', key: '' });
    };

    useEffect(() => {
        api.cloudSpeech()
            .then(first)
            .catch(() => setView(null));
    }, [part]);

    if (!view || !view.active || !draft) return null;
    const current = view[part];
    const hearing = part === 'hearing';
    const services: CloudService[] = hearing ? ['openai', 'groq', 'custom', 'off'] : ['openai', 'custom', 'off'];
    const set = (patch: Partial<Draft>): void => setDraft({ ...draft, ...patch });
    const sameService = draft.service === current.service && !current.fromEnv;
    const keyKnown = sameService && current.keySet;
    const shared = draft.service === 'openai' || draft.service === 'groq';
    const defaultModel =
        draft.service === 'groq'
            ? view.defaults.groqHearingModel
            : draft.service === 'openai'
              ? hearing
                  ? view.defaults.openaiHearingModel
                  : view.defaults.openaiVoiceModel
              : '';

    const save = async (): Promise<void> => {
        setBusy('save');
        setNote({});
        try {
            const fresh = await api.setCloudSpeech({
                part,
                service: draft.service,
                model: draft.model.trim() || undefined,
                voice: hearing ? undefined : draft.voice.trim() || undefined,
                url: draft.service === 'custom' ? draft.url.trim() : undefined,
                key: draft.key.trim() || undefined,
            });
            apply(fresh);
            setNote({ ok: t.saved });
            onChanged?.();
        } catch (error) {
            setNote({ error: problemOf(error) });
        } finally {
            setBusy(null);
        }
    };

    const check = async (): Promise<void> => {
        setBusy('check');
        setNote({});
        try {
            const answer = await api.checkCloudSpeech(part);
            setNote(answer.problem ? { error: answer.problem } : { ok: t.works });
        } catch (error) {
            setNote({ error: problemOf(error) });
        } finally {
            setBusy(null);
        }
    };

    const keyPage = KEY_PAGES[draft.service];
    const keyNote = [keyKnown && shared ? t.keyShared(SERVICE_NAMES[draft.service]) : keyKnown ? t.keyOwn : shared ? t.keySharedNote : '', t.keyKept]
        .filter(Boolean)
        .join(' ');

    return (
        <WinSection title={hearing ? t.hearingTitle : t.voiceTitle} aside={<State tone={current.ready ? 'ok' : 'off'}>{current.ready ? t.ready : t.notReady}</State>}>
            <p class="k-set-voice-note">{hearing ? t.hearingAbout : t.voiceAbout}</p>
            {current.fromEnv && <Note>{t.fromEnv}</Note>}
            {!manage ? (
                <p class="k-set-voice-note">{t.adminOnly}</p>
            ) : (
                <form
                    class="k-set-voice-form"
                    onSubmit={(event) => {
                        event.preventDefault();
                        void save();
                    }}
                >
                    <Field label={t.service}>
                        {(id) => (
                            <Select id={id} value={draft.service} onChange={(event) => set({ service: (event.target as HTMLSelectElement).value as CloudService, model: '', key: '' })}>
                                {services.map((service) => (
                                    <option key={service} value={service}>
                                        {cloudServiceName(service)}
                                    </option>
                                ))}
                            </Select>
                        )}
                    </Field>
                    {draft.service === 'custom' && (
                        <Field label={t.url}>
                            {(id) => <Input id={id} type="url" placeholder={t.urlHint} value={draft.url} onInput={(event) => set({ url: (event.target as HTMLInputElement).value })} />}
                        </Field>
                    )}
                    {draft.service !== 'off' && (
                        <Field label={t.model}>
                            {(id) => <Input id={id} type="text" placeholder={defaultModel} value={draft.model} onInput={(event) => set({ model: (event.target as HTMLInputElement).value })} />}
                        </Field>
                    )}
                    {!hearing && draft.service !== 'off' && (
                        <Field label={t.voice}>
                            {(id) =>
                                draft.service === 'openai' ? (
                                    <Select id={id} value={draft.voice || view.defaults.openaiVoice} onChange={(event) => set({ voice: (event.target as HTMLSelectElement).value })}>
                                        {view.defaults.openaiVoices.map((voice) => (
                                            <option key={voice} value={voice}>
                                                {voice}
                                            </option>
                                        ))}
                                    </Select>
                                ) : (
                                    <Input id={id} type="text" value={draft.voice} onInput={(event) => set({ voice: (event.target as HTMLInputElement).value })} />
                                )
                            }
                        </Field>
                    )}
                    {draft.service !== 'off' && (
                        <Field
                            label={t.keyOf(SERVICE_NAMES[draft.service] || t.custom)}
                            note={
                                <>
                                    {keyNote}
                                    {keyPage && (
                                        <>
                                            {' '}
                                            <a class="k-link" href={keyPage} target="_blank" rel="noopener noreferrer">
                                                {t.whereKey}
                                            </a>
                                        </>
                                    )}
                                </>
                            }
                        >
                            {(id) => (
                                <Input
                                    id={id}
                                    type="password"
                                    autocomplete="off"
                                    placeholder={keyKnown ? t.newKey : draft.service === 'custom' ? t.keyOptional : t.keyOf(SERVICE_NAMES[draft.service])}
                                    value={draft.key}
                                    onInput={(event) => set({ key: (event.target as HTMLInputElement).value })}
                                />
                            )}
                        </Field>
                    )}
                    <div class="k-chips">
                        <Button kind="dark" type="submit" busy={busy === 'save'} disabled={!!busy}>
                            {t.save}
                        </Button>
                        {current.ready && (
                            <Button busy={busy === 'check'} disabled={!!busy} onClick={() => void check()}>
                                {t.check}
                            </Button>
                        )}
                    </div>
                    {note.ok && (
                        <p class="k-set-voice-note is-ok" role="status">
                            {note.ok}
                        </p>
                    )}
                    {note.error && (
                        <p class="k-set-voice-note is-error" role="alert">
                            {note.error}
                        </p>
                    )}
                </form>
            )}
        </WinSection>
    );
}

/**
 * The window «Слух в облаке» or «Голос в облаке»: the cloud part's service, model, voice and key. `problem` — why the
 * page opened it (the side «В облаке» was refused: no key yet).
 */
export function CloudSpeechWindow({ part, start, problem, onClose, onChanged }: { part: CloudPart; start?: CloudService; problem?: string | null; onClose: () => void; onChanged?: () => void }) {
    const t = tr.cloudSpeech;
    return (
        <Sheet title={part === 'hearing' ? t.hearingWindow : t.voiceWindow} icon={<KGlobe size={20} />} onClose={onClose}>
            {problem && <Note tone="warn">{problem}</Note>}
            <CloudSpeechCard part={part} start={start} onChanged={onChanged} />
            {/* The cloud voices of the apps (ElevenLabs) stand with the home's cloud voice: one place for the cloud's
                voices (the owner, 01.12). The home's answers take OpenAI, Groq or an own address; ElevenLabs serves the
                apps for now. */}
            {part === 'voice' && <VoiceProviders />}
        </Sheet>
    );
}
