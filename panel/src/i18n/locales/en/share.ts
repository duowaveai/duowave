// Texts: frame/share.tsx — the «Share», «Record in your own voice» and «Allow all» sheets (from any panel screen and
// from an app's window).

import type { Translation } from '../../types';
import type ru from '../ru/share';

const en: Translation<typeof ru> = {
    rightsAdminOnly: 'an app’s links are allowed by the admin',
    cannotAsk: 'the panel cannot ask',
    badSender: 'from: person or app/<id>',
    cannotShare: 'the panel cannot show “Share”',
    fileNotHouse: 'the file must be an address in the home folders: files/…',
    nothingToSend: 'nothing to send: address or text is needed',
    cannotRecord: 'the panel cannot record',
    folderNotHouse: 'the folder must be an address in the home folders: files/…',
    recordCancelled: 'recording cancelled',
    recordBusy: 'a recording is already on',
    draftNoShare: 'a draft does not send',
    draftNoFolder: 'a draft has no folder of its own',
    draftSettings: 'a draft’s settings are changed in the workshop',
    settingsAdminOnly: 'an app’s settings are changed by the admin',
    title: 'Share',
    textOnly: 'text',
    fileNotReady: (why: string) => `The file is not ready: ${why}`,
    menuFailed: (why: string) => `The menu did not open: ${why}`,
    savedToVideos: (name: string) => `Saved to “Videos”: ${name}`,
    downloaded: 'Downloaded',
    textCopied: 'Text copied',
    copyRefused: 'The browser did not let it copy. Select the text and copy it yourself.',
    pageOpened: (title: string, fromApp: boolean) =>
        `The “${title}” page opened in a new tab: choose the file there ${fromApp ? 'from “Videos” or downloads' : 'from your folder'}.`,
    sent: (title: string) => `Sent: ${title}`,
    done: 'Done',
    sendMenu: 'Send…',
    saveToVideos: 'Save to “Videos”',
    download: 'Download',
    copyText: 'Copy text',
    sending: 'Sending…',
    gatewaySendsTitle: 'DuoWave sends',
    pagesTitle: 'Platforms, upload the file yourself',
    send: 'Send',
    openPage: 'Open',
    recordTitle: 'Record in your own voice',
    upTo: (seconds: number) => `up to ${seconds} s`,
    saving: 'Saving…',
    record: 'Record',
    stop: (seconds: number) => `Stop · ${seconds} s`,
    cancel: 'Cancel',
    micToApp: 'The panel opens the microphone, the app’s window never gets it. The recording goes into the app’s folder.',
    intoFolder: (name: string) => `The recording goes into “${name}”.`,
    asks: (title: string) => `“${title}” asks for`,
    once: 'Answer once, then no more questions. You can change it in the app’s “Links”.',
    allowAll: 'Allow all',
    notNow: 'Not now',
    leavesHouseShort: 'leaves the house',
};

export default en;
