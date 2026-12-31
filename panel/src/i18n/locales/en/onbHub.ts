// The one onboarding's texts (docs/plans/simpler-hub.md, stage 6).

import type { Translation } from '../../types';
import type ru from '../ru/onbHub';

const en: Translation<typeof ru> = {
    machine: {
        ram: (gb: number) => `${gb} GB RAM`,
        laptop: 'laptop',
        weak: 'weak for models on itself',
    },
    speaker: {
        alice: 'Alice',
        callNote: 'Each word on the speaker takes 8–14 MB of RAM.',
    },
    mind: {
        why: {
            parakeet: 'understands 25 European languages and runs fast on this computer',
            parakeet__mac: 'understands 25 European languages and runs fast on this Mac',
            whisperTurbo: 'understands almost every language and runs well on this computer',
            whisperTurbo__mac: 'understands almost every language and runs well on this Mac',
            gigaam: 'understands Russian best and spares RAM',
            whisperSmall: 'light: it does not load a weak computer',
            whisperSmall__mac: 'light: it does not load a weak Mac',
            piper: 'sounds natural and runs on the processor',
            alba: 'this language has no voice of its own yet, an English one speaks',
        },
    },
    agentStep: {
        loadMb: (done: string, total: string) => `${done} of ${total} MB`,
    },
    more: {
        phoneTitle: 'Phone',
        phoneLead: 'The panel and the talk from a phone. Point the camera at the code.',
        phoneQr: 'Show the code',
        phoneNext: 'Code for the phone',
        speakerTitle: 'Speaker',
        speakerLead: 'A Yandex Station hears and answers in the room.',
        speakerMac: 'The Mac will ask for local network access: that is how DuoWave finds the speaker.',
        speakerRoot: 'The speaker must have root and SSH.',
        speakerGuide: 'How to get root',
        speakerOpen: 'Find a speaker',
        speakerNext: 'Finding the speaker',
        speakerDone: 'Connected',
        turboLead: 'A mini-PC, a Mac mini or another computer takes on the heavy work: speech, models and agents.',
        turboOpen: 'Add a Turbo',
        turboWait: 'Its 6-digit code will show here. Waiting for the computer to ask.',
        turboJoined: (name: string) => (name ? `«${name}» is connected` : 'The Turbo is connected'),
        turboNext: 'Second computer',
        wordDownloads: (size: string) => `Downloads ${size}`,
        deviceTitle: 'A DuoWave device',
        deviceLead: 'A round fob with a screen, home to Deevi, who listens and answers. And watches, earbuds and anything with a microphone.',
        soon: 'Soon',
        again: 'Open',
        done: 'Done',
    },
    done: {
        dictationOff: 'off',
        notChosen: 'not chosen',
    },
};

export default en;
