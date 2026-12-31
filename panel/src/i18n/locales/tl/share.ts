// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/share.ts (a person who checked it writes «// checked» here).
// from an app's window).

import type { PartialTranslation } from '../../types';
import type ru from '../ru/share';

const tl: PartialTranslation<typeof ru> = {
    rightsAdminOnly: 'ang mga link ng App ay pinapayagan ng may-ari',
    cannotAsk: 'hindi makatanong ang Panel',
    badSender: 'from: person o app/<id>',
    cannotShare: 'hindi maipakita ng Panel ang “Share”',
    fileNotHouse: 'dapat address ang file sa mga folder ng Home: files/…',
    nothingToSend: 'walang mai-send: kailangan ng address o text',
    cannotRecord: 'hindi makapag-record ang Panel',
    folderNotHouse: 'dapat address ang folder sa mga folder ng Home: files/…',
    recordCancelled: 'kinansela ang recording',
    recordBusy: 'may naka-on na recording',
    draftNoShare: 'hindi nagpapadala ang draft',
    draftNoFolder: 'walang sariling folder ang draft',
    draftSettings: 'sa workshop pinapalitan ang settings ng draft',
    settingsAdminOnly: 'ang mga setting ng App ay pinapalitan ng may-ari',
    title: 'I-share',
    textOnly: 'text',
    fileNotReady: (why: string) => `Hindi pa handa ang file: ${why}`,
    menuFailed: (why: string) => `Hindi bumukas ang menu: ${why}`,
    savedToVideos: (name: string) => `Na-save sa “Videos”: ${name}`,
    downloaded: 'Na-download',
    textCopied: 'Nakopya ang text',
    copyRefused: 'Hindi pinayagan ng browser na kopyahin. Piliin mo ang text at kopyahin mo mismo.',
    pageOpened: (title: string, fromApp: boolean) =>
        `Nagbukas ang page na “${title}” sa bagong tab: pumili doon ng file ${fromApp ? 'mula sa “Videos” o downloads' : 'mula sa sarili mong folder'}.`,
    sent: (title: string) => `Na-send: ${title}`,
    done: 'Tapos na',
    sendMenu: 'I-send…',
    saveToVideos: 'I-save sa “Videos”',
    download: 'I-download',
    copyText: 'Kopyahin ang text',
    sending: 'Pinapadala…',
    gatewaySendsTitle: 'Ise-send ng DuoWave',
    pagesTitle: 'Mga platform, ikaw mismo mag-a-upload ng file',
    send: 'I-send',
    openPage: 'Buksan',
    recordTitle: 'Mag-record gamit ang sarili mong boses',
    upTo: (seconds: number) => `hanggang ${seconds} s`,
    saving: 'Sine-save…',
    record: 'I-record',
    stop: (seconds: number) => `Istop · ${seconds} s`,
    cancel: 'Kanselahin',
    micToApp: 'Binubuksan ng Panel ang mikropono, hindi ito nakakarating sa window ng App. Mapupunta ang recording sa folder ng App.',
    intoFolder: (name: string) => `Mapupunta ang recording sa “${name}”.`,
    asks: (title: string) => `Humingi ng pahintulot ang “${title}” para sa`,
    once: 'Isang sagot lang, wala nang mga tanong pagkatapos. Mababago mo ito sa “Links” ng App.',
    allowAll: 'Payagan lahat',
    notNow: 'Hindi ngayon',
    leavesHouseShort: 'lumalabas ng bahay',
};

export default tl;
