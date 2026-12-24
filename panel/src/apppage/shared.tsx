// What every kind of page shares (docs/plans/app-windows.md): the frame with its head, the main button that stands in the
// head and, once the page is scrolled, in the bar, and the words of an install on its way and of one that has ended.

import type { ComponentChildren } from 'preact';
import { useEffect, useRef } from 'preact/hooks';

import { type PackageKind } from '../api';
import { rightLines, rightNames } from '../bus/rights';
import { formatNumber, tr } from '../i18n';
import { KShield } from '../kit/icons';
import { Note, RowGroup, SkeletonRows, type ButtonKind } from '../kit/parts';
import { UpdateHub, whyNot } from '../magicplace/newer';
import { wordOf } from '../magicplace/called';
import { callWordOf } from '../screens/call-words';
import { type Run, failNote, failTitle } from '../magicplace/runs';
import { NoteLine, type PackageActions, isInstalled } from '../screens/catalog';
import { useMediaUrl } from '../ui/media';
import { PageSheet } from '../ui/page-sheet';
import type { SheetMenuItem } from '../ui/sheet';
import { onComputer } from '../voice-input';
import type { PageModel } from './model';
import { Beside, Call, Go, Hero, Line, Picture } from './parts';
import { useTint } from './tint';

/** The page's main button: what it says at this moment and what a press does. */
export interface Main {
    label: string;
    /** The same in a word, for the bar on top: it shares its line with the name, «⋯» and the cross. */
    short?: string;
    act: () => void;
    kind?: ButtonKind;
    busy?: boolean;
    disabled?: boolean;
}

/** The picture of a package as this panel can show it: a home's centre gives its own through the computer. */
export const imageOf = (page: { entry: PageModel['entry']; api: PageModel['api'] | null }): string | null => {
    const image = page.entry?.preview?.image;
    return image && page.api ? page.api.mediaPath(image) : null;
};

/** What the frame needs of a page: a service's page is not a package's and has no hub's entry. */
type Framed = Pick<PageModel, 'id' | 'title' | 'kind' | 'entry' | 'run' | 'stage' | 'error'> & { api: PageModel['api'] | null };

/**
 * The page in its window: the bar, the head with the picture, the name, a line and the main button, then the parts of
 * its kind. `main` is null where there is nothing to press; while the app is on its way the button is its progress.
 */
export function Frame({
    page,
    kind,
    image: given,
    face,
    tint: colour,
    line,
    main,
    extra,
    beside,
    menu,
    footer,
    onClose,
    children,
}: {
    page: Framed;
    kind?: PackageKind | 'word';
    /** A picture that is not the catalog's: a character's own, as the hub keeps it. */
    image?: string | null;
    /** Drawn in place of a picture: the mark of the hub's own character. */
    face?: (size?: number) => ComponentChildren;
    /** The light behind the head when it is known without the picture. */
    tint?: string | null;
    line?: string | null;
    main: Main | null;
    /** A second, quiet button beside the main one. */
    extra?: ComponentChildren;
    beside: ComponentChildren;
    menu?: SheetMenuItem[];
    footer?: ComponentChildren;
    onClose: () => void;
    children: ComponentChildren;
}) {
    const image = given ?? imageOf(page);
    const tint = useTint(page.id, useMediaUrl(image));
    const picture = (size?: number) => (face ? face(size) : <Picture id={page.id} title={page.title} image={image} kind={kind ?? page.kind} size={size} />);
    const go = (label = main?.label ?? ''): ComponentChildren => {
        if (page.run?.state === 'run') return <Go label="" title={page.title} percent={page.run.percent} />;
        return main && <Go label={label} title={page.title} kind={main.kind} busy={main.busy} disabled={main.disabled} onClick={main.act} />;
    };
    return (
        <PageSheet title={page.title} icon={picture(26)} action={go(main?.short)} menu={menu?.length ? menu : undefined} tint={colour ?? tint} footer={footer} onClose={onClose}>
            <Hero picture={picture()} title={page.title} line={line}>
                {go()}
                {page.stage !== 'run' && extra}
                {beside}
            </Hero>
            {page.error && <Note tone="danger">{page.error}</Note>}
            {children}
        </PageSheet>
    );
}

/** The page of something still being read: its name is known, the rest comes. */
export function Reading({ page, onClose }: { page: PageModel; onClose: () => void }) {
    return (
        <Frame page={page} main={null} beside={null} onClose={onClose}>
            {page.read ? <Note>{tr.appPage.nothingHere}</Note> : <SkeletonRows rows={4} icon label={tr.apps.reading} />}
        </Frame>
    );
}

// ─── On its way ──────────────────────────────────────────────

/** What goes now, a sentence: «Скачиваю голос, 1,2 из 4 ГБ». */
export function stepNow(run: Run): string {
    const step = run.steps.find((one) => one.state === 'run') ?? run.steps.find((one) => one.state === 'wait');
    if (!step) return tr.appPage.preparing;
    return step.note ? tr.appPage.stepWithNote(step.title, step.note) : step.title;
}

/** Beside the button of what is on its way, has stopped or has just come; null at any other time. */
export function besideRun(page: PageModel, done: string, title = tr.appPage.ready): ComponentChildren {
    const t = tr.appPage;
    const { run } = page;
    if (page.stage === 'run' && run) return <Beside title={stepNow(run)}>{t.mayClose}</Beside>;
    if (page.stage === 'failed')
        return (
            <Beside tone="danger" title={failTitle(run)}>
                {failNote(run)}
            </Beside>
        );
    if (page.stage === 'done')
        return (
            <Beside tick title={title}>
                {done}
            </Beside>
        );
    return null;
}

