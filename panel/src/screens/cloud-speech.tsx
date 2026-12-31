// Hearing and voice through a cloud (gateway/src/speech/cloud_speech.rs, docs/plans/speaker-alone.md, stage 1): the
// home hears and speaks through a service on the internet or an own address, without a computer's models and without
// Yandex. The services come from the hub (docs/plans/audio-providers.md, stage 2): what each is called, whose key it
// takes, its models and voices. None is named here. A key that Thinking has too fits here at once. Keys are kept in the
// gateway's vault. A change works from the next phrase, with no restart. Laid out with the kit
// (docs/plans/one-interface.md, stage 6): a part of a window, or the window «Слух в облаке» / «Голос в облаке».
//
// DuoWave by subscription (docs/plans/cloud-subscription.md, stage 2) stands first among the services while the plan
// holds the part: no key, no address, no model to pick. Its voices come from the cloud hub, those of another plan
// are shown and lead to «Тарифы». Before the save the card says where the sound or the text will go. A part closed
// by its budget or its plan says why, with the way to the subscription.

import { useEffect, useState } from 'preact/hooks';

import { CloudAsk, CloudPartView, CloudService, CloudServiceView, CloudSpeechView, NamedVoice, api, can, ownApi, problemOf, talkSpeech } from '../api';
import { formatDate, tr } from '../i18n';
import { KGlobe } from '../kit/icons';
import { Button, Field, Input, Note, Select, State } from '../kit/parts';
import { usePanel } from '../shell/context';
import { inPhoneApp } from '../phone-app';
import { openAccountPage } from '../ui/account-page';
import { Sheet, WinSection } from '../ui/sheet';
import { olderVoices, servicesOf, voiceTitle } from './cloud-services';
import { ListenButton } from './voice-lab';
import { VoiceProviders } from './voice-providers';
import '../kit/areas/set-voice.css';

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

/** What serves the part, for people: a service's own name, «DuoWave», «Кастомный провайдер», «Выключено». */
function serviceName(services: CloudServiceView[], id: CloudService): string {
    const t = tr.cloudSpeech;
    if (id === 'duowave' || id === 'custom' || id === 'off') return t[id];
    return services.find((service) => service.id === id)?.title ?? id;
}

/** Where the sound or the text will go, and what else to know: said before the press that sends it. */
export function whereItGoes(service: CloudServiceView, part: CloudAsk): string {
    const s = tr.setPages.speech;
    const goes = { voice: s.leavesVoice, live: tr.cloudSpeech.liveLeaves, hearing: service.hearing?.live ? s.leavesWhileSaid : s.leavesHearing }[part];
    return [goes(service.title), service.note].filter(Boolean).join(' ');
}

/**
 * The gateway that keeps the setting: the home's hub. `own`: a second computer's own, past the pass to the hub. Its calls
 * go by its own gateway, so its live talk is its own, like its other settings of «Разговор».
 */
export const gatewayOf = (own = false): typeof api => (own ? ownApi : api);

/** The voices of a service to choose from. `reread` changes when a key was pasted: some services tell them only by it. */
export function useCloudVoices(view: CloudSpeechView | null, service: CloudServiceView | undefined, model: string, reread: unknown, live = false, own = false): { voices: NamedVoice[]; problem: string | null; loading: boolean } {
    const [state, setState] = useState<{ voices: NamedVoice[]; problem: string | null; loading: boolean }>({ voices: [], problem: null, loading: true });
    const speaks = live ? service?.live : service?.voice;
    const id = speaks && service?.id;
    // A model being typed is not asked about letter by letter: only one the service is known for.
    const known = speaks?.models.includes(model) ? model : '';
    useEffect(() => {
        if (!id || !view) return;
        if (!view.services) return setState({ voices: olderVoices(view), problem: null, loading: false });
        let alive = true;
        setState((was) => ({ ...was, loading: true }));
        gatewayOf(own)
            .cloudVoices(id, known || undefined, live)
            .then((answer) => alive && setState({ voices: answer.voices, problem: null, loading: false }))
            .catch((error) => alive && setState({ voices: [], problem: problemOf(error), loading: false }));
        return () => {
            alive = false;
        };
    }, [id, known, reread, live, own, !view]);
    return state;
}

