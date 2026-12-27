// What an answer shows (docs/plans/show-in-chat.md, sections 4 and 5): one picture or one film alone stands large with
// its shape kept, a sound is a small player, anything else is the chip of a run's results. A thing that is only held
// (`passing`) is not in «Результаты»: it opens in a window over the chat, and is gone at its time.

import { useEffect, useRef, useState } from 'preact/hooks';

import { api, problemOf, type ChatLineView, type MediaLink, type ResultView } from '../api';
import type { OpenResult } from '../chat/open';
import { noteTalkChange } from '../chat/state';
import { tr } from '../i18n';
import { KPicture, KPlay, KSpot } from '../kit/icons';
import { Button } from '../kit/parts';
import { mediaSrc } from '../media/links';
import { MediaStage } from '../media/stage';
import { Sheet } from '../ui/sheet';
import { useSmallPicture } from './blob';
import { OwnFiles } from './own-file';
import { ResultChip } from './parts';
import { saveResult } from './save';
import { Whole } from './view';

/** The most a picture alone is high, px; a film too. */
const HIGH = 420;
/** The longer side asked of the gateway: twice what is drawn. */
const PIXELS = 1280;

const lookOf = (result: ResultView) => (result.kind === 'file' && result.file?.there ? result.file.look : undefined);

/** One picture or film alone is drawn large. */
export const standsLarge = (results: ResultView[]): boolean => results.length === 1 && ['picture', 'film'].includes(lookOf(results[0]) ?? '') && !!results[0].file?.small;

/** What is held goes by itself: true from its time on, also for a picture this page has already drawn. */
function useGone(until: number | undefined): boolean {
    const [gone, setGone] = useState(() => !!until && until <= Date.now());
    useEffect(() => {
        if (!until) return;
        setGone(until <= Date.now());
        // A timer holds at most 24 days; a thing is held a day.
        const timer = window.setTimeout(() => setGone(true), Math.max(0, until - Date.now()));
        return () => window.clearTimeout(timer);
    }, [until]);
    return gone;
}

/** The address of a film or a sound, asked at the press; asked once more when it closed. */
function usePlayed(result: ResultView): { link: MediaLink | null; problem: string | null; play: () => void; again: () => boolean } {
    const [link, setLink] = useState<MediaLink | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const asked = useRef(0);
    const play = () => {
        asked.current += 1;
        api.resultMedia(result.id, result.version)
            .then(setLink)
            .catch((error) => setProblem(problemOf(error)));
    };
    const again = () => {
        if (asked.current > 1) return false;
        play();
        return true;
    };
    return { link, problem, play, again };
}

/** A picture or a film's cover by its own shape, so the talk does not jump when it comes. */
function Large({ result, open, mark }: { result: ResultView; open: () => void; mark?: () => void }) {
    const t = tr.results;
    const film = lookOf(result) === 'film';
    const { url, failed } = useSmallPicture(result, result.version, PIXELS);
    const gone = useGone(result.until) || failed;
    const played = usePlayed(result);
    // A film the hub could not measure has the shape of its cover, once that is here.
    const [cover, setCover] = useState<{ wide: number; high: number } | null>(null);
    const { wide = cover?.wide ?? 4, high = cover?.high ?? 3 } = result.file ?? {};
    // A long strip stays wide enough to be pressed, and is cut.
    const shape = Math.min(4, Math.max(0.4, wide / high));
    const style = { '--shape': `${shape}`, '--high': `${HIGH}px`, ...(result.file?.wide ? { '--own': `${result.file.wide}px` } : {}) };
    if (gone && !(film && !result.until))
        return (
            <p class="k-rs-large is-gone" style={style}>
                <KPicture size={20} />
                <span>{result.passing ? t.notHeld : t.copyGone}</span>
            </p>
        );
    const under = mark && (
        <p class="k-rs-under">
            <span>{result.title}</span>
            <button type="button" class="k-tk-go" onClick={mark}>
                <KSpot size={14} />
                {tr.marks.start}
            </button>
        </p>
    );
    if (played.link)
        return (
            <>
                <div class="k-rs-large is-played" style={style}>
                    <MediaStage link={played.link} poster={url} autoPlay onStale={played.again} />
                </div>
                {under}
            </>
        );
    return (
        <>
            <button type="button" class="k-rs-large" style={style} aria-label={film ? t.playFilm(result.title) : t.open(result.title)} onClick={film ? played.play : open}>
                {url && (
                    <img
                        src={url}
                        alt={result.title}
                        draggable={false}
                        onLoad={({ currentTarget: { naturalWidth, naturalHeight } }) => !result.file?.wide && naturalWidth > 0 && setCover({ wide: naturalWidth, high: naturalHeight })}
                    />
                )}
                {film && (
                    <span class="k-rs-play" aria-hidden="true">
                        <KPlay size={28} />
                    </span>
                )}
            </button>
            {under}
            {played.problem && (
                <p class="k-small" role="alert">
                    {played.problem}
                </p>
            )}
        </>
    );
}

