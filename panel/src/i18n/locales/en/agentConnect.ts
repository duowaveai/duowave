// Texts: screens/agent-connect.tsx — the sheet “Connect an agent” (docs/plans/own-agent/first-version.md).
import type { Translation } from '../../types';
import type ru from '../ru/agentConnect';

const en: Translation<typeof ru> = {
    title: 'Connect an agent',
    lead: 'On this computer or in the cloud. Only its address and key are needed.',
    address: 'Agent address',
    key: 'Key',
    whereTitle: 'Where to get the address and the key',
    whereHermes:
        'In Hermes, turn on the API server: API_SERVER_ENABLED=true and a key of at least 16 characters in API_SERVER_KEY. Then run hermes gateway. The address on this computer is http://127.0.0.1:8642.',
    whereOpenclaw:
        'In OpenClaw, turn on the entry for tasks with the setting gateway.http.endpoints.chatCompletions.enabled. The key is the OpenClaw gateway token.',
    connect: 'Check and connect',
    checking: 'Checking…',
    speakTitle: 'So the agent can speak first too',
    speakPaste: 'Paste this into the agent’s settings.',
    snippetLabel: 'Lines for the agent’s settings',
    keyOnce: 'The key is shown only once.',
    boxesTitle: 'If the agent runs in a container',
    boxesLead: 'Then replace DuoWave’s address in the lines above with this one:',
    boxDocker: 'Docker',
    boxDockerLinux: 'Docker on Linux',
    boxWsl: 'WSL',
    cloudOnly: 'An agent in the cloud only answers tasks for now.',
    own: {
        name: 'Agent',
        inVm: 'The agent runs in its own Linux virtual machine. The keys stay in this Mac’s Keychain.',
        needs: (disk: string, ram: string) => `It takes about ${disk} of storage and ${ram} of memory while it runs.`,
        downloading: (done: string, total: string) => `Downloading the machine: ${done} of ${total} MB`,
        downloadingSome: (done: string) => `Downloading the machine: ${done} MB`,
        unpacking: 'Unpacking the machine',
        starting: 'Starting the agent',
        stopping: 'Stopping',
        running: 'Running on this Mac',
        off: 'Off',
        failed: 'The agent did not start.',
        retrySoon: 'Trying again soon.',
        pillFailed: 'did not start',
        progressLabel: 'The agent’s machine',
        turnOff: 'Turn off',
        retry: 'Try again',
        remove: 'Remove',
        removeTitle: 'Remove the agent from this Mac?',
        removeText: 'The agent’s machine and its files will be deleted. To run the agent later, the machine is downloaded again.',
        notesTitle: 'Delete the agent’s notes too?',
        notesText: 'These are its notes, skills and past conversations. If you keep them, the agent remembers them when you run it again.',
        notesDrop: 'Delete the notes',
        notesKeep: 'Keep the notes',
    },
};

export default en;
