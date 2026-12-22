// Onboarding step 3, «Кто думает» under the set «Как советуем» (docs/plans/simpler-hub.md, decision 35): DuoWave's
// gift, OpenRouter, the ChatGPT plan and an own key, as chips. A sign-in is one press: the service's page opens
// (ui/open-page.ts through ui/sign-in.tsx), the card says «Ждём вас на странице …» with a spinner and «Открыть ещё
// раз», and the field for a code or an address shows only under «Не вернулось само?». The calls are the shared ones
// of screens/brain-connect.ts (add the provider, sign in, check, pick the models).

import { useEffect, useRef, useState } from 'preact/hooks';

import type { ProviderView } from '../../api';
import { tr } from '../../i18n';
import { KCheck, KWarn } from '../../kit/icons';
import { Button, Field, Input } from '../../kit/parts';
import { type BrainConnect, type Path, type SignInPath, accessLine } from '../brain-connect';
import { awayBackup, awayBehind } from './brain-home';
import '../../ui/onb-brain.css';

/** The ways «Кто думает» offers under «Как советуем»; a model on this computer is the set «Всё на этом компьютере». */
export const WHO_PATHS: Path[] = ['duowave', 'openrouter', 'chatgpt', 'key'];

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

/**
 * While a sign-in waits: the spinner line and «Открыть ещё раз»; the steps of ui/sign-in.tsx (what to do, the field
 * for a code or an address, «Отменить») stay folded under «Не вернулось само?». An error of the flow shows at once.
 */
export function SignInWait({ brain, which }: { brain: BrainConnect; which: SignInPath }) {
    const t = tr.onbBrain.step;
    const [manual, setManual] = useState(false);
    const steps = useRef<HTMLDivElement>(null);
    const name = serviceName(brain, which);
    // The page again: the flow's own link (the same sign-in), else a new sign-in, which opens a new page.
    const openAgain = () => {
        const link = steps.current?.querySelector<HTMLAnchorElement>('a.k-link');
        if (link) link.click();
        else brain.beginSignIn(which);
    };
    return (
        <div class="onb-wait">
            <Said
                mark="busy"
                title={brain.signIn.starting ? tr.onbBrain.opening : t.waitTitle(name)}
                note={t.waitNote}
                end={
                    <Button size="sm" disabled={brain.signIn.starting} onClick={openAgain}>
                        {t.openAgain}
                    </Button>
                }
            />
            {!manual && (
                <button type="button" class="k-link k-link-button k-sub onb-wait-manual" onClick={() => setManual(true)}>
                    {t.manual}
                </button>
            )}
            <div ref={steps} class={`onb-wait-steps${manual ? ' is-open' : ''}`}>
                {brain.signIn.steps}
            </div>
        </div>
    );
}

