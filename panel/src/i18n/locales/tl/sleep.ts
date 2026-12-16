// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/sleep.ts (a person who checked it writes «// checked» here).
import { formatList, plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/sleep';

const conversations = (n: number) => `${n} ${plural(n, { one: 'usapan', other: 'usapan' })}`;

const words: PartialTranslation<typeof ru> = {
    nightManual: (day: string, time: string) => `Manual na tulog · ${day}, ${time}`,
    nightAt: (day: string) => `Gabi ng ${day}`,
    running: 'Tumatakbo…',
    rolledBack: 'Na-rollback na. Binalik lahat ng ginawa nito.',
    didNothing: 'Walang ginawa.',
    stateDone: 'tapos',
    stateNothing: 'walang Trabaho',
    stateWaiting: 'naghihintay',
    stateFailed: 'nabigo',
    orderMerge: (said: string) => `Pinagsama ang doble: ${said}`,
    orderClose: (said: string) => `Hindi na ganoon: ${said}`,
    orderPast: (said: string) => `Inilipat sa history: ${said}`,
    orderDate: (said: string) => `Petsa sa halip na “bukas”: ${said}`,
    orderAlias: (summary: string) => `Ibang pangalan: ${summary}`,
    orderImportance: (said: string) => `Muling kinuenta ang importansya: ${said}`,
    orderRewrite: (said: string) => `Sinulat muli: ${said}`,
    quote: (text: string) => `“${text}”`,
    diary: (name: string, day: string) => `Diary: ${name} · ${day}`,
    homeSummary: (day: string) => `Buod ng araw para sa Home · ${day}`,

    offTitle: 'Naka-off ang reflection',
    offAbout:
        'I-on ito, at sa gabi pag-iisipan ng Alaala ang mga usapan ng araw: pagsasamahin ang mga doble, isasara ang luma at susulatin ang buod ng araw. Sa umaga, andito ang report, at pwedeng i-undo ang anumang pagbabago.',
    turnOn: 'I-on',
    nights: 'Mga Gabi',
    sleeping: 'Natutulog…',
    runNow: 'Patakbuhin ang tulog ngayon',
    sleepAt: (time: string, owner: string) => `Nagsisimula ang tulog nang ${time} sa orasan ni ${owner}, kung may Trabaho ang bahaging naka-on.`,
    sleepingNow: 'Natutulog ngayon.',
    pendingList: (n: number) => `Hinihintay ang reflection: ${conversations(n)}.`,
    pickModel: 'Piliin ang Model ng Alaala',
    reading: 'Binabasa…',
    noNights: 'Wala pang gabi. Ang gabi walang usapan ay dumaraan nang walang Trabaho.',
    unfinished: 'hindi tapos',

    nightTitle: 'Gabi',
    rollbackTitle: 'I-rollback ang gabi?',
    rollbackText: (parts: string[]) =>
        parts.length === 0
            ? 'Babalik sa dati lahat ng ginawa ngayong gabi, at ang nabasa ng gabi, babasahin muli ng susunod na gabi.'
            : parts.length === 1
              ? `Babalik sa dati lahat ng ginawa ng bahaging tulog na “${parts[0]}” ngayong gabi, at ang nabasa nito, babasahin muli ng susunod na gabi.`
              : `Babalik sa dati lahat ng ginawa ng mga bahaging tulog na ${formatList(parts.map((part) => `“${part}”`))} ngayong gabi, at ang nabasa nila, babasahin muli ng susunod na gabi.`,
    rollbackOk: 'I-rollback',
    undone: 'na-undo',
    undo: 'I-undo',
    span: (from: string, to: string) => `${from}–${to}`,
    spanSince: (from: string) => `mula ${from}`,
    headManual: (day: string) => `Manual na tulog, ${day}`,
    headNight: (day: string) => `Gabi ng ${day}`,
    runningSpan: (span: string) => `Tumatakbo ${span}`,
    attempts: (n: number) => `mga attempt: ${n}`,
    thought: (n: number) => `naisip na: ${conversations(n)}`,
    rollBackNight: 'I-rollback ang gabi',
    rolledBackAt: (time: string) =>
        `Na-rollback ang gabi nang ${time}. Binalik lahat ng ginawa nito, at ang nabasa ng gabi, babasahin muli ng susunod na gabi.`,
    parts: 'Mga bahagi ng tulog',
    partsRunning: 'Gumagana pa ang mga bahagi ng tulog…',
    partsSilent: 'Walang sinabi ang mga bahagi ng tulog.',
    orderGroup: (n: number) => `Ayos · ${n}`,
    lessonsGroup: (n: number) => `Mga Aral ng Trabaho · ${n}`,
    lessonsAbout: 'Ginagamit ang aral sa mga Trabaho ng folder kapag tinanggap na. Ang tinanggihan ay hindi na muling iiralok.',
    lessonAccept: 'Tanggapin',
    lessonReject: 'Tanggihan',
    lessonWaits: 'naghihintay ng desisyon',
    lessonAccepted: 'tinanggap',
    lessonRejected: 'tinanggihan',
    lessonClosed: 'hindi na ganoon',
    lessonNoFolder: 'wala na ang folder',
    notesGroup: (n: number) => `Mga Buod ng Araw · ${n}`,
    summaryOrDiary: 'Buod o diary',
    nextStep: 'Ang mga konklusyon, aral ng mga karakter at plano para bukas ay darating sa susunod na hakbang ng reflection.',

    cloudTitle: 'Mag-isip sa cloud?',
    cloudText: (title: string) => `Pupunta sa ${title} ang mga usapang iniisip ng Alaala. Ang Model sa bahay ay hindi nito kailangan.`,
    cloudOk: 'Payagan',
    brainName: 'ang Model ng mga sagot',
    nowThinking: (title: string, model: string, where: string) => `${title}, ${model}, ang nag-iisip ngayon ${where}`,
    whereCloud: 'sa cloud. Pupunta doon ang naiisip nito.',
    whereHome: 'sa bahay. Walang lumalabas.',
    noHomeModel: 'Walang Model sa bahay, kaya naghihintay ang Alaala. Pumili ng pang-cloud sa listahan o magdagdag ng sa bahay.',
    noBrainModel: 'Walang piniling Model sa page na “Model”, kaya naghihintay ang Alaala.',
    modelGone: 'Wala na ang Model na ito sa page na “Model”, kaya naghihintay ang Alaala. Pumili ng iba.',
    modelTitle: 'Model ng Alaala',
    modelAbout:
        'Nag-iisip para sa Alaala: ang reflection sa gabi, at pagkatapos ang pagbabalik sa mga usapan. Pinipili ito nang hiwalay sa Model ng mga sagot, sa bahay o sa cloud.',
    addHomeModel: 'Idinadagdag ang Model sa bahay sa page na “Model”: Ollama o LM Studio sa computer na ito.',
    optionHome: 'Sarili, sa bahay',
    optionHomeIs: (title: string, model: string) => `Sarili, sa bahay: ${title}, ${model}`,
    optionBrain: 'Pareho sa mga sagot',
    optionBrainIs: (title: string, model: string) => `Pareho sa mga sagot: ${title}, ${model}`,
    optionModel: (title: string, model: string) => `${title}, ${model}`,
    groupHome: 'Sa bahay',
    groupCloud: 'Sa cloud',
    notInBrain: (model: string) => `${model}: wala sa page na “Model”`,

    settingsTitle: 'Tulog at reflection',
    waitingHere: 'Hinihintay nito ang Model ng Alaala. Pinipili iyon sa itaas, sa “Paano ito nakakaalala”.',
    thinkerUsing: (title: string, model: string, cloud: boolean) =>
        `Ang Model ng Alaala na ${title}, ${model}, ang nag-iisip ${cloud ? 'sa cloud' : 'sa bahay'}.`,
    sleepLabel: 'Tulog',
    sleepAbout: (owner: string, zone: string | null) =>
        `Sa gabi, sa tahimik na oras sa orasan ni ${owner}${zone ? ` (${zone})` : ''}, kung may Trabaho ang bahaging naka-on.`,
    sleepTimeLabel: 'Oras ng tulog',
    runNowTitle: 'Tulog ngayon',
    runNowAbout: 'Patakbuhin ang tulog nang hindi hinihintay ang gabi.',
    runShort: 'Patakbuhin',
    reflection: 'Reflection',
    reflectionDefault: 'Naka-off by default.',
    reflectionAbout:
        'Sa gabi, iniisip nito ang mga usapan ng araw. Sa umaga, nasa “Overnight” ang report, pwedeng i-undo ang anumang pagbabago, at i-rollback ang buong gabi.',
    partOrder: 'Ayos',
    partOrderAbout:
        'Pinagsasama ang mga doble, sinasara ang luma, iniuugnay ang ibang pangalan, pinapalitan ang “bukas” ng petsa, inililipat ang nakaraan sa history at muling kinukulta ang importansya.',
    partDay: 'Buod ng araw',
    partDayAbout: 'Sumusulat ng maikling buod para sa Home at entry sa diary ng karakter na nagsalita, sa boses nito.',
    workLessons: 'Mga Aral ng Trabaho',
    workLessonsDefault: 'Naka-off by default.',
    workLessonsAbout:
        'Sa gabi, binabasa nito ang nangyari sa mga folder ng Trabaho sa maghapon at nag-aalok ng mga aral: paano pinapatakbo ang tests dito, saan ang bitag, ano ang itinama ng tao. Sa umaga, tinatanggap o tinatanggihan ang mga ito sa “Overnight”.',
    senseLessons: 'Natututo ang Sense',
    senseLessonsDefault: 'Naka-off by default.',
    senseLessonsAbout:
        'Sa gabi, tinitingnan nito sa event log kung saan mo itinama ang Sense at ang window ng usapan, at nag-aalok ng mga halimbawa at pagbabago ng threshold. Tinatanggap ang mga ito sa Mga Setting → Sense.',
    senseGroup: (n: number) => `Natututo ang Sense · ${n}`,
    senseAbout: 'Ginagamit ang natagpuan lamang kapag tinanggap sa Mga Setting → Sense (o kapag naka-on doon ang “I-apply mag-isa”).',
    senseStates: {
        proposed: 'naghihintay ng desisyon',
        applied: 'ginagamit',
        rejected: 'tinanggihan',
        removed: 'tinanggal',
        reset: 'binalik sa dati',
        rolled_back: 'na-rollback',
        gone: 'hindi na iniingatan',
    },
    senseWindow: 'window',
    nextStepShort: 'Ang mga konklusyon, aral ng mga karakter at plano para bukas ay darating sa susunod na hakbang.',
};

export default words;
