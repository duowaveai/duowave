// Who recognizes the speech and who speaks for all devices (docs/plans/hub-and-devices.md, rule 4 and stage 5; boards
// `ATalk`, `ADivi`, `AHear`, `AVoice`): a row that names who does it now, with its button, and the window behind the button.
// The window has a group for each one who can: a computer of the home, a cloud, Yandex or the speaker itself. One press
// chooses the model or the voice and gives the work to the one it stands under, from any device. A search and filters stand
// over a long list (speech-find.tsx), and what they find takes the place of the groups.

import { useEffect, useState } from 'preact/hooks';

import { api, can, problemOf } from '../api';
import type { CloudPart, CloudSpeechView, PartNow } from '../api';
import { readHelpers } from '../helpers';
import { tr } from '../i18n';
import { KUser, KWarn, KWave } from '../kit/icons';
import { More } from '../kit/more';
import { Button, Note, Row, Tile, Toggle } from '../kit/parts';
import { usePanel } from '../shell/context';
import { Sheet, WinSection } from '../ui/sheet';
import { asksOwner, plainName, showVoiceWaiting, useVoiceWaiting } from '../voice/pending-voice';
import { sentence } from '../voice/talk-key';
import { cloudVoice } from './cloud-services';
import { CloudSpeechWindow } from './cloud-speech';
import { languageName, useLocalAsr } from './local-asr';
import { OwnVoiceWindow } from './models';
import { Where } from './set/where';
import { AlsoRow, FindBar, Found, useFind } from './speech-find';
import { CloudGroup, ComputerGroup, NoComputer, SpeakerGroup } from './speech-groups';
import { Done } from './speech-parts';
import { type Who, giveTo, toldOf, useWho } from './speech-who';
import { useVariants } from './variants';
import { CharacterVoiceRow, PartProblem } from './voice-home';
import { KSound } from './voice-icons';
import { VoiceProviders } from './voice-providers';
import '../kit/areas/set-voice.css';

/** The clouds set up at the hub, read only where a cloud's voice is to be named. */
function useCloud(on: boolean): CloudSpeechView | null {
    const version = usePanel().version;
    const [view, setView] = useState<CloudSpeechView | null>(null);
    useEffect(() => {
        if (!on) return;
        let alive = true;
        api.cloudSpeech().then(
            (fresh) => alive && setView(fresh),
            () => undefined,
        );
        return () => {
            alive = false;
        };
    }, [on, version]);
    return on ? view : null;
}

/** Who does the part now: «Мак в кабинете, модель GigaAM v4 RNNT», «Ксения, озвучивает Мак в кабинете». */
function useNow(part: CloudPart, { now, doer, several }: Who): string {
    const s = tr.setPages.speech;
    const cloud = useCloud(part === 'voice' && now?.by === 'cloud');
    if (!now) return '';
    if (now.by === 'none') return s.none;
    if (now.by === 'yandex') return part === 'hearing' ? s.yandex : s.voiceBySpeaker(tr.setVoice.aliceVoice);
    if (now.by === 'cloud') {
        const voice = cloud && cloudVoice(cloud);
        const name = now.name ?? sentence(tr.helpers.whereCloud(''));
        return voice ? s.voiceBy(voice, name) : s.online(name);
    }
    const told = toldOf(doer?.helper, part);
    const name = doer?.name ?? now.name ?? tr.one.thisComputer;
    if (!told) return sentence(name);
    if (!several) return s.offline(told.title);
    return part === 'hearing' ? tr.device.page.byModel(sentence(name), told.title) : s.voiceBy(told.title, name);
}

/**
 * «Кто распознаёт речь» of «Разговор», «Голос» of «ДиВи». When not the one a person chose does it, the row says why; a part
 * of the hub's own computer that is not ready says so right under it. `inCall`: the line of the live talk, whose model
 * answers in a call instead.
 */
