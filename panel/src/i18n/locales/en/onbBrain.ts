// Texts of the first-steps step “Who thinks” (screens/onb/brain.tsx).
import type { Translation } from '../../types';
import type ru from '../ru/onbBrain';

const en: Translation<typeof ru> = {
    dwInviteAsk: 'Have an invitation code?',
    dwInviteLabel: 'Invitation code',
    dwInvitePlaceholder: 's_…',
    dwInviteSave: 'Apply',
    dwInviteWhy: 'Enter it before signing in: the invitation gift is given only at your very first sign-in on the site.',
    dwNoCode: 'Connect without a code',

    keyUnknown: 'I can’t tell the service from this key. Add it in “Settings” → “Thinking”, where you can pick the service yourself.',
    keyUnknownNote: 'I can’t tell the service from the key. Enter its address — any OpenAI-compatible one works.',
    keyUrlLabel: 'Service address',
    keyUrlPlaceholder: 'https://api.example.com/v1',
    keyModelLabel: 'Model',
    keyModelPlaceholder: 'Model — if the service doesn’t name its own',
    keyNeedsUrl: 'Enter the service address: it starts with https://.',

    localAgain: 'Check again',
    localFoundNote: (model: string) => `${model} answers, and questions never leave home. We picked it for you; to change, go to “Settings” → “Thinking”.`,
    localFoundBackup: (model: string, title: string) =>
        `${model} answers. When the model on this computer is silent, the question goes to the backup, “${title}”, over the internet. To change, go to “Settings” → “Thinking”.`,
    localFoundSmart: (model: string, title: string) =>
        `${model} answers; hard questions go to “${title}” over the internet. To change, go to “Settings” → “Thinking”.`,
    noBackup: 'No backup',

    step: {
        waitTitle: (name: string) => `Waiting for you on the ${name} page`,
        waitNote: 'We opened it in the browser. Sign in and press «Allow». Everything here happens by itself.',
        openAgain: 'Open again',
        manual: 'Didn’t come back by itself?',
        inviteSet: 'The invite code is in. The gift comes with the sign-in.',
        thinks: (model: string) => `${model} thinks`,
        connect: 'Connect',
        hearingList: 'What listens',
        hearCloud: 'Through the internet',
        hearCloudSub: 'Needs an OpenAI or Groq key.',
        hearKey: 'OpenAI or Groq key',
        hearKeyUnknown: 'This is neither an OpenAI nor a Groq key.',
        voiceList: 'Which voice answers',
        voiceDownload: 'downloads when picked',
        voicesMore: 'More voices and your own voice are in the settings.',
        voiceCloudHead: 'From the internet',
        voiceCloudSub: 'OpenAI, through the internet',
        voiceCloud: 'A voice from the internet',
        voiceCloudKey: 'Needs an OpenAI key.',
        voiceKey: 'OpenAI key',
        voiceKeyUnknown: 'This is not an OpenAI key.',
    },
};

export default en;