/** What a new version brings and whether it asks for more than the one that stands here. */
export function News({ page }: { page: PageModel }) {
    const t = tr.appPage;
    const names = rightNames(page.more);
    const news = page.entry?.news ?? [];
    if (page.entry?.state !== 'update' || !page.here || page.run?.state === 'done') return null;
    // A character or a set runs nothing: that it asks for no more is no news there.
    if (!page.runs && !names && news.length === 0) return null;
    return (
        <section class="k-ap-news">
            <h3>{t.newsTitle(page.entry.version ?? '')}</h3>
            {news.length > 0 && (
                <ul>
                    {news.map((line) => (
                        <li key={line}>{line}</li>
                    ))}
                </ul>
            )}
            {(names || page.runs) && <p>{names ? tr.rights.asksMore(names) : t.newsNoRights}</p>}
        </section>
    );
}

/** What came of «Удалить», at the foot of a page that stays: why it was refused, or what is left of the thing. */
export function RemovalNote({ actions, id }: { actions: PackageActions; id: string }) {
    const note = actions.notes[id];
    const words = note?.error || note?.warning || note?.notice;
    const at = useRef<HTMLDivElement>(null);
    // It comes under the last button of the page, where the window ends.
    useEffect(() => at.current?.scrollIntoView({ block: 'nearest' }), [words]);
    if (!words) return null;
    return (
        <div class="k-ap-foot" ref={at}>
            <NoteLine note={note} />
        </div>
    );
}

/** A size as people read it: «50 МБ», «4 ГБ». */
export const sizeWords = (mb: number): string =>
    mb >= 1000 ? tr.appPage.factGb(formatNumber(mb / 1000, { maximumFractionDigits: 1 })) : tr.appPage.factMb(formatNumber(Math.round(mb)));

/** It does not go in here: why, and the update of DuoWave when that is the way in. A speaker's hub is not this one. */
export function Blocked({ page, text }: { page: Pick<PageModel, 'entry' | 'station'>; text?: string }) {
    return (
        <Call title={tr.appPage.blocked} text={whyNot(page.entry) ?? text}>
            <div class="k-ap-call-end">{!page.station && <UpdateHub needs={page.entry?.needsGateway} kind="dark" />}</div>
        </Call>
    );
}

// ─── What it asks ────────────────────────────────────────────

/**
 * «Просит: голос, интернет»: a press opens the fold with the whole of it, right on the page. `also`: what else the press
 * costs («Скачает голос, 4,1 ГБ»), a line under it.
 */
export function Asks({ page, permissions, also }: { page: PageModel; permissions: readonly string[]; also?: string | null }) {
    const names = rightNames(permissions);
    if (!names) return <Beside>{also || tr.rights.none}</Beside>;
    const asks = (
        <button type="button" class="k-ap-asks" onClick={() => page.folds.show('access')}>
            {tr.rights.asks(names)}
        </button>
    );
    return (
        <Beside>
            {also ? (
                <span class="k-ap-two">
                    {asks}
                    <small>{also}</small>
                </span>
            ) : (
                asks
            )}
        </Beside>
    );
}

/** What stands in sight before the press: a source of one's own and the rights that change the decision. */
export function Warnings({ page, permissions, children }: { page: PageModel; permissions: readonly string[]; children?: ComponentChildren }) {
    const t = tr.appPage;
    const nameOf = (id: string): string | undefined => page.all.find((item) => item.id === id)?.title;
    const hard = rightLines(permissions, nameOf).filter((line) => line.hard);
    const own = page.entry?.own && !page.here;
    if (!own && hard.length === 0 && !children) return null;
    return (
        <RowGroup>
            {own && <Line warn icon={KShield} title={t.ownTitle} sub={t.ownText(page.entry?.source ?? tr.catalog.pillOwnSource)} />}
            {hard.map((line) => (
                <Line key={line.raw[0]} warn icon={line.icon} title={line.title} sub={line.note} />
            ))}
            {children}
        </RowGroup>
    );
}

// ─── How it is called ────────────────────────────────────────

/** The word that listens in the home now, and the package whose switch it is: as the hub says, else the app that is on. */
export function listeningWord(page: Pick<PageModel, 'all' | 'packages'>): { id: string; word: string } | null {
    const told = page.packages.map(callWordOf).find((word) => word?.enabled);
    if (told || page.packages.some((item) => item.word)) return told ?? null;
    for (const entry of page.all) {
        const word = isInstalled(entry) && entry.on !== false ? wordOf(entry) : null;
        if (word) return { id: entry.id, word };
    }
    return null;
}

/** The word the home is called by without `but` (a package's own): the one that listens, else Alice at a speaker, else none. */
export function callingWord(page: Pick<PageModel, 'all' | 'packages'>, but?: string): string | null {
    const now = listeningWord(page);
    return now && now.id !== but ? now.word : onComputer() ? null : tr.wizard.alice;
}

/** «Скажите: «Алиса, включи джаз»»; on a computer without a word of its own, only the phrase. */
export const sayIt = (word: string | null, phrase: string): string => (word ? tr.wizard.sayPhrase(word, phrase) : tr.appPage.sayPhrase(phrase));
