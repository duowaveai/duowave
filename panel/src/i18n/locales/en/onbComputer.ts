// First steps on one's own computer without a speaker: start, microphone, your AI, the first phrase, the agent on a Mac,
// AI tools.
import type { Translation } from '../../types';
import type ru from '../ru/onbComputer';

const en: Translation<typeof ru> = {
    mic: {
        check: 'Check',
        stop: 'Stop',
        idle: 'Press Check and say a few words.',
        listening: 'I hear you. Say something. The bar shows how well you are heard.',
        heard: 'You are heard well. Nothing is recorded anywhere.',
        level: 'Sound level',
        unavailable: 'The microphone is not available here.',
        output: 'Speakers',
        outputSystem: 'As in the system',
        listen: 'Listen',
        chimed: 'No chime? Pick other speakers.',
    },
    hello: {
        listening: 'Listening…',
        keyOwn: 'Your own',
        keyPress: 'Press the keys…',
        atTalk: 'for talking',
        atDictation: 'for dictation',
        atTalkHint: 'Talking holds this key',
        atDictationHint: 'Dictation holds this key',
        heard: 'Heard',
        thought: 'Thought',
        said: 'Said',
        pendingHeard: 'Recognizing…',
        pendingThought: 'Thinking…',
        pendingSaid: 'Voicing the answer…',
        seconds: (ms: number) => `${(ms / 1000).toFixed(1)} s`,
        allGood: 'Everything works. Say something else or watch the examples.',
        textOnly: 'The answer came as text: the voice is not ready yet.',
        notReady: 'While this gets ready, you can go on.',
    },
    tools: {
        looking: 'Looking for tools on this computer…',
        pluginRun: 'Run them',
        pluginCancel: 'Not now',
        pluginRunning: 'Running…',
        pluginByHand: 'Run them yourself in a terminal:',
        pluginElsewhere: (path: string) => `Claude Code already knows another DuoWave plugin, from the folder ${path}. Remove it in a terminal with claude plugin uninstall duowave@duowave-local and claude plugin marketplace remove duowave-local, then install this one.`,
        copy: 'Copy',
        copied: 'Copied',
    },
};

export default en;
