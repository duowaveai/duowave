// The rows «Найти настройку» finds by name (docs/plans/settings-simple.md), page by page in the order they stand. The title
// is the same key of the dictionary as on the page, for the row is found there by its words. `words` — how else people call
// it. `deep` — it is inside «Дополнительно».

import type { can } from '../../api';
import { helpersNow } from '../../helpers';
import { ON_A_COMPUTER, severalNow } from '../../home-devices';
import { HUB, SPEAKER, THIS } from '../../home-model';
import { tr } from '../../i18n';
import { inPhoneApp } from '../../phone-app';
import { recordingSupport } from '../../recorder';
import type { PanelState } from '../../shell/context';
import { VIA } from '../../via';
import { appVoiceHere } from '../../voice/app-voice';
import { dictationShown } from '../../voice/dictation';
import { touchOn } from '../../voice/touch';
import { turboOf } from '../turbo-model';
import type { SetPageId } from './pages';

export interface SetRow {
    /** Its name in the address: `?row=<id>`. */
    id: string;
    page: SetPageId;
    /** The page inside `page` where it stands. */
    item?: string;
    deep?: boolean;
    title: () => string;
    /** Other titles it wears on its page: one part, said by what there is at home. */
    also?: () => string[];
    words?: () => string;
    /** Who sees it; nobody else finds it. */
    right?: Parameters<typeof can>[0];
    /** Only on a hub that runs there. */
    on?: 'speaker' | 'computer';
    /** Only while its page has it: a row of the app is not in a browser, ScreenWave turned off shows its switch alone. */
    here?: (panel: PanelState) => boolean;
}

/** Only Claude thinks before its first word: the row stands while a Claude model answers. */
const claudeThinks = ({ health }: PanelState): boolean =>
    [health?.brain?.profiles?.fast, health?.brain?.profiles?.smart].some((profile) => profile?.kind === 'anthropic');

/** Alice answers as before DuoWave: the character's own rows are not on the page then (screens/character.tsx). */
const ownAnswers = ({ health }: PanelState): boolean => (health?.panelMode ?? health?.mode) !== 'relay';

const hasModel = ({ health }: PanelState): boolean => !!health?.brain && health.brain.provider !== 'none';

/** This window records by itself, without the app: a browser at the hub. */
const records = (): boolean => !VIA && !inPhoneApp() && recordingSupport().ok;

/** The microphone, the key and the sounds of the computer the panel is open on: the rows of its own page. */
const ownEar = (): boolean => ON_A_COMPUTER && (appVoiceHere() || records());

/** A browser that is on no device of the home keeps them on «Разговор». */
const browserEar = (): boolean => !ON_A_COMPUTER && records();

const ownApp = (): boolean => ON_A_COMPUTER && appVoiceHere();

/** What stands in when one's own models are silent: its page names the part by what helps the home, and so does the search. */
const fallTitle = (): string => {
    const turbo = turboOf(helpersNow());
    if (!turbo) return tr.helpers.fallTitleNone;
    return turbo.builtin ? tr.helpers.fallTitleBuiltin : tr.helpers.fallTitle;
};