export function SpeechRow({ part, inCall }: { part: CloudPart; inCall?: string }) {
    const s = tr.setPages.speech;
    const p = tr.device.page;
    const panel = usePanel();
    const who = useWho(part);
    const variants = useVariants(!who.onSpeaker);
    const view = variants.view;
    const now = useNow(part, who);
    const [local] = useLocalAsr();
    const [open, setOpen] = useState<'window' | 'key' | null>(null);
    /** Why the cloud was refused: no service has a key yet. The window says it, with the services to connect. */
    const [asked, setAsked] = useState<string | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const hearing = part === 'hearing';
    const title = hearing ? s.whoHears : s.whoSpeaks;
    const nobody = who.now?.by === 'none';
    // One that is on its way, or does not work, is chosen already: nobody does the work, and still there is what to change.
    const bare = nobody && (!view || view[part].state === 'missing');
    const label = hearing ? (bare ? p.chooseModel : p.changeModel) : bare ? p.chooseVoice : p.changeVoice;
    const toCloud = async () => {
        // DuoWave's cloud by subscription: where the sound goes is said in the window, before the press.
        if (view?.duowave?.[part]) return setOpen('window');
        try {
            await giveTo(part, 'cloud', who.onSpeaker);
            variants.reread();
        } catch (error) {
            setAsked(problemOf(error));
            setOpen('window');
        }
    };
    const fix = (what: NonNullable<PartNow['fix']>) => {
        setProblem(null);
        if (what === 'brain' || what === 'duowave') return panel.go('settings', 'thinking');
        if (what === 'key') return setOpen('key');
        if (what === 'windows') return void api.openWindowsSecurity().catch(() => undefined);
        if (what === 'cloud') return void toCloud();
        if (what === 'retry')
            return void api
                .restartServer(hearing ? 'asr' : 'tts')
                .then(variants.reread)
                .catch((error) => setProblem(problemOf(error)));
        setOpen('window');
    };
    // Its state is the hub's own computer's: while another one does the work, there is nothing to mend here. One that only
    // stands in for it goes on till the hub's own is there.
    const state = view?.[part].state;
    const standsIn = !!who.now && !who.now.first;
    const mends = !!view && (!who.now || who.doer?.id === 'self' || who.now.by === 'cloud' || nobody || (standsIn && state === 'preparing'));
    // The line under the row says more than the hub's «не отвечает».
    const told = mends && (state === 'preparing' || state === 'failed');
    const why = standsIn && !told && who.now?.why ? sentence(who.now.why) : undefined;
    // A voice that did not come, or lacks the memory, waits for the owner: the question has a window of its own.
    const waits = useVoiceWaiting()?.pending;
    const asks = !hearing && asksOwner(waits) ? waits : undefined;
    return (
        <>
            <div class="k-row k-work">
                <Tile>{hearing ? <KWave size={16} /> : <KSound size={16} />}</Tile>
                <span class="k-row-main">
                    <span class="k-row-t">{title}</span>
                    <span class="k-row-s">{[now, why].filter(Boolean).join('. ')}</span>
                    {inCall && <span class="k-row-s">{inCall}</span>}
                </span>
                {can('station.view') && who.now && (
                    <span class="k-work-act">
                        <Button size="sm" aria-label={s.changeOf(title)} onClick={() => setOpen('window')}>
                            {can('models.manage') && can('connectors.manage') ? label : tr.common.open}
                        </Button>
                    </span>
                )}
            </div>
            {asks ? (
                <Row
                    icon={
                        <Tile>
                            <KWarn size={16} />
                        </Tile>
                    }
                    title={tr.voiceHome.waitPill(plainName(asks.title))}
                    onClick={showVoiceWaiting}
                />
            ) : (
                mends && <PartProblem part={part} now={view[part]} onFix={fix} />
            )}
            {hearing && local?.language && local.needs && (
                <Row
                    icon={
                        <Tile>
                            <KWarn size={16} />
                        </Tile>
                    }
                    title={tr.setVoice.languageNeeds(languageName(local.language))}
                    sub={tr.setVoice.languageNeedsSub}
                    onClick={() => setOpen('window')}
                />
            )}
            {problem && <Note tone="danger">{problem}</Note>}
            {open === 'window' && (
                <SpeechWindow
                    part={part}
                    asked={asked}
                    onClose={() => {
                        setAsked(null);
                        setOpen(null);
                        // A voice started again in the window is on its way: the row says so at once.
                        variants.reread();
                    }}
                />
            )}
            {open === 'key' && <CloudSpeechWindow part={part} onClose={() => setOpen(null)} onChanged={variants.reread} />}
        </>
    );
}

