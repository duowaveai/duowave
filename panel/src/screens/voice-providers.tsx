// «Облачные голоса» in the window of the voices (gateway/src/capabilities/voices.rs): providers that voice the apps'
// lines besides the computer, ElevenLabs by the owner's key. The key is kept in the gateway's vault and pasted here by
// hand: an app never sees it and never goes to ElevenLabs by itself. An app speaks in a cloud voice only after the
// owner's «да» to «Облачные голоса» (the sheet «Разрешить всё» or a question of the bus). Laid out with the kit.

import { useEffect, useState } from 'preact/hooks';

import { VoiceProviderCard, VoiceProviderCheck, api, can, problemOf } from '../api';
import { formatNumber, tr } from '../i18n';
import { Button, Chip, Chips, Input, Row, RowGroup, State, Tile } from '../kit/parts';
import { ask } from '../ui/confirm';
import { WinSection } from '../ui/sheet';
import '../kit/areas/set-voice.css';

/** Where to get a key: the provider's own page. */
const KEY_PAGES: Record<string, string> = { elevenlabs: 'https://elevenlabs.io/app/settings/api-keys' };

type Said = { ok?: string; warn?: string; error?: string };

function balanceLine(check: VoiceProviderCheck): string | null {
    const balance = check.balance;
    if (!balance || typeof balance.limit !== 'number') return null;
    const left = Math.max(0, balance.limit - (balance.used ?? 0));
    return tr.cloudVoices.left(formatNumber(left), formatNumber(balance.limit), balance.unit ?? '', balance.tier ?? null);
}

export function VoiceProviders() {
    const t = tr.cloudVoices;
    const [providers, setProviders] = useState<VoiceProviderCard[] | null>(null);
    const [draft, setDraft] = useState<Record<string, string>>({});
    const [busy, setBusy] = useState<Record<string, boolean>>({});
    const [notes, setNotes] = useState<Record<string, Said>>({});
    const manage = can('connectors.manage');

    const load = (): void => {
        api.voiceProviders()
            .then((answer) => setProviders(answer.providers.filter((provider) => provider.cloud || provider.paid)))
            .catch(() => setProviders([]));
    };
    useEffect(load, []);

    const say = (id: string, note: Said): void => setNotes((all) => ({ ...all, [id]: note }));
    const mark = (id: string, on: boolean): void => setBusy((all) => ({ ...all, [id]: on }));

    const check = async (provider: VoiceProviderCard): Promise<void> => {
        mark(provider.id, true);
        try {
            const answer = await api.checkVoiceProvider(provider.id);
            if (answer.problem) say(provider.id, { error: answer.problem });
            else say(provider.id, { ok: [t.works(answer.voices), balanceLine(answer)].filter(Boolean).join('. ') });
        } catch (error) {
            say(provider.id, { error: problemOf(error) });
        } finally {
            mark(provider.id, false);
        }
    };

    const save = async (provider: VoiceProviderCard): Promise<void> => {
        const key = (draft[provider.id] ?? '').trim();
        if (!key) return;
        mark(provider.id, true);
        try {
            await api.setVoiceKey(provider.id, key);
            setDraft((all) => ({ ...all, [provider.id]: '' }));
            load();
        } catch (error) {
            say(provider.id, { error: problemOf(error) });
            mark(provider.id, false);
            return;
        }
        mark(provider.id, false);
        await check(provider);
    };

    const remove = async (provider: VoiceProviderCard): Promise<void> => {
        if (!(await ask({ title: t.removeTitle(provider.title), text: t.removeText, ok: t.remove, danger: true }))) return;
        mark(provider.id, true);
        try {
            await api.removeVoiceKey(provider.id);
            say(provider.id, { ok: t.removed });
            load();
        } catch (error) {
            say(provider.id, { error: problemOf(error) });
        } finally {
            mark(provider.id, false);
        }
    };

    if (!providers?.length) return null;
    return (
        <WinSection title={t.title} aside={t.forApps}>
            <p class="k-set-voice-note">{t.intro}</p>
            <RowGroup>
                {providers.map((provider) => {
                    const keySet = !!provider.key?.set;
                    const note = notes[provider.id] ?? (provider.problem ? { warn: provider.problem } : {});
                    return (
                        <div key={provider.id}>
                            <Row
                                icon={<Tile>{provider.title.slice(0, 1)}</Tile>}
                                title={provider.title}
                                sub={provider.about}
                                value={<State tone={provider.ready ? 'ok' : 'off'}>{provider.ready ? t.connected : keySet ? t.keySet((provider.key?.hint ?? '').replace(/^…/, '')) : t.noKey}</State>}
                                end={
                                    keySet && manage ? (
                                        <Button size="sm" busy={busy[provider.id]} onClick={() => void check(provider)}>
                                            {t.check}
                                        </Button>
                                    ) : undefined
                                }
                            />
                            <div class="k-set-voice-under">
                                <Chips>
                                    <Chip tone="warn">{t.cloud}</Chip>
                                    {provider.paid && <Chip tone="warn">{t.paid}</Chip>}
                                </Chips>
                                {note.ok && (
                                    <p class="k-set-voice-note is-ok" role="status">
                                        {note.ok}
                                    </p>
                                )}
                                {note.warn && (
                                    <p class="k-set-voice-note is-warn" role="status">
                                        {note.warn}
                                    </p>
                                )}
                                {note.error && (
                                    <p class="k-set-voice-note is-error" role="alert">
                                        {note.error}
                                    </p>
                                )}
                                {manage ? (
                                    <form
                                        class="k-set-voice-filters"
                                        onSubmit={(event) => {
                                            event.preventDefault();
                                            void save(provider);
                                        }}
                                    >
                                        <Input
                                            type="password"
                                            autocomplete="off"
                                            aria-label={t.keyOf(provider.title)}
                                            placeholder={keySet ? t.newKey : t.keyOf(provider.title)}
                                            value={draft[provider.id] ?? ''}
                                            onInput={(event) => {
                                                const value = (event.target as HTMLInputElement).value;
                                                setDraft((all) => ({ ...all, [provider.id]: value }));
                                            }}
                                        />
                                        <Button kind="dark" type="submit" busy={busy[provider.id]} disabled={!(draft[provider.id] ?? '').trim()}>
                                            {t.save}
                                        </Button>
                                        {keySet && <Button onClick={() => void remove(provider)}>{t.removeKey}</Button>}
                                    </form>
                                ) : (
                                    <p class="k-set-voice-note">{t.keyByPeople}</p>
                                )}
                                {manage && KEY_PAGES[provider.id] && (
                                    <a class="k-link k-small" href={KEY_PAGES[provider.id]} target="_blank" rel="noopener noreferrer">
                                        {t.whereKey}
                                    </a>
                                )}
                            </div>
                        </div>
                    );
                })}
            </RowGroup>
        </WinSection>
    );
}