/** A phrase in a voice of the service, whether it is the one that answers now or not. */
export const phraseBy = (service: CloudService, voice: string) => (): Promise<Blob> => talkSpeech(tr.setVoice.samplePhrase, undefined, { cloud: voice, service });

/** What a part's form says: its name and a line about it. */
const saysOf = (part: CloudAsk, own = false): { title: string; window: string; about: string } => {
    const t = tr.cloudSpeech;
    if (part === 'live') return { title: t.liveModel, window: t.liveWindow, about: own ? t.liveHow : t.homeLiveHow };
    return part === 'hearing' ? { title: t.hearingTitle, window: t.hearingWindow, about: t.hearingAbout } : { title: t.voiceTitle, window: t.voiceWindow, about: t.voiceAbout };
};

/**
 * One part: hearing, voice or the live talk. `start`: the service its form begins with, chosen in the window before.
 * `own`: a second computer's own live talk. `onChanged`: the gateway took the change (the voice's choice reads itself again).
 */
export function CloudSpeechCard({ part, start, own, onChanged }: { part: CloudAsk; start?: CloudService; own?: boolean; onChanged?: () => void }) {
    const t = tr.cloudSpeech;
    const panel = usePanel();
    const [view, setView] = useState<CloudSpeechView | null>(null);
    const [draft, setDraft] = useState<Draft | null>(null);
    const [busy, setBusy] = useState<'save' | 'check' | null>(null);
    const [note, setNote] = useState<{ ok?: string; error?: string }>({});
    const manage = can('models.manage');

    const apply = (fresh: CloudSpeechView): void => {
        const mine = fresh[part];
        setView(fresh);
        setDraft(mine ? draftOf(mine) : null);
    };
    const first = (fresh: CloudSpeechView): void => {
        apply(fresh);
        if (start && fresh[part]?.service !== start) setDraft({ service: start, model: '', voice: '', url: '', key: '' });
    };

    useEffect(() => {
        gatewayOf(own)
            .cloudSpeech()
            .then(first)
            .catch(() => setView(null));
    }, [part, own]);

    const offered = view ? servicesOf(view, part) : [];
    const service = offered.find((one) => one.id === draft?.service);
    const { voices: named, problem: voicesProblem, loading } = useCloudVoices(view, part === 'hearing' ? undefined : service, draft?.model ?? '', service?.keySet, part === 'live', own);

    const current = view?.[part];
    if (!view?.active || !current || !draft) return null;
    const hearing = part === 'hearing';
    // A live model is a service's own: no address of one's, and none by DuoWave's subscription.
    const others: CloudService[] = [...offered.map((one) => one.id), ...(part === 'live' ? [] : ['custom']), 'off'];
    // DuoWave first while the plan holds the part, and while it is the choice: a plan that lost it says why here.
    const duowave = view.duowave;
    const services: CloudService[] = (part !== 'live' && duowave?.[part].offered) || current.service === 'duowave' ? ['duowave', ...others] : others;
    // A service of a newer hub that this one does not know: it stays seen, so nobody thinks it is another one.
    if (!services.includes(current.service)) services.push(current.service);
    const byDuowave = draft.service === 'duowave';
    const voices = duowave?.voices ?? [];
    const defaultVoice = voices.find((voice) => voice.id === duowave?.defaultVoice);
    const heard = voices.find((voice) => voice.id === (draft.voice || duowave?.defaultVoice));
    const set = (patch: Partial<Draft>): void => setDraft({ ...draft, ...patch });
    const toAccount = (): void => panel.go('settings', 'thinking');
    // «Тарифы» of the cabinet, opened at the press. Where the browser keeps the page shut, the subscription's card.
    const toPlans = (): void => {
        openAccountPage('plans')
            .then((url) => url && toAccount())
            .catch(toAccount);
    };
    const sameService = draft.service === current.service && !current.fromEnv;
    const keyKnown = service ? service.keySet : sameService && current.keySet;
    const shared = !!service?.keyShared;
    const title = serviceName(offered, draft.service);
    const models = service?.[part]?.models ?? [];
    const stops = sameService && draft.model === (current.model ?? '') ? current.stops : undefined;

    const save = async (): Promise<void> => {
        setBusy('save');
        setNote({});
        try {
            const fresh = await gatewayOf(own).setCloudSpeech({
                part,
                service: draft.service,
                model: byDuowave ? undefined : draft.model.trim() || undefined,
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
            const answer = await gatewayOf(own).checkCloudSpeech(part);
            setNote(answer.problem ? { error: answer.problem } : { ok: t.works });
        } catch (error) {
            setNote({ error: problemOf(error) });
        } finally {
            setBusy(null);
        }
    };

    const keyNote = [keyKnown && shared ? t.keyShared(title) : keyKnown ? t.keyOwn : shared ? t.keySharedNote : '', t.keyKept].filter(Boolean).join(' ');
    const sayer = service?.[part]?.voice ?? '';
    const heardVoice = draft.voice || sayer;
    const nameOf = (id: string): string => voiceTitle(named.find((voice) => voice.id === id)?.title ?? (id === current.voice ? current.voiceTitle : undefined) ?? id);

    return (
        <WinSection title={saysOf(part).title} aside={<State tone={current.ready ? 'ok' : 'off'}>{current.ready ? t.ready : t.notReady}</State>}>
            <p class="k-set-voice-note">{saysOf(part, own).about}</p>
            {current.fromEnv && <Note>{t.fromEnv}</Note>}
            {current.problem && (
                <Note tone="warn">
                    {current.problem}{' '}
                    {current.service === 'duowave' && (
                        <button type="button" class="k-link" onClick={toAccount}>
                            {t.duowaveAccount}
                        </button>
                    )}
                </Note>
            )}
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
                            <Select id={id} value={draft.service} onChange={(event) => set({ service: (event.target as HTMLSelectElement).value as CloudService, model: '', voice: '', key: '' })}>
                                {services.map((id) => (
                                    <option key={id} value={id}>
                                        {serviceName(offered, id)}
                                    </option>
                                ))}
                            </Select>
                        )}
                    </Field>
                    {draft.service === 'custom' && (
                        <>
                            <p class="k-set-voice-note">{tr.setPages.speech.addressSub}</p>
                            <Field label={t.url}>
                                {(id) => <Input id={id} type="url" placeholder={t.urlHint} value={draft.url} onInput={(event) => set({ url: (event.target as HTMLInputElement).value })} />}
                            </Field>
                        </>
                    )}
                    {byDuowave && <p class="k-set-voice-note">{t.duowaveAbout}</p>}
                    {draft.service !== 'off' && !byDuowave && (
                        <Field label={t.model}>
                            {(id) => (
                                <>
                                    <Input
                                        id={id}
                                        type="text"
                                        list={models.length > 1 ? `${id}-models` : undefined}
                                        placeholder={models[0] ?? ''}
                                        value={draft.model}
                                        onInput={(event) => set({ model: (event.target as HTMLInputElement).value })}
                                    />
                                    {models.length > 1 && (
                                        <datalist id={`${id}-models`}>
                                            {models.map((model) => (
                                                <option key={model} value={model} />
                                            ))}
                                        </datalist>
                                    )}
                                </>
                            )}
                        </Field>
                    )}
                    {stops && (
                        <Note tone="warn">
                            {stops.over
                                ? t.modelStopped(title, stops.next)
                                : t.modelStops(title, formatDate(`${stops.on}T12:00:00`, { day: 'numeric', month: 'long', year: 'numeric' }), stops.next)}
                        </Note>
                    )}
                    {!hearing && byDuowave && (
                        <Field
                            label={t.voice}
                            note={
                                voices.some((voice) => !voice.included) &&
                                !inPhoneApp() && (
                                    <>
                                        {t.duowaveOtherPlan}{' '}
                                        <button type="button" class="k-link" onClick={toPlans}>
                                            {t.duowavePlans}
                                        </button>
                                    </>
                                )
                            }
                        >
                            {(id) => (
                                <div class="k-chips">
                                    <Select id={id} value={draft.voice} onChange={(event) => set({ voice: (event.target as HTMLSelectElement).value })}>
                                        <option value="">{t.duowaveVoiceDefault(defaultVoice?.title ?? '')}</option>
                                        {voices.map((voice) => (
                                            <option key={voice.id} value={voice.id} disabled={!voice.included}>
                                                {voice.included ? voice.title : t.duowaveVoiceOther(voice.title)}
                                            </option>
                                        ))}
                                    </Select>
                                    {heard?.sampleUrl && <ListenButton size="sm" id={`duowave:${heard.id}`} label={heard.title} load={() => api.cloudVoiceSample(heard.id)} />}
                                </div>
                            )}
                        </Field>
                    )}
                    {!hearing && draft.service === 'custom' && (
                        <Field label={t.voice}>{(id) => <Input id={id} type="text" value={draft.voice} onInput={(event) => set({ voice: (event.target as HTMLInputElement).value })} />}</Field>
                    )}
                    {!hearing && service && (
                        <Field label={t.voice} note={voicesProblem}>
                            {(id) => (
                                <div class="k-chips">
                                    <Select id={id} value={draft.voice} disabled={loading && !named.length} onChange={(event) => set({ voice: (event.target as HTMLSelectElement).value })}>
                                        <option value="">{t.duowaveVoiceDefault(sayer ? nameOf(sayer) : '')}</option>
                                        {/* The chosen one is seen while the list is not read, and when the service has it no more. */}
                                        {draft.voice && !named.some((voice) => voice.id === draft.voice) && <option value={draft.voice}>{nameOf(draft.voice)}</option>}
                                        {named.map((voice) => (
                                            <option key={voice.id} value={voice.id}>
                                                {voiceTitle(voice.title)}
                                            </option>
                                        ))}
                                    </Select>
                                    {/* A live model says no phrase to order: its voice is heard in a call. */}
                                    {part === 'voice' && service.keySet && heardVoice && <ListenButton size="sm" id={`cloud:${service.id}:${heardVoice}`} label={nameOf(heardVoice)} load={phraseBy(service.id, heardVoice)} />}
                                </div>
                            )}
                        </Field>
                    )}
                    {draft.service !== 'off' && !byDuowave && (
                        <Field
                            label={draft.service === 'custom' ? tr.agentConnect.key : t.keyOf(title)}
                            note={
                                <>
                                    {keyNote}
                                    {service && (
                                        <>
                                            {' '}
                                            <a class="k-link" href={service.keyPage} target="_blank" rel="noopener noreferrer">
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
                                    placeholder={keyKnown ? t.newKey : draft.service === 'custom' ? t.keyOptional : t.keyOf(title)}
                                    value={draft.key}
                                    onInput={(event) => set({ key: (event.target as HTMLInputElement).value })}
                                />
                            )}
                        </Field>
                    )}
                    {/* Before the click that sends sound or text out, the card says where it will go. */}
                    {byDuowave && <Note>{hearing ? t.duowaveHearingGoes : t.duowaveVoiceGoes}</Note>}
                    {service && !sameService && <Note>{whereItGoes(service, part)}</Note>}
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
 * The window «Слух в облаке», «Голос в облаке» or «Живой разговор»: the cloud part's service, model, voice and key.
 * `problem` — why the page opened it (the side «В облаке» was refused: no key yet).
 */
export function CloudSpeechWindow({ part, start, own, problem, onClose, onChanged }: { part: CloudAsk; start?: CloudService; own?: boolean; problem?: string | null; onClose: () => void; onChanged?: () => void }) {
    return (
        <Sheet title={saysOf(part).window} icon={<KGlobe size={20} />} onClose={onClose}>
            {problem && <Note tone="warn">{problem}</Note>}
            <CloudSpeechCard part={part} start={start} own={own} onChanged={onChanged} />
            {/* The same services' voices for the apps stand with the home's own (the owner, 01.12). */}
            {part === 'voice' && <VoiceProviders />}
        </Sheet>
    );
}
