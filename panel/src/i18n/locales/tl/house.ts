// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/house.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/house';

const words: PartialTranslation<typeof ru> = {
    blockTitle: (name: string) => `I-block si “${name}”?`,
    blockText: 'Hindi ito sasagot hangga\'t hindi mo ito pinapayagan muli.',
    blockOk: 'I-block',
    addressUnknown: 'hindi alam ang address',
    lastSeen: (address: string, ago: string) => `${address} · huling nakita ${ago}`,
    feedNoAnswer: (error: string) => `Hindi sumagot ang feed: ${error}`,
    latestInstalled: 'Naka-install na ang pinakabagong version.',
    installTitle: (version: string) => `I-install ang version ${version}?`,
    installTextStation: 'Mag-re-restart ang DuoWave, at magre-reconnect ang Speaker mag-isa.',
    installTextDevice: 'Mag-re-restart ang DuoWave, at hihintayin ito ng Panel mag-isa.',
    installTextFromComputer: 'I-install ito ng computer na tumatakbo sa Speaker: gagawa ito ng kopya ng mga setting, susubukan ang bagong version mula sa RAM at mag-re-restart ng DuoWave. Magre-reconnect ang Speaker mag-isa.',
    fromComputerStarted: 'Ini-install ng computer ang bagong version sa Speaker — mga isang minuto.',
    installOk: 'I-install',
    updates: 'Mga Update',
    version: (version: string) => `version ${version}`,
    urgent: 'Urgent na update',
    urgentText: 'Inaayos nito ang isang mahalagang bagay sa version na ito.',
    urgentAuto: 'Ii-install ito ng DuoWave mag-isa sa loob ng isang oras; pwede mo ring gawin ngayon.',
    urgentManual: 'I-install ito basta\'t magagawa mo agad.',
    availableVersion: 'May available na version: ',
    noFeed: 'Walang release feed na naka-set: hindi nagcha-check ang DuoWave ng mga update.',
    checking: 'Nagcha-check ng bagong version…',
    noNewVersions: (ago: string) => `Walang bagong version · na-check ${ago}`,
    notChecked: 'Hindi pa na-check.',
    installing: 'Ini-install. Mag-re-restart ang DuoWave at babalik sa ilang segundo.',
    trialTrying: (version: string, until: string) =>
        `Sinusubukan ang version ${version} mula sa memorya ng Speaker hanggang ${until}. Kung bumagsag ito, babalik ang Speaker sa naunang version mag-isa.`,
    trialWaiting: (version: string) =>
        `Nadaanan ng version ${version} ang trial at pumalit sa nauna: mag-re-restart ang DuoWave for a couple of seconds kapag tahimik na ang Speaker.`,
    trialStuck: (version: string, why: string) => `Tumatakbo ang version ${version} mula sa memorya pero hindi pa naka-write sa disk: ${why}`,
    trialAppsPaused: 'Naka-off ang mga App ng Speaker habang sa trial, at babalik ang mga ito mag-isa.',
    check: 'I-check',
    installingShort: 'Ini-install…',
    updateWindowTitle: (version: string) => `Nag-a-update sa ${version}`,
    updateWindowStarting: 'Sinisimulan ang download…',
    updateWindowDownloaded: (done: string, total: string) => `Na-download ${done} sa ${total} MB`,
    updateWindowDownloadedSoFar: (done: string) => `Na-download ${done} MB`,
    updateWindowInstalling: 'Ini-install ang bagong version…',
    updateWindowRestarting: 'Nag-re-restart ang DuoWave. Babalik ang Panel mag-isa.',
    updateWindowKeepOn: 'Huwag patayin ang computer at huwag isara ang DuoWave. Kapag handa na ang lahat, mag-re-restart ang App mag-isa.',
    updateWindowHide: 'Itago',
    updateWindowFailed: 'Hindi na-install ang update',
    updateWindowRetry: 'Subukan muli',
    updateWindowDone: (version: string) => `Tapos: naka-install ang version ${version}`,
    update: 'I-update',
    updateBoth: (version: string) => `I-update ang computer at ang Speaker sa ${version}`,
    installTextComputerFirst:
        'Ang sarili lang nitong version ang ibinibigay ng computer sa Speaker, at mas luma iyon. Una, mag-a-update ang DuoWave sa computer na ito — mag-re-restart ito at mabubuksan muli ang window. Tapos, mag-i-install ang computer ng bagong version sa Speaker mag-isa: gagawa ito ng kopya ng mga setting, susubukan ito mula sa RAM at mag-re-restart ng DuoWave. Wala nang kailangang pindutin.',
    computerFirstStarted: (version: string) => `Nag-a-update ang DuoWave sa computer na ito. Kapag tumakbo na ang ${version}, susunod agad ang Speaker mag-isa.`,
    followsComputer: (version: string) => `Mag-a-update ang Speaker sa ${version} pagkatapos ng computer — mag-isa, kapag tumakbo na ang bagong version sa computer.`,
    stationAhead: (station: string, computer: string) =>
        `Tumatakbo sa Speaker ang DuoWave ${station}, mas bago kaysa sa computer na ito (${computer}). I-update ang DuoWave sa computer.`,
    computerFailed: (error: string) => `Hindi na-update ng computer ang Speaker: ${error}`,
    installTextOwn: 'Mag-re-restart ang DuoWave sa computer na ito, at mabubuksan muli ang window.',
    urgentByComputer: 'Ii-install ito ng computer na tumatakbo sa Speaker mag-isa kapag online ito; pwede mo ring gawin ngayon.',
    installAlone: 'I-install nang walang computer',
    installAloneTitle: (version: string) => `I-install ang ${version} nang walang computer?`,
    installAloneText:
        'Karaniwan ang computer na tumatakbo sa Speaker ang nag-a-update nito: gumagawa ito ng kopya ng mga setting at nag-i-install ng sarili nitong version. Kung wala ito, do-download ng Speaker ang bagong version mula sa release, che-check ang signature at susubukan ito mula sa RAM — kapag bumagsag, babalik ang Speaker sa nauna. Kapag bumalik ang computer, i-update din ang DuoWave doon.',
};

export default words;