/** The window «Кто распознаёт речь» or «Голос ДиВи». `asked`: why a cloud could not be given the work before it opened. */
export function SpeechWindow({ part, asked, onClose }: { part: CloudPart; asked?: string | null; onClose: () => void }) {
    const s = tr.setPages.speech;
    const who = useWho(part);
    const variants = useVariants(!who.onSpeaker);
    const find = useFind(part, who);
    const [problem, setProblem] = useState<string | null>(null);
    const hearing = part === 'hearing';
    const changed = () => {
        void readHelpers(true);
        variants.reread();
    };
    const asks = { part, who, onProblem: setProblem, onChanged: changed };
    return (
        <Sheet
            title={hearing ? s.whoHears : s.voiceWindow}
            about={hearing ? s.hearingAbout : s.voiceAbout}
            meta={<Where at="all" />}
            icon={hearing ? <KWave size={20} /> : <KSound size={20} />}
            onClose={onClose}
            footer={<Done onClose={onClose} />}
        >
            {asked && <Note tone="warn">{asked}</Note>}
            <FindBar find={find} />
            {find.on ? (
                <Found find={find} who={who} onChanged={changed} />
            ) : (
                <>
                    <div class="k-speech-groups" role="radiogroup" aria-label={hearing ? s.whoHears : s.voiceWindow}>
                        {who.computers.map((doer) => (
                            <ComputerGroup key={doer.id} part={part} who={who} doer={doer} />
                        ))}
                        {who.computers.length === 0 && <NoComputer part={part} />}
                        <CloudGroup {...asks} />
                        <SpeakerGroup {...asks} />
                    </div>
                    {problem && <Note tone="danger">{problem}</Note>}
                    <AlsoRow find={find} onChanged={changed} />
                    {hearing ? <MoreHearing variants={variants} onProblem={setProblem} onChanged={changed} /> : <MoreVoice who={who} onChanged={changed} />}
                </>
            )}
        </Sheet>
    );
}

/** The fold of the hearing: the cloud that hears while the hub's own model comes down, and an address of one's own. */
function MoreHearing({ variants, onProblem, onChanged }: { variants: ReturnType<typeof useVariants>; onProblem: (text: string | null) => void; onChanged: () => void }) {
    const s = tr.setPages.speech;
    const [address, setAddress] = useState(false);
    const [busy, setBusy] = useState(false);
    const bridge = variants.view?.bridge;
    const offered = !!bridge && (bridge.possible || bridge.on);
    const turn = async (on: boolean) => {
        setBusy(true);
        onProblem(null);
        try {
            variants.set(await api.setVariant({ bridge: on }));
        } catch (error) {
            onProblem(problemOf(error));
        } finally {
            setBusy(false);
        }
    };
    return (
        <More id="speech-hearing" inside={offered ? s.moreHearingBridge : s.moreHearing}>
            <WinSection group>
                {offered && (
                    <Row
                        title={tr.setVoice.bridge}
                        sub={bridge.on ? tr.variants.bridgeOn : undefined}
                        end={<Toggle checked={bridge.on} label={tr.setVoice.bridge} disabled={busy || !can('models.manage')} onChange={(on) => void turn(on)} />}
                    />
                )}
                <Row title={tr.cloudSpeech.custom} sub={s.addressSub} onClick={() => setAddress(true)} />
            </WinSection>
            {address && <CloudSpeechWindow part="hearing" start="custom" onClose={() => setAddress(false)} onChanged={onChanged} />}
        </More>
    );
}

/** The fold of the voice: one's own, the character's, an address, and the voices for programs. */
function MoreVoice({ who, onChanged }: { who: Who; onChanged: () => void }) {
    const s = tr.setPages.speech;
    const [open, setOpen] = useState<'own' | 'address' | null>(null);
    // A voice of one's own is made at a computer: the hub's, or this one.
    const maker = who.computers.find((doer) => doer.at === 'hub' || doer.at === 'own');
    return (
        <More id="speech-voice" inside={s.moreVoice}>
            <WinSection group>
                {maker && (
                    <Row
                        icon={
                            <Tile>
                                <KUser size={16} />
                            </Tile>
                        }
                        title={tr.voiceLab.ownVoice}
                        sub={tr.voiceHome.ownRowSub}
                        onClick={() => setOpen('own')}
                    />
                )}
                <CharacterVoiceRow />
                <Row title={tr.cloudSpeech.custom} sub={s.addressSub} onClick={() => setOpen('address')} />
            </WinSection>
            <VoiceProviders />
            {open === 'own' && maker?.at && <OwnVoiceWindow at={maker.at} taken={() => giveTo('voice', maker.id, who.onSpeaker)} onClose={() => setOpen(null)} />}
            {open === 'address' && <CloudSpeechWindow part="voice" start="custom" onClose={() => setOpen(null)} onChanged={onChanged} />}
        </More>
    );
}
