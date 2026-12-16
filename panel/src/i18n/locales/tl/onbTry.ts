// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/onbTry.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbTry';

const tl: PartialTranslation<typeof ru> = {
    title: 'Subukan mong sabihin',
    howComputer: 'Sabihin mo mismo o i-tap ang isang linya — ipapakita ko kung ano ang itsura niya. Habang gumagawa ang DuoWave, pwede ka pa ring magsalita.',
    howStation: 'Sabihin mo sa Speaker — lalabas dito ang resulta, sa Desktop. I-tap ang isang linya para makita kung ano ang itsura niya.',
    wake: { station: 'ang wake word ng Speaker', computer: 'Deevi' },
    readyTitle: 'Hindi pa lahat ay handa',
    setupInstalling: (title: string, done: number, total: number) => `Ini-install pa ang ${title}: ${done} sa ${total} ang tapos.`,
    setupWakeMeanwhile: (wake: string) => `Samantala, sabihin mo ang “${wake}”.`,
    setupWordWaits: (word: string) => `Gagana ang wake word na “${word}” kapag pumili ka ng Thinking: naririnig lang ito sa mode na “Speaker + ang AI mo”.`,
    setupNoThinking: (name: string) => `Napili na ang character na “${name}”, pero Speaker muna ang sumasagpat. Magsasalita ito kapag pumili ka ng Thinking.`,
    setupVoiceAway: (name: string) => `Ang Boses ng “${name}” ay tumutugtog lang mula sa Turbo computer. Hanggang wala pa niyan, Boses ng Speaker ang gamit sa sagot.`,
    ask: (name: string, text: string) => `“${name}, ${text}”`,

    keyAlt: '⌥',
    keySpace: 'Space',
    keyBody: 'Pindutin mo nang matagal at magsalita, bitawan mo at iisipin na ng DuoWave. O gamitin ang lime na button sa dock.',
    stationChip: (name: string) => `“${name}, …”`,
    stationBody: 'Kausapin mo ang Speaker gaya ng dati. Ang natapos ay lalabas dito, sa Desktop.',

    stageLabel: 'Paano ito nangyayari',
    again: 'Ulitin',

    demos: {
        widget: { phrase: 'gumawa ng Widget ng dollar rate', kind: 'isang Widget sa isang minuto — pagkatapos ay kausapin mo ito' },
        game: { phrase: 'gumawa ng laro — isang neon snake', kind: 'isang laro mula sa description — bubuksan sa window' },
        search: { phrase: 'hanapin kung ano ang pinalalabas sa sinehan', kind: 'web search — sinasagot sa Boses at card' },
        memory: { phrase: 'tandaan: allergic si Mia sa nuts', kind: 'Alaala — shared sa lahat ng characters' },
        links: { phrase: 'ano ang tatandaan mo tungkol kay Mia?', kind: 'mga link — kung sino ang kaano-ano ng bawat isa' },
        sleep: {
            phrase: 'ano ang naisip mo overnight?',
            phraseStation: 'ano ang naisip mo overnight?',
            kind: 'sleep — sa gabi, naglilinis ang DuoWave',
        },
    },

    status: {
        hearing: 'Nakikinig…',
        busy: 'Gumagawa, pwede ka pa ring magsalita',
        done: 'Tapos na',
        thinking: 'Nag-iisip…',
        asleep: 'Natutulog · nananaginip',
        awake: 'Gising',
        station: (status: string) => `Speaker · ${status.toLowerCase()}`,
    },

    widget: {
        drawing: 'Bagong Widget · gumuguhit…',
        name: 'Dollar rate',
        kind: 'Widget',
        price: '92.40 ₽',
        change: '▲ 0.3% ngayong araw',
        euro: '€',
        euroPrice: '99.80 ₽',
        euroChange: '▼ 0.1%',
        making: 'Ginagawa ang Widget na “Dollar rate”…',
        ready: 'Tapos na. Ilagay sa Desktop?',
        toDesk: 'Sa Desktop',
        tryOn: 'Subukan',
        landed: 'Nasa Desktop na ang Widget. Ngayon ay pwede mo na itong kausapin.',
        talk: 'dagdagan ng euro at sabihin mo kung aabot sa 95 ang dollar',
        watch: 'Idinagdag ang euro. Binabantayan: sasabihin ko sa iyo kung aabot sa 95 ₽ ang dollar',
        helpTitle: 'Pwede mong kausapin ang Widget',
        help1: 'ano ang rate ngayon?',
        help1Tail: ' — sinasagot sa Boses gamit ang bagong data',
        help2: 'pakilaki',
        help2Tail: ' — ginagawa muli ang Widget: makakarating sa Desktop ang bagong version sa loob ng humigit-kumulang isang minuto',
        help3: 'ibalik sa dati',
        help3Tail: ' — ibinabalik ang dati na version',
        helpNote: 'Ina-update mismo ang rate; ang sagot sa Boses ay gumagamit ng bagong data.',
    },

    game: {
        workshop: 'Workshop · Neon snake',
        codeComment: '// field na 20×20, lumalaki ang snake mula sa pagkain',
        todo1: 'Field na 20×20 at pagkain',
        todo2: 'Control sa arrow keys',
        todo3: 'Score at best',
        todoCheck: 'Sinusuri kung gumagawa lahat…',
        name: 'Neon snake',
        score: 'Score 3 · best 12',
        keys: 'Mga arrow para sa control, space para sa pause',
        making: 'Ginagawa ang larong “Neon snake”…',
        done: 'Tapos na: nasa Apps na ang laro.',
        play: 'I-play',
    },

    search: {
        searching: 'Naghahanap sa web…',
        source1: 'city listings',
        source2: 'mga website ng sinehan',
        source3: 'mga review ng manonood',
        note: 'I-on ang web search sa Apps → Connections: Exa o Apify — o pumili ng Model na may search.',
        title: 'Ngayong pinalalabas',
        sources: '3 sources · Exa',
        film1: '“Quiet Harbour”',
        film1About: 'drama · 2 h 05 min',
        film2: '“The Star Postman”',
        film2About: 'animation · 1 h 32 min',
        film3: '“Last Ferry Out”',
        film3About: 'thriller · 1 h 58 min',
        reply: '“Tatlong film ang pinalalabas ngayon. Gusto mo bang makinig tungkol sa isa?”',
        suggest: 'Gawin itong Widget na “Listings”?',
        make: 'Gawin',
    },

    memory: {
        saved: 'Natandaan: allergic si Mia sa nuts',
        undo: 'I-undo',
        ask: 'ano ang lulutuin para sa hapunan?',
        reply: '“Pasta na may gulay at keso — walang nuts, pwede kay Mia. Ipadala ang recipe?”',
        homeTitle: 'Nakatira sa Home mo ang Alaala',
        homeBody:
            'Iniingatan at inaayos ito sa Speaker o sa computer, hindi sa cloud ng iba. Ang cloud Model ay nakakakuha lang ng kailangan para sa sagot — makikita mo ito sa window ng Alaala. Para walang matanggap kahit ano, pumili ng Model sa computer.',
        homeNote: 'Shared ang Alaala sa lahat ng characters sa Home. Kahit aling entry ay pwedeng burahin — “kalimutan mo na ang nuts”.',
    },

    links: {
        main: 'Mia · anak na babae',
        allergy: 'allergy sa nuts · bago',
        brother: 'kapatid na lalaki — si Pete',
        cat: 'pusang si Peach',
        birthday: 'kaarawan — Marso 3',
        infer: 'hula: gumigising nang 7 tuwing weekday',
        why: 'bakit: alarm sa 7:00 limang araw sunod-sunod',
        reply: '“Anak mong babae si Mia, allergic siya sa nuts. Kapatid niya si Pete, si Peach ang pusa, Marso 3 ang kaarawan niya.”',
        more: 'Mga link — kung sino ang kaano-ano ng bawat isa, kasama ang petsa. Ang purple ay hula: tanggapin o tanggihan ito sa window ng Alaala.',
    },

    sleep: {
        time: '04:00 · lahat sa Home ay tulog na',
        dream: 'Nananaginip ang DuoWave: sinusuri ang araw na lumipas.',
        row1: 'Pinagsama ang mga ulit: “Hindi kumakain ng nuts si Mia” at “May allergy si Mia”',
        row2: 'Lipat si Pete sa bagong school — sinara ang luma na may petsa',
        row3: 'Naging petsa ang “Sa Friday”: Nobyembre 21',
        row4: 'Isinulat ang buod ng araw sa diary',
        title: 'Overnight',
        where: 'Window ng Alaala',
        summary: '2 ulit ang pinagsama · 1 fact ang luma na · petsa sa halip na “sa Friday”',
        infer: 'hula: pizza night tuwing Friday',
        accept: 'Tanggapin',
        reject: 'Tanggihan',
        note: 'Naka-off ang Sleep hanggang i-on mo ito: Alaala → Mga Setting. Kahit anong pagbabago overnight ay pwedeng i-undo.',
    },

    phone: {
        widget: {
            title: 'Nasa Desktop ang Widget na “Dollar rate”',
            body: 'Pagkatapos ay kausapin mo ito: “ano ang rate ngayon?”, “dagdagan ng euro”, “pakilaki”.',
            grey: '',
        },
        game: {
            title: 'Nasa Apps ang laro',
            body: 'Bubuksan sa phone na may swipe controls. Baguhin ito — “pabilisin ang snake”.',
            grey: '',
        },
        search: {
            title: 'Isang card na “Ngayong pinalalabas”',
            body: 'Tatlong film na may genre at haba, plus sagot sa Boses.',
            grey: 'I-on ang web search sa Apps → Connections: Exa o Apify — o Model na may search.',
        },
        memory: {
            title: 'Natandaan',
            body: 'Pagkatapos, ang “ano ang lulutuin para sa hapunan?” ay makakakuha ng sagot na walang nuts.',
            grey: 'Nakatira sa Home ang Alaala, sa Speaker o computer. Ang cloud Model ay nakakakuha lang ng kailangan para sa sagot.',
        },
        links: {
            title: 'Mia — anak na babae',
            body: 'Allergy sa nuts · kapatid na si Pete · pusang si Peach · kaarawan Marso 3. Hula: gumigising nang 7 tuwing weekday.',
            grey: '',
        },
        sleep: {
            title: 'Overnight',
            body: '2 ulit ang pinagsama, 1 fact ang luma na, naging petsa ang “sa Friday”. Ang hula na “pizza night tuwing Friday” — tanggapin o tanggihan.',
            grey: 'Naka-off ang Sleep hanggang i-on mo ito: Alaala → Mga Setting.',
        },
    },
};

export default tl;