/** A sound: its name and a player that stands there from the press on. */
function Sound({ result, open }: { result: ResultView; open: OpenResult }) {
    const played = usePlayed(result);
    const gone = useGone(result.until);
    if (gone) return <Gone result={result} />;
    if (!played.link)
        return (
            <>
                <ResultChip result={result} open={played.problem ? open : played.play} />
                {played.problem && (
                    <p class="k-small" role="alert">
                        {played.problem}
                    </p>
                )}
            </>
        );
    return (
        <div class="k-rs-sound">
            <b>{result.title}</b>
            <audio src={mediaSrc(played.link)} controls autoPlay onError={() => played.again()} />
        </div>
    );
}

function Gone({ result }: { result: ResultView }) {
    return (
        <p class="k-rs-chip is-gone">
            <span class="k-rs-words">
                <b>{result.title}</b>
                <small>{tr.results.notHeld}</small>
            </span>
        </p>
    );
}

function Thing({ result, open }: { result: ResultView; open: OpenResult }) {
    const gone = useGone(result.until);
    if (lookOf(result) === 'sound') return <Sound result={result} open={open} />;
    return gone ? <Gone result={result} /> : <ResultChip result={result} open={open} />;
}

/** Under an answer's words: all it shows. `going`: the answer is not written yet, so nothing is marked there. */
export function ShownThings({ results, open, going }: { results: ResultView[]; open: OpenResult; going?: boolean }) {
    const [held, setHeld] = useState<ResultView | null>(null);
    if (results.length === 0) return null;
    const press = (result: ResultView): OpenResult => (id, version) => (result.passing ? setHeld(result) : open(id, version));
    return (
        <>
            {standsLarge(results) ? (
                <Large
                    result={results[0]}
                    open={() => press(results[0])(results[0].id, results[0].version < results[0].newest ? results[0].version : undefined)}
                    mark={going || results[0].passing || results[0].removed ? undefined : () => open(results[0].id, results[0].version, '1')}
                />
            ) : (
                <div class="k-rs-chips">
                    {results.map((result) => (
                        <Thing key={`${result.id}/${result.version}`} result={result} open={press(result)} />
                    ))}
                </div>
            )}
            <OwnFiles results={results} />
            {held && <HeldWindow result={held} onClose={() => setHeld(null)} />}
        </>
    );
}

/** A thing that is not kept, opened: looked at and saved, nothing else. */
function HeldWindow({ result, onClose }: { result: ResultView; onClose: () => void }) {
    const [word, setWord] = useState<string | null>(null);
    const save = () =>
        void saveResult(result)
            .then(setWord)
            .catch((error) => setWord(problemOf(error)));
    return (
        <Sheet title={result.title} about={result.private ? undefined : tr.results.heldDay} onClose={onClose} wide menu={[{ label: tr.results.save, act: save }]}>
            {word && <p role="status">{word}</p>}
            <div class={`k-rs-held is-${result.file?.look ?? result.kind}`}>
                <Whole result={result} version={result.version} opens={false} />
            </div>
        </Sheet>
    );
}

/** What a tool gave and the answer did not show: shown by a press. */
export function Unshown({ line }: { line: ChatLineView }) {
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    if (!line.unshown) return null;
    const { id, look } = line.unshown;
    const show = () => {
        setBusy(true);
        setProblem(null);
        api.lineShow(line.id, id)
            .then(() => noteTalkChange('talk.changed'))
            .catch((error) => setProblem(problemOf(error)))
            .finally(() => setBusy(false));
    };
    return (
        <div class="k-rs-unshown">
            <Button size="sm" busy={busy} onClick={show}>
                {look === 'picture' ? tr.results.showPicture : tr.results.showFile}
            </Button>
            {problem && (
                <p class="k-small" role="alert">
                    {problem}
                </p>
            )}
        </div>
    );
}
