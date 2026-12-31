// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/onbHub.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbHub';

const tl: PartialTranslation<typeof ru> = {
    machine: {
        ram: (gb: number) => `${gb} GB RAM`,
        laptop: 'laptop',
        weak: 'mahina para sa mga Model sa sarili nitong computer',
    },
    speaker: {
        alice: 'Alice',
        callNote: 'Bawat salita sa Speaker ay kumukuha ng 8–14 MB ng RAM.',
    },
    mind: {
        why: {
            parakeet: 'nakauunawa sa 25 European na wika at mabilis tumakbo sa computer na ito',
            parakeet__mac: 'nakauunawa sa 25 European na wika at mabilis tumakbo sa Mac na ito',
            whisperTurbo: 'nakauunawa sa halos lahat ng wika at maayos tumakbo sa computer na ito',
            whisperTurbo__mac: 'nakauunawa sa halos lahat ng wika at maayos tumakbo sa Mac na ito',
            gigaam: 'pinakamagaling umunawa sa Russian at tipid sa RAM',
            whisperSmall: 'magaan: hindi nilalagyan ng mabigat na load ang mahinang computer',
            whisperSmall__mac: 'magaan: hindi nilalagyan ng mabigat na load ang mahinang Mac',
            piper: 'natural ang tunog at tumatakbo sa processor',
            alba: 'wala pang sariling boses ang wika na ito, boses sa English ang nagsasalita',
        },
    },
    agentStep: {
        loadMb: (done: string, total: string) => `${done} sa ${total} MB`,
    },
    more: {
        phoneTitle: 'Phone',
        phoneLead: 'Ang Panel at usapan mula sa phone. Itutok ang camera sa code.',
        phoneQr: 'Ipakita ang code',
        phoneNext: 'Code para sa phone',
        speakerTitle: 'Speaker',
        speakerLead: 'Nakakarinig at sumasagot sa kwarto ang Yandex Station.',
        speakerMac: 'Hihingin ng Mac ang access sa local network: ganito makikita ng DuoWave ang Speaker.',
        speakerRoot: 'Dapat may root at SSH ang Speaker.',
        speakerGuide: 'Paano makakuha ng root',
        speakerOpen: 'Maghanap ng Speaker',
        speakerNext: 'Paghahanap ng Speaker',
        speakerDone: 'Naka-connect',
        turboLead: 'Isang mini-PC, Mac mini o ibang computer ang kukuha ng mabigat na trabaho: boses, mga model at mga Agent.',
        turboOpen: 'Magdagdag ng Turbo',
        turboWait: 'Lalabas dito ang 6-digit na code nito. Hinihintay namin mag-request ang computer.',
        turboJoined: (name: string) => (name ? `Naka-connect ang «${name}»` : 'Naka-connect na ang Turbo'),
        turboNext: 'Pangalawang computer',
        wordDownloads: (size: string) => `Ida-download ang ${size}`,
        deviceTitle: 'Isang device ng DuoWave',
        deviceLead: 'Isang bilog na fob na may screen: dito nakatira si Deevi, na nakikinig at sumasagot. At relo rin, earbuds at kahit ano na may mikropono.',
        soon: 'Malapit na',
        again: 'Buksan',
        done: 'Tapos na',
    },
    done: {
        dictationOff: 'naka-off',
        notChosen: 'hindi napili',
    },
};

export default tl;
