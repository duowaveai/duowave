// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/updates.ts (a person who checked it writes «// checked» here).
// A phrase about a device is whole for each case: `mac`, `computer`, `speaker` (device-word.ts).

const WILL: Record<number, string> = { 2: 'Ia-update ang dalawang device', 3: 'Ia-update ang tatlong device', 4: 'Ia-update ang apat na device' };

export default {
    lead: 'Aling version ang nasa bawat device.',

    // A new version is out. `names`: “Mac in the study and speaker “Kitchen””
    out: (version: string) => `Lumabas na ang version ${version}`,
    urgent: (version: string) => `Urgent na update ${version}`,
    will: (names: string, _several: boolean) => `Ia-update: ${names}`,
    willCount: (n: number) => WILL[n] ?? (n === 1 ? 'Ia-update ang isang device' : `Ia-update ang ${n} device`),
    now: (version: string) => `Naka-install ngayon: ${version}`,
    whatsNew: 'Ano ang bago',
    whatsNewIn: (version: string) => `Ano ang bago sa ${version}`,
    whatsNewHere: 'Ano ang bago sa version na ito',
    all: 'I-update lahat',
    one: 'I-update',
    onlyOwner: 'Ang may-ari lang ang pwedeng mag-update.',
    urgentAuto: 'May inaayos itong mahalaga. Kusa itong ii-install ng DuoWave sa loob ng isang oras, o pwede mo na itong gawin ngayon.',
    urgentManual: 'May inaayos itong mahalaga. I-install ito sa lalong madaling panahon.',

    // An update goes
    goes: (version: string) => `Ini-install ang ${version}`,
    doneOf: (done: number, total: number) => `${done} sa ${total}`,
    left: { mac: 'Mac na lang ang natitira', computer: 'Computer na lang ang natitira', speaker: 'Speaker na lang ang natitira' },
    inTurn: 'Isa-isang ina-update ang mga device',

    // Everything is fresh
    fresh: 'Up to date na ang lahat',
    version: (version: string) => `Version ${version}`,
    newest: (checked: string) => `Walang mas bago. ${checked}`,
    checkedToday: (time: string) => `Na-check ngayong araw nang ${time}`,
    checkedYesterday: (time: string) => `Na-check kahapon nang ${time}`,
    checkedOn: (day: string, time: string) => `Na-check noong ${day} nang ${time}`,
    checking: 'Tinitingnan kung may bagong version',
    check: 'I-check',
    notRead: 'Hindi ma-check kung may bagong version',
    notReadYet: 'Hindi pa natitingnan kung may bagong version',
    noFeed: 'Hindi chine-check dito kung may bagong version',
    noFeedSub: 'Hindi nakatakda kung saan ito kukunin.',

    // The computer sleeps
    asleep: (name: string) => `Natutulog ang ${name}`,
    speakerWaits: 'Hinihintay ito ng speaker para makapag-update.',
    later: 'Kusang magsisimula ang update paggising nito.',
    itself: 'Mag-a-update ito paggising nito.',
    wake: { mac: 'Gisingin ang Mac', computer: 'Gisingin ang computer' },
    waking: 'Ginigising…',
    notWoke: { mac: 'Hindi nagising ang Mac. Kusang magsisimula ang update kapag online na ito.', computer: 'Hindi nagising ang computer. Kusang magsisimula ang update kapag online na ito.' },
    whenAwake: 'I-update paggising nito',
    callOff: 'Kanselahin',

    // It did not go in
    failed: 'Hindi na-install ang bagong version',
    retry: 'Subukan ulit',

    // Only by hand
    byHand: 'Hindi ito mai-install mula rito. Nakasulat sa tabi ng device kung ano ang dapat gawin.',

    // The devices in their order. `first`, `next`: one of several, `only`: the only one
    inOrder: 'Mga device ayon sa pagkakasunod',
    devices: 'Mga device',
    fromTo: (from: string, to: string) => `Mula ${from} papuntang ${to}`,
    only: { itself: 'Ida-download ang bagong version', mac: 'Kukunin ang bagong version mula sa Mac', computer: 'Kukunin ang bagong version mula sa computer' },
    first: { itself: 'Una, ida-download ang bagong version', speaker: 'Una, ida-download ang bagong version', mac: 'Una, kukunin ang bagong version mula sa Mac', computer: 'Una, kukunin ang bagong version mula sa computer' },
    next: { itself: 'Susunod, ida-download ang bagong version', mac: 'Susunod, kukunin ang bagong version mula sa Mac', computer: 'Susunod, kukunin ang bagong version mula sa computer' },
    short: { first: 'Una', firstSpeaker: 'Una', next: 'Susunod' },
    waits: 'Naghihintay ng turn nito',
    waitsFor: { mac: 'Hinihintay ang Mac', computer: 'Hinihintay ang computer' },
    downloads: 'Dina-download ang bagong version',
    sends: { mac: 'Ipinapadala ng Mac sa speaker ang bagong version', computer: 'Ipinapadala ng computer sa speaker ang bagong version' },
    installs: 'Ini-install ang bagong version',
    restarts: 'Nagre-restart',
    tries: 'Sinusubukan ang bagong version',
    done: 'Tapos na',
    sleeps: 'Natutulog',
    sleepsLater: 'Natutulog, mag-a-update paggising nito',
    unknown: 'Offline',

    // Under the list
    willRestart: 'Magre-restart ang DuoWave habang nag-a-update.',
    willRestartEach: 'Magre-restart ang DuoWave sa bawat device habang nag-a-update.',
    keepOn: { mac: 'Huwag i-off ang Mac habang nag-a-update.', computer: 'Huwag i-off ang computer habang nag-a-update.' },
    goesBack: (version: string) => `Kung hindi mag-start ang bagong version sa speaker, kusang babalik ang speaker sa ${version}.`,
    whyFirst: { mac: 'Ang Mac ang nagbibigay ng bagong version sa speaker, kaya ito ang una.', computer: 'Ang computer ang nagbibigay ng bagong version sa speaker, kaya ito ang una.' },
    phoneApp: (store: string) => `Sa ${store} ina-update ang app sa phone.`,
    trialTrying: (version: string, until: string) => `Sinusubukan ng speaker ang version ${version} hanggang ${until}. Kung hindi mag-start ang version na ito, kusang babalik ang speaker sa dati.`,
    trialWaiting: 'Pumasa sa pagsubok ang bagong version. Magre-restart ang DuoWave nang ilang segundo kapag tahimik na ang speaker.',
    trialStuck: (version: string, why: string) => `Gumagana ang version ${version}, pero hindi ito na-save sa speaker. ${why}`,
    trialAppsPaused: 'Naka-off ang mga app ng speaker habang may pagsubok, at kusang mag-o-on ang mga ito pagkatapos.',

    // “More”: `inside` is what is in it, with commas between
    inside: { check: 'i-check ngayon', auto: 'awtomatikong i-update ang speaker', alone: { mac: 'i-update ang speaker nang wala ang Mac', computer: 'i-update ang speaker nang wala ang computer' }, notes: 'ano ang bago sa version na ito' },
    checkNow: 'I-check ngayon',
    auto: 'Awtomatikong i-update ang speaker',
    autoSub: { mac: 'Kapag na-update na ang Mac, ito na mismo ang magbibigay ng bagong version sa speaker', computer: 'Kapag na-update na ang computer, ito na mismo ang magbibigay ng bagong version sa speaker' },
    alone: { mac: 'I-update ang speaker nang wala ang Mac', computer: 'I-update ang speaker nang wala ang computer' },
    aloneSub: 'Ang speaker mismo ang magda-download ng bagong version',
    aloneTitle: { mac: 'I-update ang speaker nang wala ang Mac?', computer: 'I-update ang speaker nang wala ang computer?' },
    aloneText: {
        mac: 'Karaniwan, ang Mac ang nagbibigay ng bagong version sa speaker. Kapag wala ang Mac, ang speaker mismo ang magda-download ng version, titingin sa signature nito at susubok nito. Kung hindi mag-start ang bagong version, babalik ang speaker sa dati. Kapag online na ang Mac, i-update din ang DuoWave doon.',
        computer: 'Karaniwan, ang computer ang nagbibigay ng bagong version sa speaker. Kapag wala ang computer, ang speaker mismo ang magda-download ng version, titingin sa signature nito at susubok nito. Kung hindi mag-start ang bagong version, babalik ang speaker sa dati. Kapag online na ang computer, i-update din ang DuoWave doon.',
    },

    // The strip over a place
    strip: 'Bagong version ng DuoWave',
    about: (name: string, what: string) => `${name}. ${what}`,
    open: 'Detalye',
    hide: 'Itago hanggang sa susunod na version',
};
