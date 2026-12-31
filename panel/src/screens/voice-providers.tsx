// «Облачные голоса» in the window of the voices (gateway/src/capabilities/voices.rs): whose voices the apps may take for
// their lines besides the computer's. Every service with a voice whose key is in the vault: the key is pasted once, in
// the list of the services of this window, for the home and its apps alike. An app never sees it and never goes to the
// service by itself. An app speaks in a cloud voice only after the owner's «да» to «Облачные голоса» (the sheet «Разрешить
// всё» or a question of the bus). Laid out with the kit.

import { useEffect, useState } from 'preact/hooks';

import { VoiceProviderCard, VoiceProviderCheck, api, can, problemOf } from '../api';
import { BRANDS, type BrandId } from '../brand-icons';
import { formatNumber, tr } from '../i18n';
import { Button, Row, RowGroup, State, Tile } from '../kit/parts';
import { BrandMark } from '../ui/brand';
import { ask } from '../ui/confirm';
import { WinSection } from '../ui/sheet';
import '../kit/areas/set-voice.css';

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
    const [busy, setBusy] = useState<string | null>(null);
    const [notes, setNotes] = useState<Record<string, Said>>({});
    const manage = can('connectors.manage');

    const load = (): void => {
        api.voiceProviders()
            .then((answer) => setProviders(answer.providers.filter((provider) => (provider.cloud || provider.paid) && provider.key?.set)))
            .catch(() => setProviders(null));
    };
    useEffect(load, []);

    const say = (id: string, note: Said): void => setNotes((all) => ({ ...all, [id]: note }));

    const check = async (provider: VoiceProviderCard): Promise<void> => {
        setBusy(provider.id);
        try {
            const answer = await api.checkVoiceProvider(provider.id);
            if (answer.problem) say(provider.id, { error: answer.problem });
            else say(provider.id, { ok: [t.works(answer.voices), balanceLine(answer)].filter(Boolean).join('. ') });
        } catch (error) {
            say(provider.id, { error: problemOf(error) });
        } finally {
            setBusy(null);
        }
    };

    const remove = async (provider: VoiceProviderCard): Promise<void> => {
        if (!(await ask({ title: t.removeTitle(provider.title), text: t.removeText, ok: t.remove, danger: true }))) return;
        setBusy(provider.id);
        try {
            await api.removeVoiceKey(provider.id);
            load();
        } catch (error) {
            say(provider.id, { error: problemOf(error) });
        } finally {
            setBusy(null);
        }
    };

    if (!providers) return null;
    return (
        <WinSection title={t.title} aside={t.forApps}>
            <p class="k-set-voice-note">{t.intro}</p>
            {!providers.length && <p class="k-set-voice-note">{t.none}</p>}
            {providers.length > 0 && (
                <RowGroup>
                    {providers.map((provider) => {
                        const note = notes[provider.id] ?? (provider.problem ? { warn: provider.problem } : {});
                        const said = note.ok ?? note.warn ?? note.error;
                        return (
                            <div key={provider.id}>
                                <Row
                                    icon={<Tile round>{provider.id in BRANDS ? <BrandMark id={provider.id as BrandId} size={16} /> : <b>{provider.title.slice(0, 1)}</b>}</Tile>}
                                    title={provider.title}
                                    sub={provider.about}
                                    value={<State tone={provider.ready ? 'ok' : 'off'}>{provider.ready ? t.connected : (provider.needs ?? t.noKey)}</State>}
                                    end={
                                        manage && (
                                            <>
                                                {provider.ready && (
                                                    <Button size="sm" busy={busy === provider.id} disabled={busy !== null} onClick={() => void check(provider)}>
                                                        {t.check}
                                                    </Button>
                                                )}
                                                {/* A key that Thinking has too is taken away there. */}
                                                {!provider.keyShared && (
                                                    <Button size="sm" disabled={busy !== null} onClick={() => void remove(provider)}>
                                                        {t.removeKey}
                                                    </Button>
                                                )}
                                            </>
                                        )
                                    }
                                />
                                {said && (
                                    <div class="k-set-voice-under">
                                        <p class={`k-set-voice-note is-${note.ok ? 'ok' : note.warn ? 'warn' : 'error'}`} role={note.error ? 'alert' : 'status'}>
                                            {said}
                                        </p>
                                    </div>
                                )}
                            </div>
                        );
                    })}
                </RowGroup>
            )}
        </WinSection>
    );
}
