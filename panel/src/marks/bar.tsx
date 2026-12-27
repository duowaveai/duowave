// What stands over the line while marks are made or looked at: how many wait with «Отправить все», one looked at with
// what became of it, and in the line the second or the spot the words are about.

import { useEffect, useState } from 'preact/hooks';

import { tr } from '../i18n';
import { KClose, KList, KSpot } from '../kit/icons';
import { Button } from '../kit/parts';
import type { Seconds } from './kinds/layer';
import { clock, type Draft, type MarkOfResult } from './model';
import { answerWords } from './words';

/** «24 отметки в 2 файлах», and the press that sends them all. */
export function MarksBar({ drafts, busy, open, onList, onSend }: { drafts: Draft[]; busy: boolean; open?: boolean; onList: () => void; onSend: () => void }) {
    const t = tr.marks;
    if (drafts.length === 0) return null;
    const files = new Set(drafts.map((draft) => draft.result)).size;
    return (
        <div class="k-mk-basket">
            <button type="button" class="k-mk-count" aria-expanded={open} onClick={onList}>
                <KList size={18} />
                <div>
                    <b>{t.count(drafts.length)}</b>
                    {files > 1 && <span>{t.inFiles(files)}</span>}
                </div>
            </button>
            <Button size="sm" kind="dark" busy={busy} onClick={onSend}>
                {drafts.length > 1 ? t.sendAll : t.send}
            </Button>
        </div>
    );
}

/**
 * A sent mark looked at: its words, what was said of it, the two versions to compare, and for a question its ready
 * answers. `seen`: the version on the screen.
 */
export function LookedCard({ mark, seen, answered, onVersion, onAnswer, onClose }: { mark: MarkOfResult; seen: number; answered?: string; onVersion: (version: number) => void; onAnswer: (words: string) => void; onClose: () => void }) {
    const t = tr.marks;
    const [whole, setWhole] = useState(false);
    const later = mark.now?.version;
    const compares = later !== undefined && later !== mark.version;
    const asks = mark.state === 'asks';
    const side = (version: number, title: string) => (
        <button type="button" aria-pressed={seen === version} onClick={() => onVersion(version)}>
            {title}
        </button>
    );
    return (
        <div class="k-mk-card">
            <div class="k-mk-card-t">
                <button type="button" class={`k-mk-card-w${whole ? ' is-whole' : ''}`} aria-expanded={whole} onClick={() => setWhole(!whole)}>
                    <b>{`${mark.n}. ${mark.words}`}</b>
                    <small>{answerWords(mark)}</small>
                </button>
                <button type="button" class="k-mk-x" aria-label={tr.common.close} title={tr.common.close} onClick={onClose}>
                    <KClose size={16} />
                </button>
            </div>
            {(compares || (asks && !!mark.options?.length)) && (
                <div class="k-mk-card-a">
                    {compares && (
                        <div class="k-mk-sides" role="group" aria-label={t.compare}>
                            {side(mark.version, t.was)}
                            {side(later, t.became)}
                        </div>
                    )}
                    {asks &&
                        mark.options?.map((option) => (
                            <button key={option} type="button" class={`k-tk-go${option === answered ? ' is-on' : ''}`} aria-pressed={option === answered} onClick={() => onAnswer(option)}>
                                {option}
                            </button>
                        ))}
                </div>
            )}
        </div>
    );
}

/** The number of the one whose words stand in the line. */
export const LeadNumber = ({ n, now }: { n: number; now?: boolean }) => <span class={`k-mk-left${now ? ' is-now' : ''}`}>{n}</span>;

/** What the words are about while there is no number: the second of a film, a spot, or all of it. A press changes it. */
export function LeadPlace({ seconds, place, whole, onPress }: { seconds?: Seconds; place?: string; whole: boolean; onPress: () => void }) {
    const t = tr.marks;
    const [at, setAt] = useState(seconds?.at ?? 0);
    useEffect(() => {
        if (!seconds) return;
        const hear = () => setAt(Math.floor(seconds.at));
        hear();
        seconds.hear.add(hear);
        return () => void seconds.hear.delete(hear);
    }, [seconds]);
    if (seconds)
        return (
            <button type="button" class="k-mk-when" aria-pressed={whole} aria-label={t.secondOrWhole} title={t.secondOrWhole} onClick={onPress}>
                {whole ? t.all : (place ?? clock(at))}
            </button>
        );
    return place === undefined ? (
        <span class="k-mk-left" aria-hidden="true">
            <KSpot size={18} />
        </span>
    ) : (
        <button type="button" class="k-mk-when is-spot" aria-label={t.unpick} title={t.unpick} onClick={onPress}>
            <KSpot size={16} />
            <KClose size={12} />
        </button>
    );
}
