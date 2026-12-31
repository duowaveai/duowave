// The sign-in of the first steps (docs/plans/onboarding-simple.md): one card with one button, and its windows. The
// button is DuoWave's own sign-in when it shows (own-sign-in.ts), else the ChatGPT plan; the grey row under it opens
// everything else: OpenRouter, a key, a service by its address, a model on this computer. While the browser is open a
// window says what to press there; the fallback of ui/sign-in.tsx (a code, an address) stays folded in it. The calls
// are the shared ones of screens/brain-connect.ts.

import type { ComponentChildren } from 'preact';
import { useEffect, useRef, useState } from 'preact/hooks';

import type { VariantsView } from '../../api';
import { problemOf } from '../../api';
import type { BrandId } from '../../brand-icons';
import { tr } from '../../i18n';
import { KChevron, KCloud, KComputer, KExternal, KKey } from '../../kit/icons';
import { Button, Chip, Field, Input, Note, Row, RowGroup, SkeletonRows, Tile } from '../../kit/parts';
import { BrandMark } from '../../ui/brand';
import { DuoWaveMark } from '../../ui/duowave';
import { Sheet } from '../../ui/sheet';
import { type BrainConnect, type Path, type SignInPath } from '../brain-connect';
import { useVariants } from '../variants';
import { InviteCode, Said, Thinks, serviceName } from './brain';
import { HearingList, VoiceList } from './hearing-voice';
import { connectLocalAt, connectOwnService } from './own-model';
import '../../ui/onb-steps.css';

/** A window of the sign-in: the ways besides the button, a model of one's own, «Расширенные настройки» of «Привет». */
export type SignInWindow = 'key' | 'local' | 'advanced';

/** Where to get Ollama: its own page, in a new tab. */
const INSTALL_URL = 'https://ollama.com/download';

/** The provider that answers now. */
function thinking(brain: BrainConnect) {
    return brain.view?.providers.find((provider) => provider.id === brain.view?.choice.fast?.provider);
}

/** `after` runs once when a model starts to answer after something the person did here (not one found by itself). */
export function useSignedIn(brain: BrainConnect, after: () => void): { acted: () => void } {
    const acted = useRef(false);
    const now = brain.view?.choice.fast;
    const answers = brain.answering ? `${now?.provider ?? 'env'}/${now?.model ?? ''}` : '';
    const before = useRef<string | null>(null);
    useEffect(() => {
        if (!brain.view || brain.checking || brain.signIn.starting) return;
        const was = before.current;
        before.current = answers;
        if (was === null || was === answers || !answers || !acted.current) return;
        acted.current = false;
        after();
    }, [answers, !!brain.view, brain.checking, brain.signIn.starting]);
    return { acted: () => (acted.current = true) };
}

/** What went wrong with the way a person took here. */
function Problem({ brain, paths }: { brain: BrainConnect; paths: Path[] }) {
    const problem = brain.problem;
    if (!problem || !paths.includes(problem.path)) return null;
    return (
        <p class="k-sub onb-problem" role="alert">
            {problem.text}
        </p>
    );
}

/** One of our own button or ChatGPT's: the sign-in begins in the press (a browser refuses a window opened later). */
export function SignInButton({ brain, own, onPress }: { brain: BrainConnect; own: boolean; onPress: () => void }) {
    const t = tr.onbSteps.hi;
    const which: SignInPath = own ? 'duowave' : 'chatgpt';
    return (
        <button
            type="button"
            class="dw-btn dw-btn-lg dw-btn-accent os-signin"
            disabled={!brain.view || !!brain.checking || brain.signIn.starting}
            onClick={() => {
                onPress();
                brain.choosePath(which);
                if (!brain.workingOn(which)) brain.beginSignIn(which);
            }}
        >
            {own ? <DuoWaveMark size={24} variant="mono" /> : <BrandMark id="openai" size={20} />}
            {t.signIn(own ? t.own : 'ChatGPT')}
        </button>
    );
}

