// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/onbBrain.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbBrain';

const tl: PartialTranslation<typeof ru> = {
    dwInviteAsk: 'May invitation code ka ba?',
    dwInviteLabel: 'Invitation code',
    dwInvitePlaceholder: 's_…',
    dwInviteSave: 'I-apply',
    dwInviteWhy: 'I-enter ito bago mag-sign in: ang regalo sa imbitasyon ay ibinibigay lang sa pinakaunang sign-in mo sa site.',
    dwNoCode: 'I-connect nang walang code',

    keyUnknown: 'Hindi ko makilala ang serbisyo mula sa key na ito. Idagdag ito sa “Mga Setting” → “Pag-iisip”, kung saan pwede kang pumili mismo ng serbisyo.',
    keyUnknownNote: 'Hindi ko makilala ang serbisyo mula sa key. I-enter ang address nito — gumagana ang anumang OpenAI-compatible.',
    keyUrlLabel: 'Address ng serbisyo',
    keyUrlPlaceholder: 'https://api.example.com/v1',
    keyModelLabel: 'Model',
    keyModelPlaceholder: 'Model — kung hindi tinutukoy ng serbisyo',
    keyNeedsUrl: 'I-enter ang address ng serbisyo: nagsisimula ito sa https://.',

    localAgain: 'Suriing muli',
    localFoundNote: (model: string) => `Sasagot ang ${model}, at hindi lumalabas ng bahay ang mga tanong. Pumili kami nito para sa iyo; para palitan, pumunta sa “Mga Setting” → “Pag-iisip”.`,
    localFoundBackup: (model: string, title: string) =>
        `Sasagot ang ${model}. Kapag hindi sumagot ang model sa computer na ito, pupunta ang tanong sa backup na “${title}” sa internet. Para palitan, pumunta sa “Mga Setting” → “Pag-iisip”.`,
    localFoundSmart: (model: string, title: string) =>
        `Sasagot ang ${model}; ang mahihirap na tanong ay pupunta sa “${title}” sa internet. Para palitan, pumunta sa “Mga Setting” → “Pag-iisip”.`,
    noBackup: 'Walang backup',

    step: {
        waitTitle: (name: string) => `Hinihintay ka namin sa page ng ${name}`,
        waitNote: 'Binuksan namin ito sa browser. Mag-sign in at pindutin ang “Allow”. Awtomatikong mangyayari ang lahat dito.',
        openAgain: 'Buksang muli',
        manual: 'Hindi bumalik nang mag-isa?',
        inviteSet: 'Naka-enter na ang invitation code. Darating ang regalo kasama ng sign-in.',
        thinks: (model: string) => `${model} ang nag-iisip`,
        connect: 'I-connect',
        hearingList: 'Ano ang nakikinig',
        hearCloud: 'Sa internet',
        keyOfService: (names: string) => (names ? `Kailangan ang key ng isang service: ${names}.` : 'Kailangan ang key ng isang service.'),
        serviceKey: 'Ang key ng service',
        keyUnknown: 'Hindi makita sa key na ito kung kanino ito. Ikonekta ang service sa mga setting, sa page na “Usapan”.',
        voiceList: 'Anong boses ang sasagot',
        voiceDownload: 'ma-download kapag napili',
        voicesMore: 'Nasa “Mga Setting” ang iba pang mga boses at sarili mong boses.',
        voiceDuowaveHead: 'DuoWave sa subscription',
        voiceCloudHead: 'Mula sa internet',
        voiceBy: (service: string) => `${service}, sa internet`,
        voiceCloud: 'Boses mula sa internet',
    },
};

export default tl;
