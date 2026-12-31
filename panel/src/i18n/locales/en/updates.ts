// “Updates” (docs/plans/hub-and-devices.md, stage 6): the card on top, the devices in their order, the strip over a place.
// A phrase about a device is whole for each case: `mac`, `computer`, `speaker` (device-word.ts).

const WILL: Record<number, string> = { 2: 'Two devices will be updated', 3: 'Three devices will be updated', 4: 'Four devices will be updated' };

export default {
    lead: 'Which version each device has.',

    // A new version is out. `names`: “Mac in the study and speaker “Kitchen””
    out: (version: string) => `Version ${version} is out`,
    urgent: (version: string) => `Urgent update ${version}`,
    will: (names: string, _several: boolean) => `To be updated: ${names}`,
    willCount: (n: number) => WILL[n] ?? (n === 1 ? 'One device will be updated' : `${n} devices will be updated`),
    now: (version: string) => `Now ${version}`,
    whatsNew: 'What’s new',
    whatsNewIn: (version: string) => `What’s new in ${version}`,
    whatsNewHere: 'What’s new in this version',
    all: 'Update all',
    one: 'Update',
    onlyOwner: 'Only the owner can update.',
    urgentAuto: 'It fixes something important. DuoWave will install it by itself within an hour, or you can do it now.',
    urgentManual: 'It fixes something important. Install it as soon as you can.',

    // An update goes
    goes: (version: string) => `Installing ${version}`,
    doneOf: (done: number, total: number) => `${done} of ${total}`,
    left: { mac: 'The Mac is left', computer: 'The computer is left', speaker: 'The speaker is left' },
    inTurn: 'The devices are updated one after another',

    // Nothing newer
    fresh: 'Up to date',
    version: (version: string) => `Version ${version}`,
    newest: (checked: string) => `Nothing newer. ${checked}`,
    checkedToday: (time: string) => `Checked today at ${time}`,
    checkedYesterday: (time: string) => `Checked yesterday at ${time}`,
    checkedOn: (day: string, time: string) => `Checked on ${day} at ${time}`,
    checking: 'Checking for a new version',
    check: 'Check',
    notRead: 'Could not check for new versions',
    notReadYet: 'New versions have not been checked yet',
    noFeed: 'New versions are not checked here',
    noFeedSub: 'No source for them is set.',

    // The computer sleeps
    asleep: (name: string) => `${name} is asleep`,
    speakerWaits: 'The speaker is waiting for it to update.',
    later: 'The update will start by itself once it wakes up.',
    itself: 'It will be updated once it wakes up.',
    wake: { mac: 'Wake the Mac', computer: 'Wake the computer' },
    waking: 'Waking it…',
    notWoke: { mac: 'The Mac did not wake up. The update will start by itself once it is online.', computer: 'The computer did not wake up. The update will start by itself once it is online.' },
    whenAwake: 'Update once it wakes up',
    callOff: 'Cancel',

    // It did not go in
    failed: 'The new version was not installed',
    retry: 'Try again',

    // Only by hand
    byHand: 'It cannot be installed from here. What to do is written next to the device.',

    // The devices in their order. `first`, `next`: one of several, `only`: the only one
    inOrder: 'Devices in order',
    devices: 'Devices',
    fromTo: (from: string, to: string) => `From ${from} to ${to}`,
    only: { itself: 'Will download the new version', mac: 'Will take the new version from the Mac', computer: 'Will take the new version from the computer' },
    first: { itself: 'First, will download the new version', speaker: 'First, will download the new version', mac: 'First, will take the new version from the Mac', computer: 'First, will take the new version from the computer' },
    next: { itself: 'Next, will download the new version', mac: 'Next, will take the new version from the Mac', computer: 'Next, will take the new version from the computer' },
    short: { first: 'First', firstSpeaker: 'First', next: 'Next' },
    waits: 'Waiting for its turn',
    waitsFor: { mac: 'Waiting for the Mac', computer: 'Waiting for the computer' },
    downloads: 'Downloading the new version',
    sends: { mac: 'The Mac is sending it the new version', computer: 'The computer is sending it the new version' },
    installs: 'Installing the new version',
    restarts: 'Restarting',
    tries: 'Trying the new version',
    done: 'Done',
    sleeps: 'Asleep',
    sleepsLater: 'Asleep, will be updated once it wakes up',
    unknown: 'Offline',

    // Under the list
    willRestart: 'DuoWave will restart during the update.',
    willRestartEach: 'DuoWave will restart on each device during the update.',
    keepOn: { mac: 'Do not turn off the Mac while the update is going.', computer: 'Do not turn off the computer while the update is going.' },
    goesBack: (version: string) => `If the new version does not start on the speaker, it goes back to ${version} by itself.`,
    whyFirst: { mac: 'The Mac gives the speaker its new version, so it goes first.', computer: 'The computer gives the speaker its new version, so it goes first.' },
    phoneApp: (store: string) => `The app on the phone is updated through ${store}.`,
    trialTrying: (version: string, until: string) => `The speaker is trying version ${version} until ${until}. If it does not start, the speaker goes back to the version before by itself.`,
    trialWaiting: 'The new version has passed its trial. DuoWave will restart for a couple of seconds once the speaker is silent.',
    trialStuck: (version: string, why: string) => `Version ${version} works, but was not saved on the speaker. ${why}`,
    trialAppsPaused: 'The speaker’s apps are off during the trial and will turn on by themselves.',

    // “More”: `inside` is what is in it, with commas between
    inside: { check: 'check now', auto: 'update the speaker automatically', alone: { mac: 'update it without the Mac', computer: 'update it without the computer' }, notes: 'what’s new in this version' },
    checkNow: 'Check now',
    auto: 'Update the speaker automatically',
    autoSub: { mac: 'Once the Mac is updated, it gives the new version to the speaker by itself', computer: 'Once the computer is updated, it gives the new version to the speaker by itself' },
    alone: { mac: 'Update the speaker without the Mac', computer: 'Update the speaker without the computer' },
    aloneSub: 'It will download the new version itself',
    aloneTitle: { mac: 'Update the speaker without the Mac?', computer: 'Update the speaker without the computer?' },
    aloneText: {
        mac: 'Usually the Mac gives the speaker its new version. Without it the speaker downloads the version itself, checks its signature and tries it. If the new version does not start, the speaker goes back to the one before. Once the Mac is online, update DuoWave on it too.',
        computer: 'Usually the computer gives the speaker its new version. Without it the speaker downloads the version itself, checks its signature and tries it. If the new version does not start, the speaker goes back to the one before. Once the computer is online, update DuoWave on it too.',
    },

    // The strip over a place
    strip: 'New version of DuoWave',
    about: (name: string, what: string) => `${name}. ${what}`,
    open: 'Details',
    hide: 'Hide until the next version',
};
