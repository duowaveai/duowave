// The page of a calling word by itself (docs/plans/app-windows.md, stage 7): who answers to it, which word it takes the
// place of, what the microphone does. A character's own word is a part of the character's page (character.tsx); here it
// stands for whoever wants the word alone, or came to it from the filter «Слова».

import type { ComponentChildren } from 'preact';
import { useEffect, useState } from 'preact/hooks';

import type { CharactersView } from '../api';
import { api } from '../api';
import { tr } from '../i18n';
import { KPower, KRefresh, KTrash, KUser } from '../kit/icons';
import { Button, RowGroup } from '../kit/parts';
import { wordOf } from '../magicplace/called';
import { plainName } from '../magicplace/plan';
import { isInstalled, usePackageActions } from '../screens/catalog';
import { listenTo } from '../screens/call-words';
import { usePanel } from '../shell/context';
import { useAppVoice } from '../voice/app-voice';
import { onComputer } from '../voice-input';
import { AboutFold, AccessFold, LinksFold, VersionsFold } from './folds';
import type { PageModel } from './model';
import { ActRow, Beside, Call, Folds, Line, Part, Phrases, Picture } from './parts';
import { Asks, Blocked, Frame, News, RemovalNote, Warnings, besideRun, callingWord, listeningWord, type Main } from './shared';
import { splitText } from './text';

