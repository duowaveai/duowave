// Parts of «who thinks» shared by the first steps (docs/plans/onboarding-simple.md): a line of a card, «Думает …», the
// service's own name on its sign-in and DuoWave's invite code. The sign-in itself is onb/sign-in-card.tsx, the calls
// are screens/brain-connect.ts.

import { useState } from 'preact/hooks';

import type { ProviderView } from '../../api';
import { tr } from '../../i18n';
import { KCheck, KWarn } from '../../kit/icons';
import { Button, Field, Input } from '../../kit/parts';
import { type BrainConnect, type SignInPath, accessLine } from '../brain-connect';
import { awayBackup, awayBehind } from './brain-home';
import '../../ui/onb-brain.css';

/** A line of the card: a mark (done, a warning, a spinner), a title and a grey line under it. */
export function Said({ mark, title, note, end }: { mark: 'ok' | 'warn' | 'busy'; title: string; note?: string; end?: preact.ComponentChildren }) {
    return (
        <div class="onb-said" role={mark === 'busy' ? 'status' : undefined}>
            <span class={`onb-said-mark is-${mark}`} aria-hidden="true">
                {mark === 'busy' ? <span class="k-spinner" /> : mark === 'ok' ? <KCheck size={16} /> : <KWarn size={16} />}
            </span>
            <span class="onb-said-text">
                <b class="k-h3">{title}</b>
                {note && <span class="k-sub">{note}</span>}
            </span>
            {end && <span class="onb-said-end">{end}</span>}
        </div>
    );
}

/** The service's own name on its sign-in («OpenRouter», «ChatGPT»): the preset's `signIn.with`, else its title. */
export function serviceName(brain: BrainConnect, which: SignInPath): string {
    const preset = brain.view?.presets.find((entry) => entry.id === which);
    return preset?.signIn?.with ?? preset?.title ?? which;
}

/** DuoWave's invite code, folded: off the normal path, the gift comes with the sign-in. */
export function InviteCode({ brain }: { brain: BrainConnect }) {
    const t = tr.onbBrain;
    const [open, setOpen] = useState(false);
    const [draft, setDraft] = useState('');
    if (brain.invite) return <p class="k-sub">{t.step.inviteSet}</p>;
    if (!open)
        return (
            <button type="button" class="k-link k-link-button k-sub" onClick={() => setOpen(true)}>
                {t.dwInviteAsk}
            </button>
        );
    return (
        <form
            class="onb-inline-form"
            onSubmit={(e) => {
                e.preventDefault();
                if (draft.trim() && !brain.inviteBusy) void brain.saveInvite(draft).then((saved) => saved && setDraft(''));
            }}
        >
            <Field label={t.dwInviteLabel} note={t.dwInviteWhy}>
                {(id) => (
                    <Input id={id} autocomplete="off" spellcheck={false} placeholder={t.dwInvitePlaceholder} value={draft} onInput={(e) => setDraft((e.target as HTMLInputElement).value)} />
                )}
            </Field>
            <Button type="submit" kind="dark" busy={brain.inviteBusy} disabled={!draft.trim()}>
                {t.dwInviteSave}
            </Button>
        </form>
    );
}

/** «Думает …»: the model that answers through this provider, and where questions go when a local one is silent. */
function thinksLine(brain: BrainConnect, provider: ProviderView): { title: string; note?: string } {
    const t = tr.onbBrain;
    const view = brain.view;
    const fast = view?.choice.fast;
    const model = fast?.provider === provider.id ? fast.model : (provider.check?.model ?? provider.models[0] ?? provider.title);
    if (provider.local && view) {
        const away = awayBehind(view);
        const note = !away ? t.localFoundNote(model) : away.backup ? t.localFoundBackup(model, away.title) : t.localFoundSmart(model, away.title);
        return { title: t.step.thinks(model), note };
    }
    return { title: t.step.thinks(model), note: provider.access ? `${provider.title}. ${accessLine(provider.access)}.` : provider.title };
}

/** The card of a provider that answers: «Думает …», and «Без запасной» while a cloud backup stands behind a local one. */
export function Thinks({ brain, provider }: { brain: BrainConnect; provider: ProviderView }) {
    const line = thinksLine(brain, provider);
    const backup = provider.local && brain.view ? awayBackup(brain.view) : null;
    return (
        <Said
            mark="ok"
            title={line.title}
            note={line.note}
            end={
                backup ? (
                    <Button size="sm" onClick={() => void brain.noBackup()}>
                        {tr.onbBrain.noBackup}
                    </Button>
                ) : undefined
            }
        />
    );
}