/** The card itself: the button with its note, the other ways, or «Думает …» once a model answers. */
export function SignInCard({
    brain,
    own,
    title,
    text,
    onAct,
    onWindow,
}: {
    brain: BrainConnect;
    own: boolean;
    title: string;
    text: string;
    onAct: () => void;
    onWindow: (win: SignInWindow) => void;
}) {
    const t = tr.onbSteps.hi;
    const provider = thinking(brain);
    if (!brain.view)
        return (
            <section class="os-card os-sign">
                <h2>{title}</h2>
                {brain.problem ? <Problem brain={brain} paths={[brain.problem.path]} /> : <SkeletonRows rows={3} label={title} />}
            </section>
        );
    if (brain.answering && !brain.checking)
        return (
            <section class="os-card os-sign" aria-live="polite">
                <h2>{t.doneTitle}</h2>
                {provider ? <Thinks brain={brain} provider={provider} /> : null}
                <button type="button" class="os-other" onClick={() => onWindow('key')}>
                    <KKey size={18} />
                    <span>
                        <b>{t.doneOther}</b>
                        <small>{own ? t.keyAllSub : t.keyRestSub}</small>
                    </span>
                    <KChevron size={16} />
                </button>
            </section>
        );
    return (
        <section class="os-card os-sign">
            <h2>{title}</h2>
            <p>{text}</p>
            {brain.checking ? (
                <Said mark="busy" title={t.checking(brain.checking.title)} note={t.checkingNote} />
            ) : (
                <>
                    <SignInButton brain={brain} own={own} onPress={onAct} />
                    <span class="os-sign-note">{own ? t.ownNote : t.planNote}</span>
                </>
            )}
            <Problem brain={brain} paths={['duowave', 'chatgpt', 'openrouter', 'key', 'local']} />
            <button type="button" class="os-other" onClick={() => onWindow('key')}>
                <KKey size={18} />
                <span>
                    <b>{own ? t.keyAll : t.keyRest}</b>
                    <small>{own ? t.keyAllSub : t.keyRestSub}</small>
                </span>
                <KChevron size={16} />
            </button>
        </section>
    );
}

/** The page in the browser, drawn: what the button to press there looks like. It is only a picture. */
function PageDrawing({ own, name, mac }: { own: boolean; name: string; mac: boolean }) {
    const t = tr.onbSteps.wait;
    return (
        <div class="os-page" aria-hidden="true">
            <span class="os-page-bar">
                <i />
                <i />
                <i />
            </span>
            <span class="os-page-body">
                {own ? <DuoWaveMark size={34} /> : <KCloud size={28} />}
                <b>{own ? (mac ? t.drawingMac : t.drawing) : t.drawingAllow(name)}</b>
                <span class="os-page-btn">{own ? t.drawingButton : t.drawingAllowButton}</span>
            </span>
            <small>{t.drawingNote}</small>
        </div>
    );
}

