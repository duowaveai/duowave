// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/routes.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/routes';

const tl: PartialTranslation<typeof ru> = {
    whoAnswers: 'Sino ang sumasagot',
    pillOwn: 'atin',
    pillOwnYandex: 'atin + Speaker',
    pillYandex: 'Speaker',
    pillYandexOwn: 'Speaker + atin',
    pillOff: 'off',
    noteOwn: 'ang ating code lang ang sumasagot',
    noteOwnYandex: 'atino muna, at sasagutin ng Speaker ang hindi nito alam',
    noteYandex: 'ibinibigay nang buo sa Speaker',
    noteOff: 'wala: mapupunta ang request sa “Hindi pa suportado”',
    musicOwn: 'ang folder mong “Musika” at ang mga app ng musika lang',
    musicOwnYandex: 'ang folder mong “Musika” muna, at patutugtugin ng Speaker ang wala roon',
    musicFolder: 'Folder na “Musika”',
    musicEmpty: 'Wala pang laman. Ilagay dito ang mga kanta mo',
    musicAlso: {
        mac: (name: string) => `Pinapatugtog din ang folder na “Musika” sa Mac na “${name}”`,
        computer: (name: string) => `Pinapatugtog din ang folder na “Musika” sa computer na “${name}”`,
    },
    waitingGateway: 'Hinihintay ang Hub…',
    search: 'Maghanap',
    searchLabel: 'Maghanap ng mga kakayahan',
    changeSuffix: ', palitan',
    served: (mine: number, yandex: number) => `sa atin ${mine}, sa Speaker ${yandex}`,
    noRequests: 'wala pang mga request',
    noOwnImplementation: 'walang sariling implementation',
    nothingFound: 'Walang nahanap.',
    relayNote: '“Speaker” ang mode ngayon: magiging epektibo ito sa “Speaker + ang iyong AI” at “Ang iyong AI”. ',
    ownNote: '“Ang iyong AI” ang mode ngayon: lalaktawan ang mga hakbang na “Speaker”, at sa “Speaker + ang iyong AI” gumagana ulit ang mga ito gaya ng dati. ',
    mayEditNote: 'I-tap ang isang row para piliin kung sino ang sumasagot. Agad na epektibo ang pagpili, walang restart. ',
    adminOnlyNote: 'Ang may-ari lang ang pwedeng pumili kung sino ang sumasagot. ',
    envDefault: 'Ang ROUTES sa .env ang default pa rin para sa bagong database.',
    envChanged: ' Ang mga pagbabago mula sa Panel ang nakalagay ngayon. ',
    envIsDefault: ' Ang default ang nakalagay ngayon. ',
    count: (n: number) => `${n} ${plural(n, { one: 'kakayahan', other: 'mga kakayahan' })}.`,
    sheetLabel: (title: string) => `Sino ang sumasagot: ${title}`,
    close: 'Isara',
    withoutYandexInOwn: 'Hindi sumasagot ang Speaker sa “Ang iyong AI”.',
    willBecome: (to: string, from: string) => `Magiging “${to}” sa halip na “${from}”`,
    applying: 'Ina-apply…',
    apply: 'I-apply',
    cancel: 'Kanselahin',
    adminOnly: 'Ang may-ari lang ang pwedeng pumili kung sino ang sumasagot.',
};

export default tl;
