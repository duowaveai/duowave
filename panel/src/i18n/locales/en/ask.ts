// Texts: screens/ask.tsx — «Спросить ИИ», a test talk with the model and the tools of the MCP servers.
import type { Translation } from '../../types';
import type ru from '../ru/ask';

const en: Translation<typeof ru> = {
    title: 'Ask the AI',
    aboutStation: 'The same model and tools as the speaker, only without it.',
    aboutComputer: 'The same conversation as by voice, only as text and with all connected servers.',
    metaModel: 'model',
    meta: (model: string, provider: string, tools: number) => `${model}${provider ? ` · ${provider}` : ''} · MCP tools: ${tools}`,
    unreachable: 'DuoWave does not answer. Try again.',
    questionLabel: 'Question',
    placeholder: 'For example: what do we have today in Todoist?',
    ask: 'Ask',
    restart: 'Start over',
    introStation:
        'Ask what you would ask the speaker: the model answers in words and, if needed, calls tools of the connected servers. Commands to the speaker itself are not run here.',
    introComputer:
        'Ask what you would ask by voice: the model answers in words and, if needed, calls tools of the connected servers. It is the same conversation as the “Say” button.',
    firstWord: (seconds: string) => `First word in ${seconds} s`,
    outsideText: 'text from the internet',
    waitingServer: 'Waiting for the server',
};

export default en;