/** While the browser is open. Closing the window gives the sign-in up. */
function WaitWindow({ brain, which, mac }: { brain: BrainConnect; which: SignInPath; mac: boolean }) {
    const t = tr.onbSteps.wait;
    const own = which === 'duowave';
    const name = own ? 'DuoWave' : serviceName(brain, which);
    const steps = useRef<HTMLDivElement>(null);
    const [manual, setManual] = useState(false);
    // The page again: the flow's own link (the same sign-in), else a new sign-in, which opens a new page.
    const again = () => {
        const link = steps.current?.querySelector<HTMLAnchorElement>('a.k-link');
        if (link) link.click();
        else brain.beginSignIn(which);
    };
    return (
        <Sheet
            title={t.title}
            about={brain.signIn.starting ? t.opening(name) : t.opened(name)}
            onClose={brain.signIn.cancel}
            footer={
                <>
                    <Button kind="ghost" onClick={brain.signIn.cancel}>
                        {t.cancel}
                    </Button>
                    <Button kind="dark" busy={brain.signIn.starting} icon={<KExternal size={14} />} onClick={again}>
                        {t.again}
                    </Button>
                </>
            }
        >
            <PageDrawing own={own} name={name} mac={mac} />
            <ol class="os-steps">
                <li>{own ? t.stepOwn : t.stepOther(name)}</li>
                <li>{own ? t.pressOwn : t.pressOther}</li>
            </ol>
            <Problem brain={brain} paths={[which]} />
            {!manual && (
                <button type="button" class="k-link k-link-button k-sub onb-wait-manual" onClick={() => setManual(true)}>
                    {t.manual}
                </button>
            )}
            {/* What to do by hand: a code or an address. An error of the flow shows at once (ui/onb-brain.css). */}
            <div ref={steps} class={`onb-wait-steps${manual ? ' is-open' : ''}`}>
                {brain.signIn.steps}
            </div>
        </Sheet>
    );
}

/** A service by its address, its key and the model's name. */
function OwnServiceForm({ brain, onAct }: { brain: BrainConnect; onAct: () => void }) {
    const t = tr.onbSteps.key;
    const [url, setUrl] = useState('');
    const [model, setModel] = useState('');
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const go = async () => {
        setBusy(true);
        setProblem(null);
        onAct();
        try {
            setProblem(await connectOwnService(brain, brain.key, url, model));
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(false);
        }
    };
    const text = (event: Event) => (event.target as HTMLInputElement).value;
    return (
        <form
            class="os-form"
            onSubmit={(event) => {
                event.preventDefault();
                if (url.trim() && brain.key.trim() && !busy) void go();
            }}
        >
            <Field label={t.ownLabel}>
                {(id) => <Input id={id} type="url" inputMode="url" autocomplete="off" placeholder="https://api.example.com/v1" value={url} onInput={(e) => setUrl(text(e))} />}
            </Field>
            <Input aria-label={t.ownModel} autocomplete="off" placeholder={t.ownModel} value={model} onInput={(e) => setModel(text(e))} />
            <div class="os-line">
                <Input aria-label={t.paste} type="password" autocomplete="off" placeholder={t.placeholder} value={brain.key} onInput={(e) => brain.setKey(text(e))} />
                <Button type="submit" kind="dark" busy={busy} disabled={!url.trim() || !brain.key.trim()}>
                    {t.check}
                </Button>
            </div>
            <span class="k-sub">{t.ownNote}</span>
            {problem && (
                <p class="k-sub onb-problem" role="alert">
                    {problem}
                </p>
            )}
        </form>
    );
}