export const ROWS: SetRow[] = [
    // «ДиВи»
    { id: 'whoAnswers', page: 'persona', title: () => tr.setPages.divi.whoAnswers, on: 'speaker' },
    // The ready manners and the regulators they set stand in one block: the words of both find it.
    { id: 'manner', page: 'persona', title: () => tr.setPages.divi.manner, words: () => `${tr.setFind.manner} ${tr.setFind.tones}`, right: 'station.view', here: ownAnswers },
    { id: 'voice', page: 'persona', title: () => tr.setPages.speech.whoSpeaks, words: () => tr.setFind.voice, right: 'station.view' },
    { id: 'dnd', page: 'persona', title: () => tr.time.dnd, right: 'journal.view' },
    { id: 'quiet', page: 'persona', title: () => tr.time.quiet, words: () => tr.setFind.quiet, right: 'journal.view' },
    { id: 'text', page: 'persona', deep: true, title: () => tr.characters.textTitle, right: 'station.view', here: ownAnswers },
    { id: 'say', page: 'persona', deep: true, title: () => tr.say.rowTitle, right: 'station.view' },
    { id: 'word', page: 'persona', deep: true, title: () => tr.setPages.divi.otherWord, words: () => tr.setFind.word, right: 'station.view', here: ownAnswers },
    { id: 'zone', page: 'persona', deep: true, title: () => tr.time.zone, right: 'journal.view' },
    { id: 'byClock', page: 'persona', deep: true, title: () => tr.setPages.divi.byClock, words: () => tr.setFind.byClock },
    // «Мышление»
    { id: 'whoThinks', page: 'thinking', title: () => tr.setPages.whoThinks, words: () => tr.setFind.whoThinks },
    { id: 'whoDecides', page: 'thinking', title: () => tr.setPages.whoDecides },
    { id: 'accounts', page: 'thinking', title: () => tr.brain.accounts, words: () => tr.setFind.accounts },
    { id: 'spend', page: 'thinking', title: () => tr.router.spendTitle, words: () => tr.setFind.spend },
    { id: 'backup', page: 'thinking', deep: true, title: () => tr.brain.backupTitle },
    { id: 'depth', page: 'thinking', deep: true, title: () => tr.brain.depth, here: claudeThinks },
    { id: 'whereThinks', page: 'thinking', deep: true, title: () => tr.setPages.whereThinks },
    { id: 'askModel', page: 'thinking', deep: true, title: () => tr.brain.askTitle, here: hasModel },
    { id: 'aiKnows', page: 'thinking', deep: true, title: () => tr.brain.nowTitle },
    // «Память»
    { id: 'known', page: 'memory', title: () => tr.setPages.known },
    { id: 'wishes', page: 'memory', title: () => tr.recall.tabWishes },
    { id: 'atNight', page: 'memory', deep: true, title: () => tr.sleep.settingsTitle, words: () => tr.setFind.atNight },
    { id: 'nights', page: 'memory', deep: true, title: () => tr.setPages.nights },
    { id: 'inPassing', page: 'memory', deep: true, title: () => tr.recall.inPassing },
    { id: 'keepTalks', page: 'memory', deep: true, title: () => tr.recall.keepTalks },
    // «Разговор»
    { id: 'hearing', page: 'talk', title: () => tr.setPages.speech.whoHears, words: () => tr.setFind.hearing },
    { id: 'liveTalk', page: 'talk', title: () => tr.cloudSpeech.liveTitle, words: () => tr.setFind.liveTalk, right: 'connectors.view' },
    { id: 'whoDoes', page: 'talk', title: () => tr.setPages.talk.whoDoes, words: () => tr.setFind.whoDoes, on: 'speaker' },
    { id: 'call', page: 'talk', title: () => tr.setPages.talk.callTitle, words: () => tr.setFind.word },
    { id: 'micHere', page: 'talk', title: () => tr.voiceInput.inputTitle, here: browserEar },
    { id: 'keyHere', page: 'talk', title: () => tr.setPages.talk.key, words: () => tr.setFind.key, here: browserEar },
    { id: 'soundsHere', page: 'talk', title: () => tr.setPages.talk.sounds, words: () => tr.setFind.sounds, here: browserEar },
    { id: 'outputHere', page: 'talk', title: () => tr.setPages.talk.output, here: browserEar },
    { id: 'barge', page: 'talk', deep: true, title: () => tr.voiceInput.bargeTitle, here: appVoiceHere },
    { id: 'afterAnswer', page: 'talk', deep: true, title: () => tr.voiceInput.afterAnswerTitle, here: appVoiceHere },
    { id: 'stepNews', page: 'talk', deep: true, title: () => tr.voiceInput.stepNewsTitle, here: appVoiceHere },
    { id: 'programQuestions', page: 'talk', deep: true, title: () => tr.voiceInput.programQuestionsTitle, here: appVoiceHere },
    { id: 'marks', page: 'talk', deep: true, title: () => tr.voiceInput.marksTitle, here: () => appVoiceHere() || records() },
    { id: 'island', page: 'talk', deep: true, title: () => tr.setPages.talk.showIsland, here: appVoiceHere },
    { id: 'voicesApart', page: 'talk', deep: true, title: () => tr.voiceInput.voicesTitle, here: appVoiceHere },
    { id: 'echo', page: 'talk', deep: true, title: () => tr.voiceInput.echoTitle, here: appVoiceHere },
    // The page of the computer the panel is open on
    { id: 'mic', page: 'devices', item: THIS, title: () => tr.voiceInput.inputTitle, here: ownEar },
    { id: 'key', page: 'devices', item: THIS, title: () => tr.setPages.talk.key, words: () => tr.setFind.key, here: ownEar },
    { id: 'aloud', page: 'devices', item: THIS, title: () => tr.voiceInput.aloudTitle, here: ownApp },
    { id: 'sounds', page: 'devices', item: THIS, title: () => tr.setPages.talk.sounds, words: () => tr.setFind.sounds, here: ownEar },
    { id: 'output', page: 'devices', item: THIS, title: () => tr.setPages.talk.output, here: ownEar },
    { id: 'login', page: 'devices', item: THIS, title: () => tr.setMain.launchAtLogin, words: () => tr.setFind.login, here: ownApp },
    { id: 'awake', page: 'devices', item: THIS, title: () => tr.setMain.keepAwake, here: () => ON_A_COMPUTER },
    // The page of the device that is the hub: a home with one device has no «хаб» (hub-and-devices.md, rule 6)
    { id: 'hub', page: 'devices', item: HUB, title: () => tr.device.page.keeps, words: () => `${tr.setHome.placementRow} ${tr.setFind.hub}`, right: 'connectors.view', here: severalNow },
    // The page of a speaker
    { id: 'backByVoice', page: 'devices', item: SPEAKER, deep: true, title: () => tr.device.phrasesTitle, on: 'speaker', here: ownAnswers },
    { id: 'backYandex', page: 'devices', item: SPEAKER, deep: true, title: () => tr.setHome.backYandexRow, right: 'station.mode', on: 'speaker', here: ownAnswers },
    // «Агент»
    { id: 'agentMay', page: 'agent', title: () => tr.setAgent.mayTitle, words: () => tr.setFind.agentMay, on: 'computer' },
    { id: 'workFolders', page: 'agent', title: () => tr.router.foldersTitle, right: 'settings.edit', on: 'computer' },
    { id: 'folders', page: 'agent', title: () => tr.setAgent.folders, words: () => tr.folders.back, on: 'computer' },
    { id: 'takers', page: 'agent', deep: true, title: () => tr.setAgent.takersTitle, on: 'computer' },
    { id: 'takersOpen', page: 'agent', title: () => tr.setAgent.takersTitle, on: 'speaker' },
    { id: 'ownAgent', page: 'agent', deep: true, title: () => tr.setAgent.ownTitle },
    { id: 'skills', page: 'agent', deep: true, title: () => tr.setAgent.skillsTitle },
    // «Возможности»: the three pages inside it
    { id: 'dictKey', page: 'dictation', title: () => tr.dictation.keySection, words: () => tr.setFind.key },
    { id: 'dictTry', page: 'dictation', title: () => tr.dictation.trySection },
    { id: 'dictLast', page: 'dictation', title: () => tr.dictation.lastSection },
    { id: 'dictLanguage', page: 'dictation', deep: true, title: () => tr.dictation.languageTitle },
    { id: 'dictHearing', page: 'dictation', deep: true, title: () => tr.dictation.hearingTitle, words: () => tr.setFind.hearing },
    { id: 'dictMic', page: 'dictation', deep: true, title: () => tr.dictation.micTitle },
    { id: 'dictSounds', page: 'dictation', deep: true, title: () => tr.dictation.sounds },
    { id: 'dictOutput', page: 'dictation', deep: true, title: () => tr.dictation.soundOutput, also: () => [tr.dictation.sounds] },
    { id: 'dictMute', page: 'dictation', deep: true, title: () => tr.dictation.mute },
    { id: 'dictPill', page: 'dictation', deep: true, title: () => tr.dictation.pill },
    { id: 'dictCommands', page: 'dictation', deep: true, title: () => tr.dictation.commands },
    { id: 'dictTyping', page: 'dictation', deep: true, title: () => tr.dictation.typing },
    { id: 'meetNotes', page: 'meetings', title: () => tr.meetings.notesAtEnd },
    { id: 'meetSound', page: 'meetings', deep: true, title: () => tr.meetings.systemSound },
    { id: 'meetMic', page: 'meetings', deep: true, title: () => tr.meetings.micTitle },
    { id: 'meetLanguage', page: 'meetings', deep: true, title: () => tr.meetings.languageTitle },
    { id: 'meetHearing', page: 'meetings', deep: true, title: () => tr.dictation.hearingTitle, words: () => tr.setFind.hearing },
    { id: 'meetTemplate', page: 'meetings', deep: true, title: () => tr.meetings.templateTitle },
    { id: 'touchKey', page: 'touch', title: () => tr.dictation.keySection, words: () => tr.setFind.key, here: touchOn },
    { id: 'touchMay', page: 'touch', title: () => tr.touch.mayTitle, here: touchOn },
    { id: 'touchWhere', page: 'touch', deep: true, title: () => tr.touch.listenOnTitle, here: touchOn },
    { id: 'touchWho', page: 'touch', deep: true, title: () => tr.touch.whoTitle, here: touchOn },
    { id: 'touchPhones', page: 'touch', deep: true, title: () => tr.touch.phonesTitle, here: touchOn },
    { id: 'touchAloud', page: 'touch', deep: true, title: () => tr.touch.aloudTitle, here: touchOn },
    { id: 'touchNotes', page: 'touch', deep: true, title: () => tr.touch.notesTitle, here: touchOn },
    { id: 'touchSleep', page: 'touch', deep: true, title: () => tr.touch.sleepTitle, here: touchOn },
    // «Люди и доступ»
    { id: 'people', page: 'access', title: () => tr.settings.people, words: () => tr.setFind.people, right: 'users.manage' },
    { id: 'byVoice', page: 'access', title: () => tr.settings.householdVoice, right: 'users.manage' },
    { id: 'outside', page: 'access', title: () => tr.setPages.access.outside, words: () => tr.setFind.outside },
    { id: 'me', page: 'access', title: () => tr.setPages.access.me, words: () => tr.setFind.me },
    { id: 'yesFrom', page: 'access', deep: true, title: () => tr.settings.yesFrom.title, words: () => tr.setFind.yesFrom, right: 'users.manage' },
    { id: 'agentByVoice', page: 'access', deep: true, title: () => tr.settings.agentByVoice, right: 'users.manage' },
    { id: 'keys', page: 'access', deep: true, title: () => tr.setPages.access.keys, words: () => tr.setFind.keys, right: 'users.manage' },
    { id: 'links', page: 'access', deep: true, title: () => tr.bus.appLinks, right: 'plugins.manage' },
    { id: 'permissions', page: 'access', deep: true, title: () => tr.permissions.sectionTitle, on: 'computer', here: dictationShown },
    { id: 'networks', page: 'access', deep: true, title: () => tr.settings.homeNetworksTitle, words: () => tr.setFind.networks, right: 'settings.edit' },
    { id: 'changes', page: 'access', deep: true, title: () => tr.settings.history, right: 'audit.view' },
    // «Приватность»
    { id: 'away', page: 'privacy', title: () => tr.helpers.awayTitle, words: () => tr.setFind.away, right: 'connectors.view' },
    { id: 'keep', page: 'privacy', title: () => tr.journal.keepLabel, words: () => tr.setFind.keep, right: 'journal.view' },
    { id: 'history', page: 'privacy', title: () => tr.setPages.privacy.history, right: 'journal.view' },
    { id: 'vpn', page: 'privacy', title: () => tr.setPages.privacy.vpn, right: 'connectors.view' },
    { id: 'fall', page: 'privacy', deep: true, title: fallTitle, also: () => [tr.helpers.fallTitle, tr.helpers.fallTitleNone, tr.helpers.fallTitleBuiltin], right: 'connectors.view' },
    { id: 'cloudAsks', page: 'privacy', deep: true, title: () => tr.bus.cloudAsks, right: 'plugins.manage' },
    { id: 'unsupported', page: 'journal', title: () => tr.journal.unsupported, right: 'journal.view' },
    // «Вид и язык»
    { id: 'language', page: 'look', title: () => tr.setPages.look.language, words: () => tr.setFind.language },
    { id: 'themes', page: 'look', title: () => tr.shell.themeLabel, words: () => tr.setFind.themes },
    { id: 'background', page: 'look', title: () => tr.shell.backgroundLabel, words: () => tr.setFind.background },
    { id: 'lightDark', page: 'look', title: () => tr.setPages.look.mode, words: () => tr.setFind.lightDark },
    { id: 'menuApps', page: 'look', deep: true, title: () => tr.setPages.look.menu, right: 'station.view' },
    { id: 'shortcuts', page: 'look', deep: true, title: () => tr.settings.shortcutsBar },
    { id: 'firstSteps', page: 'look', deep: true, title: () => tr.onboarding.againTitle, right: 'settings.edit' },
    // «Обновления»
    { id: 'updates', page: 'updates', title: () => tr.updates.inOrder, also: () => [tr.updates.devices], words: () => tr.setFind.updates, here: () => severalNow() },
    { id: 'updateAuto', page: 'updates', deep: true, title: () => tr.updates.auto, words: () => tr.setFind.updates, right: 'system.update', on: 'speaker' },
];