/** DuoWave's invite code, folded: off the normal path, the gift comes with the sign-in. */
function InviteCode({ brain }: { brain: BrainConnect }) {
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

/** The own-key form of «Кто думает»: the key, the service's own fields, and its address when the key is not known. */
export function KeyForm({ brain, label, note }: { brain: BrainConnect; label: string; note?: string }) {
    const t = tr.onbBrain;
    return (
        <form
            class="onb-key"
            onSubmit={(e) => {
                e.preventDefault();
                if (brain.view && brain.keyReady) void brain.saveKey();
            }}
        >
            <div class="onb-inline-form">
                <Field label={label} note={note ?? (brain.keyPreset ? t.keyKnown(brain.keyPreset.title) : brain.keyUnknown ? t.keyUnknownNote : t.keyNote)}>
                    {(id) => (
                        <Input
                            id={id}
                            type="password"
                            autocomplete="off"
                            placeholder={t.step.keyPlaceholder}
                            value={brain.key}
                            onInput={(e) => brain.setKey((e.target as HTMLInputElement).value)}
                        />
                    )}
                </Field>
                <Button type="submit" kind="dark" disabled={!brain.view || !brain.keyReady}>
                    {t.keyCheck}
                </Button>
            </div>
            {(brain.keyFields.length > 0 || brain.keyUnknown) && (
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
                    {brain.keyUnknown && (
                        <>
                            <Field label={t.keyUrlLabel}>
                                {(id) => (
                                    <Input
                                        id={id}
                                        type="url"
                                        inputMode="url"
                                        autocomplete="off"
                                        placeholder={t.keyUrlPlaceholder}
                                        value={brain.keyUrl}
                                        onInput={(e) => brain.setKeyUrl((e.target as HTMLInputElement).value)}
                                    />
                                )}
                            </Field>
                            <Field label={t.keyModelLabel}>
                                {(id) => (
                                    <Input
                                        id={id}
                                        autocomplete="off"
                                        placeholder={t.keyModelPlaceholder}
                                        value={brain.keyModel}
                                        onInput={(e) => brain.setKeyModel((e.target as HTMLInputElement).value)}
                                    />
                                )}
                            </Field>
                        </>
                    )}
                </div>
            )}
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

/** «Кто думает» of «Как советуем»: the chips and the card of the chosen way. */
export function WhoThinks({ brain }: { brain: BrainConnect }) {
    const t = tr.onbBrain;
    const s = t.step;
    const path = WHO_PATHS.includes(brain.path) ? brain.path : null;
    const names: Record<string, string> = { duowave: t.dwTitle, openrouter: t.orTitle, chatgpt: t.gptTitle, key: t.keyTitle };
    const press = (which: Path) => {
        brain.choosePath(which);
        // One press signs in: the page opens now, in the press (a browser refuses a window opened later).
        if (which !== 'key' && which !== 'local' && !brain.workingOn(which) && brain.signIn.target !== which) brain.beginSignIn(which);
    };
    const working = path ? brain.workingOn(path) : undefined;
    // «Другой ключ» (owner, 19.12: a DeepSeek key fits, then OpenAI is wanted): the form opens again under the card and
    // closes once another service answers.
    const [another, setAnother] = useState<string | null>(null);
    useEffect(() => {
        if (another && working && working.id !== another) setAnother(null);
    }, [another, working?.id]);
    const busy = brain.checking && brain.checking.path === path ? brain.checking : null;
    const problem = brain.problem && brain.problem.path === path ? brain.problem.text : null;
    const signing = path && path !== 'key' && brain.signIn.target === path ? (path as SignInPath) : null;

    let body: preact.ComponentChildren = null;
    if (!path) body = <p class="k-sub">{s.pickWho}</p>;
    else if (busy) body = <Said mark="busy" title={t.checking(busy.title)} note={t.checkingNote} />;
    else if (working && path === 'key')
        body = another ? (
            <>
                <KeyForm brain={brain} label={s.keyField} />
                <button type="button" class="k-link-button onb-who-more" onClick={() => setAnother(null)}>
                    {s.keepKey(working.title)}
                </button>
            </>
        ) : (
            <>
                <Thinks brain={brain} provider={working} />
                <button type="button" class="k-link-button onb-who-more" onClick={() => setAnother(working.id)}>
                    {s.otherKey}
                </button>
            </>
        );
    else if (working) body = <Thinks brain={brain} provider={working} />;
    else if (path === 'key') body = <KeyForm brain={brain} label={s.keyField} />;
    else if (signing && (brain.signIn.starting || brain.signIn.steps)) body = <SignInWait brain={brain} which={signing} />;
    else
        body = (
            <div class="onb-said">
                <span class="onb-said-text">
                    <span class="k-sub">{path === 'duowave' ? (brain.invite ? t.dwGiftNote : t.dwSignInNote) : path === 'openrouter' ? t.orSignInNote : t.gptSignInNote}</span>
                </span>
                <span class="onb-said-end">
                    <Button kind="dark" disabled={!brain.view} onClick={() => brain.beginSignIn(path as SignInPath)}>
                        {path === 'duowave' && brain.invite ? t.dwGift : s.signInWith(serviceName(brain, path as SignInPath))}
                    </Button>
                </span>
            </div>
        );

    return (
        <section class="onb-who" aria-labelledby="onb-who-h">
            <h2 class="k-sub onb-cap" id="onb-who-h">
                {s.who}
            </h2>
            <div class="k-chips" role="radiogroup" aria-labelledby="onb-who-h">
                {WHO_PATHS.map((which) => (
                    <button
                        key={which}
                        type="button"
                        role="radio"
                        aria-checked={path === which ? 'true' : 'false'}
                        class="k-chip-btn onb-who-chip"
                        onClick={() => press(which)}
                    >
                        {names[which]}
                        {which === 'duowave' && <span class="k-chip is-ok onb-who-tag">{s.gift}</span>}
                    </button>
                ))}
            </div>
            <div class="onb-who-card">
                {body}
                {problem && (
                    <p class="k-sub onb-problem" role="alert">
                        {problem}
                    </p>
                )}
                {path === 'duowave' && !working && !busy && <InviteCode brain={brain} />}
            </div>
        </section>
    );
}