/** «Свой ключ, подписка или модель». */
function KeyWindow({ brain, own, onAct, onLocal, onClose }: { brain: BrainConnect; own: boolean; onAct: () => void; onLocal: () => void; onClose: () => void }) {
    const t = tr.onbSteps.key;
    const [byAddress, setByAddress] = useState(false);
    const now = thinking(brain);
    const service = (which: SignInPath, title: string, sub: string, mark: BrandId) => {
        const works = !!now && brain.workingOn(which)?.id === now.id;
        return (
            <Row
                icon={
                    <Tile>
                        <BrandMark id={mark} size={18} />
                    </Tile>
                }
                title={title}
                sub={sub}
                end={
                    works ? (
                        <Chip tone="ok">{t.works}</Chip>
                    ) : (
                        <Button
                            size="sm"
                            disabled={!brain.view || !!brain.checking}
                            onClick={() => {
                                onAct();
                                brain.choosePath(which);
                                if (!brain.workingOn(which)) brain.beginSignIn(which);
                            }}
                        >
                            {t.enter}
                        </Button>
                    )
                }
            />
        );
    };
    const text = (event: Event) => (event.target as HTMLInputElement).value;
    return (
        <Sheet title={own ? t.titleAll : t.titleRest} about={t.about} onClose={onClose}>
            <RowGroup>
                {/* With our sign-in hidden the plan is the button of the card itself; it is here when something else answers. */}
                {(own || brain.answering) && service('chatgpt', t.plan, t.planSub, 'openai')}
                {service('openrouter', t.router, t.routerSub, 'openrouter')}
                <Row
                    icon={
                        <Tile>
                            <KComputer size={18} />
                        </Tile>
                    }
                    title={t.model}
                    sub={t.modelSub}
                    end={
                        <Button size="sm" onClick={onLocal}>
                            {t.choose}
                        </Button>
                    }
                />
            </RowGroup>
            {brain.checking && brain.checking.path !== 'local' ? (
                <Said mark="busy" title={tr.onbSteps.hi.checking(brain.checking.title)} note={tr.onbSteps.hi.checkingNote} />
            ) : byAddress ? (
                <OwnServiceForm brain={brain} onAct={onAct} />
            ) : (
                <form
                    class="os-form"
                    onSubmit={(event) => {
                        event.preventDefault();
                        if (!brain.view || !brain.keyReady) return;
                        onAct();
                        brain.choosePath('key');
                        void brain.saveKey();
                    }}
                >
                    <Field label={t.paste} note={brain.keyPreset ? t.known(brain.keyPreset.title) : brain.keyUnknown ? tr.onbBrain.keyUnknownNote : t.note}>
                        {(id) => (
                            <span class="os-line">
                                <Input id={id} type="password" autocomplete="off" placeholder={t.placeholder} value={brain.key} onInput={(e) => brain.setKey(text(e))} />
                                <Button type="submit" kind="dark" disabled={!brain.view || !brain.keyReady || brain.keyUnknown}>
                                    {t.check}
                                </Button>
                            </span>
                        )}
                    </Field>
                    {brain.keyFields.map((field) => (
                        <Field key={field.id} label={field.title}>
                            {(id) => (
                                <Input
                                    id={id}
                                    autocomplete="off"
                                    placeholder={field.placeholder}
                                    value={brain.fields[field.id] ?? ''}
                                    onInput={(e) => brain.setFields((all) => ({ ...all, [field.id]: text(e) }))}
                                />
                            )}
                        </Field>
                    ))}
                </form>
            )}
            <Problem brain={brain} paths={['key', 'openrouter', 'chatgpt']} />
            <div class="os-foot-links">
                {!byAddress && (
                    <span class="k-sub">
                        {t.ownAsk}{' '}
                        <button type="button" class="k-link k-link-button" onClick={() => setByAddress(true)}>
                            {t.ownOpen}
                        </button>
                    </span>
                )}
                {own && !brain.workingOn('duowave') && (
                    <span class="k-sub">
                        {t.nothing}{' '}
                        <button
                            type="button"
                            class="k-link k-link-button"
                            onClick={() => {
                                onAct();
                                brain.choosePath('duowave');
                                brain.beginSignIn('duowave');
                            }}
                        >
                            {t.nothingOpen}
                        </button>
                    </span>
                )}
            </div>
        </Sheet>
    );
}