export function WordPage({ page: given, onClose, onRemoved }: { page: PageModel; onClose: () => void; onRemoved?: () => void }) {
    const t = tr.appPage;
    const panel = usePanel();
    const atSpeaker = !!given.station || !onComputer();
    // On a computer the word is heard only while its ear waits for it: the app alone is not enough.
    const ear = useAppVoice();
    const quiet = !atSpeaker && ear?.word === false;
    const deaf = given.stage === 'have' && quiet;
    // The home's word app may hear a character's word in place of its own: its own waits then.
    const gave = given.stage === 'have' && given.view?.word?.listens === false;
    const page: PageModel = deaf || gave ? { ...given, stage: 'off' } : given;
    const { entry, view, stage, first } = page;
    const actions = usePackageActions(page.changed, page.station);
    const word = wordOf({ permissions: view?.permissions ?? entry?.permissions, title: page.title, word: view?.word?.title ?? entry?.word }) ?? plainName(page.title);
    const [who, setWho] = useState<CharactersView | null>(null);
    useEffect(() => {
        let alive = true;
        void page.api
            .characters()
            .then((fresh) => alive && setWho(fresh))
            .catch(() => undefined);
        return () => {
            alive = false;
        };
    }, [page.station, panel.version]);

    // Whose word it is: the character it belongs with, else whoever answers in the home.
    const mate = (entry?.companions ?? []).map((pair) => page.all.find((item) => item.id === pair.id)).find((item) => item?.kind === 'character');
    const now = who?.characters.find((one) => one.id === who.active?.id);
    const answers = now ? plainName(now.title) : tr.wizard.alice;
    const other = quiet ? null : listeningWord(page);
    const insteadWord = other && other.id !== page.id ? other.word : null;
    const before = quiet ? null : callingWord(page, page.id);

    const update = entry?.state === 'update' && page.manage;
    const main = ((): Main | null => {
        if (!page.manage) return null;
        if (stage === 'before') return { label: tr.magicplace.install, busy: page.busy === 'install', disabled: !entry, act: () => void page.install() };
        if (stage === 'failed') return { label: t.retry, act: page.retry };
        if (stage === 'off') return { label: tr.magicplace.switchOn, busy: page.busy === 'on', act: () => void page.act('on', () => listenTo(page.station, page.id)) };
        if (update && (stage === 'update' || stage === 'broken')) return { label: tr.magicplace.update, kind: 'accent', act: page.update };
        if (stage === 'broken' && page.admin && !page.station) return { label: t.retry, busy: page.busy === 'reload', act: () => void page.act('reload', () => api.reloadPackage(page.id)) };
        return null;
    })();
    const permissions = view?.permissions ?? entry?.permissions ?? [];
    const beside = ((): ComponentChildren => {
        const going = besideRun(page, tr.wizard.sayWord(word));
        if (going) return going;
        if (stage === 'blocked') return null;
        if (stage === 'before') return page.manage ? <Asks page={page} permissions={permissions} /> : <Beside>{tr.catalog.onlyAdmin}</Beside>;
        if (stage === 'broken')
            return (
                <Beside tone="danger" title={t.notStarted}>
                    {view?.problem ?? view?.lastError?.message}
                </Beside>
            );
        if (stage === 'off') return <Beside tone="off">{before ? t.wordOffNow(before) : t.wordOffMic}</Beside>;
        if (stage === 'update') return <Beside>{t.updateFrom(view?.version ?? '', entry?.version ?? '')}</Beside>;
        return <Beside tone="ok">{atSpeaker ? t.wordStationNow(word) : t.wordComputerNow(word)}</Beside>;
    })();
    const { line, text } = splitText(view?.description || entry?.description);
    const listens = page.here && stage !== 'off' && stage !== 'run';
    const removable = page.manage && page.here && stage !== 'run' && (view?.removable ?? true);

    return (
        <Frame
            page={page}
            kind="word"
            line={line}
            main={main}
            extra={
                update && stage === 'off' ? (
                    <Button kind="outline" onClick={page.update}>
                        {tr.magicplace.update}
                    </Button>
                ) : null
            }
            beside={beside}
            onClose={onClose}
        >
            {stage === 'blocked' && <Blocked page={page} />}
            <News page={page} />
            {(first || page.more.length > 0) && stage !== 'blocked' && <Warnings page={page} permissions={first ? permissions : page.more} />}
            <Part title={t.wordTitle}>
                <RowGroup>
                    {mate ? (
                        <Line
                            picture={<Picture id={mate.id} title={mate.title} image={mate.preview?.image ? page.api.mediaPath(mate.preview.image) : null} kind="character" size={36} />}
                            title={isInstalled(mate) ? t.wordAnswers(plainName(mate.title)) : t.wordMateGone(plainName(mate.title))}
                            sub={isInstalled(mate) ? t.wordAnswersSub : t.wordMateGoneSub(answers)}
                            onClick={() => panel.go('magicplace', 'store', mate.id)}
                        />
                    ) : (
                        <Line icon={KUser} title={t.wordAnswers(answers)} sub={t.wordAnyone} />
                    )}
                    {!listens && insteadWord && <Line icon={KRefresh} title={t.wordInstead(insteadWord)} sub={atSpeaker ? t.wordInsteadStation(insteadWord) : t.wordInsteadComputer(insteadWord)} />}
                </RowGroup>
            </Part>
            <Phrases title={atSpeaker ? t.sayTitle : t.sayTitleOwn} phrases={[t.wordPhrase(word, t.wordAsk), t.wordPhrase(word, t.wordAskMore)]} />
            {text && <p class="k-ap-text">{text}</p>}
            <Folds>
                <AccessFold page={page} permissions={permissions} />
                {page.admin && view && !page.station && stage !== 'run' && <VersionsFold page={page} />}
                {page.admin && view?.enabled && !page.station && <LinksFold page={page} />}
                <AboutFold page={page} title={t.aboutWord} />
            </Folds>
            {(removable || (listens && page.manage)) && (
                <RowGroup>
                    {listens && page.manage && <ActRow icon={KPower} title={t.turnOff} disabled={!!page.busy} onClick={() => void page.switchOff()} />}
                    {removable && (
                        <ActRow
                            icon={KTrash}
                            title={t.remove}
                            danger
                            disabled={!!page.busy || !!actions.busy[page.id]}
                            onClick={() =>
                                void actions.remove(page.id, page.title, page.kind).then((gone) => {
                                    if (!gone) return;
                                    page.settled();
                                    (onRemoved ?? (entry ? undefined : onClose))?.();
                                })
                            }
                        />
                    )}
                </RowGroup>
            )}
            <RemovalNote actions={actions} id={page.id} />
        </Frame>
    );
}
