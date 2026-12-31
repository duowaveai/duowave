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
        looking__mac: 'Looking for tools on this Mac…',
        pluginRun: 'Run them',
        pluginCancel: 'Not now',
        pluginRunning: 'Running…',
        pluginByHand: 'Run them yourself in a terminal:',
        pluginMoves: 'Claude Code is connected to another DuoWave on this computer now. The commands below move it here.',
        pluginMoves__mac: 'Claude Code is connected to another DuoWave on this Mac now. The commands below move it here.',
        copy: 'Copy',
        copied: 'Copied',
    },
};

export default en;