/** «Модель на компьютере или своём сервере»: what was found here, or an address. */
function LocalWindow({ brain, view, onAct, onClose }: { brain: BrainConnect; view: VariantsView | null; onAct: () => void; onClose: () => void }) {
    const t = tr.onbSteps.local;
    const [address, setAddress] = useState('');
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const found = view?.localBrains ?? [];
    const looking = brain.checking?.path === 'local' || brain.local === 'searching';
    const connect = async () => {
        setBusy(true);
        setProblem(null);
        onAct();
        try {
            setProblem(await connectLocalAt(brain, address));
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(false);
        }
    };
    return (
        <Sheet title={t.title} about={t.about} onClose={onClose}>
            <Note tone="warn">{t.strong}</Note>
            {looking ? (
                <Said mark="busy" title={tr.onbSteps.hi.checking(brain.checking?.title ?? found[0]?.title ?? 'Ollama')} note={tr.onbSteps.hi.checkingNote} />
            ) : (
                <RowGroup>
                    {found.length > 0 ? (
                        found.map((server, at) => (
                            <Row
                                key={server.baseUrl}
                                icon={
                                    <Tile>
                                        <KComputer size={18} />
                                    </Tile>
                                }
                                title={server.title}
                                sub={t.models(server.models.length)}
                                end={
                                    <Button
                                        size="sm"
                                        kind={at === 0 ? 'dark' : undefined}
                                        disabled={!brain.view}
                                        onClick={() => {
                                            onAct();
                                            // The first one found is what the hub's own search takes, with the model that
                                            // suits talking best; another one is taken by its address.
                                            if (at > 0) void connectLocalAt(brain, server.baseUrl).then(setProblem, (error) => setProblem(problemOf(error)));
                                            else {
                                                brain.choosePath('local');
                                                if (brain.path === 'local' && !brain.workingOn('local')) void brain.findLocal(false);
                                            }
                                        }}
                                    >
                                        {t.use}
                                    </Button>
                                }
                            />
                        ))
                    ) : (
                        <Row
                            icon={
                                <Tile>
                                    <KComputer size={18} />
                                </Tile>
                            }
                            title={t.none}
                            sub={t.noneSub}
                            end={
                                <Button size="sm" href={INSTALL_URL} target="_blank" icon={<KExternal size={14} />}>
                                    {t.install}
                                </Button>
                            }
                        />
                    )}
                </RowGroup>
            )}
            <form
                class="os-form"
                onSubmit={(event) => {
                    event.preventDefault();
                    if (address.trim() && !busy) void connect();
                }}
            >
                <Field label={found.length > 0 ? t.addressOr : t.address} note={t.fits}>
                    {(id) => (
                        <span class="os-line">
                            <Input
                                id={id}
                                type="url"
                                inputMode="url"
                                autocomplete="off"
                                placeholder="http://10.0.0.5:11434"
                                value={address}
                                onInput={(event) => setAddress((event.target as HTMLInputElement).value)}
                            />
                            <Button type="submit" kind="dark" busy={busy} disabled={!address.trim() || !brain.view}>
                                {tr.onbSteps.key.check}
                            </Button>
                        </span>
                    )}
                </Field>
            </form>
            {problem && (
                <p class="k-sub onb-problem" role="alert">
                    {problem}
                </p>
            )}
            <Problem brain={brain} paths={['local']} />
        </Sheet>
    );
}

/** Hearing or voice, from a list, in a window of its own. */
export function PartWindow({ part, variants, onClose }: { part: 'hearing' | 'voice'; variants: ReturnType<typeof useVariants>; onClose: () => void }) {
    const t = tr.onbSteps.advHi;
    const view = variants.view;
    return (
        <Sheet title={part === 'hearing' ? t.hearingTitle : t.voiceTitle} about={t.listAbout} onClose={onClose}>
            <div class="os-list">
                {!view ? (
                    <SkeletonRows rows={3} label={t.voice} />
                ) : part === 'hearing' ? (
                    <HearingList view={view} variants={variants} onDone={onClose} />
                ) : (
                    <VoiceList view={view} variants={variants} onDone={onClose} />
                )}
            </div>
        </Sheet>
    );
}

/** «Расширенные настройки» of «Привет»: who thinks over the answers, and what hears and speaks here. */
function AdvancedWindow({
    brain,
    own,
    server,
    variants,
    onAct,
    onWindow,
    onClose,
}: {
    brain: BrainConnect;
    own: boolean;
    server: boolean;
    variants: ReturnType<typeof useVariants>;
    onAct: () => void;
    onWindow: (win: SignInWindow) => void;
    onClose: () => void;
}) {
    const t = tr.onbSteps.advHi;
    const [part, setPart] = useState<'hearing' | 'voice' | null>(null);
    const provider = thinking(brain);
    const chosen = !provider ? null : provider.preset === 'duowave' ? 'own' : provider.local ? 'local' : 'key';
    const way = (id: 'own' | 'key' | 'local', title: string, sub: string, tags: string[], press: () => void) => (
        <button key={id} type="button" role="radio" aria-checked={chosen === id} class={`os-way${chosen === id ? ' is-on' : ''}`} onClick={press}>
            <span class="os-radio" aria-hidden="true" />
            <span class="os-way-text">
                <b>{title}</b>
                <span class="k-sub">{sub}</span>
                <span class="os-tags">
                    {tags.map((tag) => (
                        <Chip key={tag}>{tag}</Chip>
                    ))}
                </span>
            </span>
        </button>
    );
    const view = variants.view;
    return (
        <Sheet
            title={tr.onbSteps.advanced}
            about={t.about}
            onClose={onClose}
            footer={
                <Button kind="dark" onClick={onClose}>
                    {tr.onbSteps.ready}
                </Button>
            }
        >
            <div role="radiogroup" aria-label={t.who} class="os-ways">
                <span class="k-sub os-cap">{t.who}</span>
                {own &&
                    way('own', 'DuoWave', t.ownSub, [t.cloud, t.payOwn], () => {
                        onAct();
                        brain.choosePath('duowave');
                        if (!brain.workingOn('duowave')) brain.beginSignIn('duowave');
                    })}
                {own && !brain.workingOn('duowave') && <InviteCode brain={brain} />}
                {way('key', t.keyTitle, t.keySub, [t.cloud, t.payService], () => onWindow('key'))}
                {way('local', tr.onbSteps.local.title, t.localSub, [t.stays, t.offline, t.free], () => onWindow('local'))}
            </div>
            {!variants.missing && (
                <RowGroup label={server ? t.hereServer : t.here}>
                    {(['hearing', 'voice'] as const).map((which) => (
                        <Row
                            key={which}
                            title={which === 'hearing' ? t.hearing : t.voice}
                            sub={view?.[which].title || undefined}
                            onClick={view ? () => setPart(which) : undefined}
                            chevron
                        />
                    ))}
                </RowGroup>
            )}
            {/* DuoWave by subscription hears while the model of this computer downloads (docs/plans/cloud-subscription.md, stage 5). */}
            {view?.bridge.on && view.duowave?.hearing && <p class="k-sub">{tr.variants.bridgeOn}</p>}
            {part && <PartWindow part={part} variants={variants} onClose={() => setPart(null)} />}
        </Sheet>
    );
}

/** Every window of the sign-in: the one that waits for the browser stands over the rest. */
export function SignInWindows({
    brain,
    own,
    server = false,
    mac,
    win,
    onAct,
    onWindow,
}: {
    brain: BrainConnect;
    own: boolean;
    server?: boolean;
    mac: boolean;
    win: SignInWindow | null;
    onAct: () => void;
    onWindow: (win: SignInWindow | null) => void;
}): ComponentChildren {
    // What was found on this computer and what hears and speaks: asked when a window needs it.
    const variants = useVariants(win === 'local' || win === 'advanced');
    const waits = brain.signIn.target as SignInPath | null;
    const close = () => onWindow(null);
    return (
        <>
            {win === 'advanced' && (
                <AdvancedWindow brain={brain} own={own} server={server} variants={variants} onAct={onAct} onWindow={onWindow} onClose={close} />
            )}
            {win === 'key' && <KeyWindow brain={brain} own={own} onAct={onAct} onLocal={() => onWindow('local')} onClose={close} />}
            {win === 'local' && <LocalWindow brain={brain} view={variants.view} onAct={onAct} onClose={close} />}
            {waits && (brain.signIn.starting || brain.signIn.steps) && <WaitWindow brain={brain} which={waits} mac={mac} />}
        </>
    );
}
