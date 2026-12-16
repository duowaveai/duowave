// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/onbTry.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbTry';

const es: PartialTranslation<typeof ru> = {
    title: 'Prueba a decir',
    howComputer: 'Dilo tú o toca una línea: te mostraré cómo se ve. Mientras DuoWave trabaja, puedes seguir hablando.',
    howStation: 'Dilo al altavoz: el resultado aparece aquí, en el inicio. Toca una línea para ver cómo se ve.',
    wake: { station: 'la palabra del altavoz', computer: 'Deevi' },
    readyTitle: 'Todavía no todo está listo',
    setupInstalling: (title: string, done: number, total: number) => `${title} todavía se está instalando: ${done} de ${total} listos.`,
    setupWakeMeanwhile: (wake: string) => `Mientras tanto, di «${wake}».`,
    setupWordWaits: (word: string) => `La palabra «${word}» empieza a funcionar cuando eliges Pensamiento: solo se oye en el modo «Altavoz + tu IA».`,
    setupNoThinking: (name: string) => `El personaje «${name}» está elegido, pero por ahora responde el altavoz. Hablará cuando eliges Pensamiento.`,
    setupVoiceAway: (name: string) => `La voz de «${name}» suena solo desde un ordenador Turbo. Hasta que haya uno, las respuestas usan la voz del altavoz.`,
    ask: (name: string, text: string) => `«${name}, ${text}»`,

    keyAlt: '⌥',
    keySpace: 'Espacio',
    keyBody: 'Mantén pulsado y habla, suelta y DuoWave piensa. O usa el botón lima del dock.',
    stationChip: (name: string) => `«${name}, …»`,
    stationBody: 'Habla con el altavoz como de costumbre. Lo que se haga aparece aquí, en el inicio.',

    stageLabel: 'Cómo ocurre',
    again: 'Otra vez',

    demos: {
        widget: { phrase: 'haz un widget con el tipo de cambio del dólar', kind: 'un widget en un minuto, y luego hablas con él' },
        game: { phrase: 'haz un juego: una serpiente neón', kind: 'un juego a partir de una descripción; se abre en una ventana' },
        search: { phrase: 'busca qué hay en el cine', kind: 'búsqueda web: responde con voz y una tarjeta' },
        memory: { phrase: 'recuerda: Mia es alérgica a los frutos secos', kind: 'memoria: la comparten todos los personajes' },
        links: { phrase: '¿qué recuerdas de Mia?', kind: 'conexiones: quién es quién para quién' },
        sleep: {
            phrase: '¿qué averiguaste durante la noche?',
            phraseStation: '¿qué averiguaste durante la noche?',
            kind: 'sueño: por la noche DuoWave ordena todo',
        },
    },

    status: {
        hearing: 'Escuchando…',
        busy: 'Trabajando, puedes seguir hablando',
        done: 'Listo',
        thinking: 'Pensando…',
        asleep: 'Durmiendo · soñando',
        awake: 'Despierto',
        station: (status: string) => `Altavoz · ${status.toLowerCase()}`,
    },

    widget: {
        drawing: 'Nuevo widget · dibujando…',
        name: 'Tipo de cambio del dólar',
        kind: 'widget',
        price: '92,40 ₽',
        change: '▲ 0,3 % hoy',
        euro: '€',
        euroPrice: '99,80 ₽',
        euroChange: '▼ 0,1 %',
        making: 'Haciendo el widget «Tipo de cambio del dólar»…',
        ready: 'Listo. ¿Lo pongo en el inicio?',
        toDesk: 'Al inicio',
        tryOn: 'Probar',
        landed: 'El widget está en el inicio. Ahora puedes hablar con él.',
        talk: 'añade el euro y avísame si el dólar pasa de 95',
        watch: 'Añadí el euro. Atento: te aviso si el dólar pasa de 95 ₽',
        helpTitle: 'Puedes hablar con el widget',
        help1: '¿cuál es el tipo de cambio ahora?',
        help1Tail: ' — responde con voz con datos recientes',
        help2: 'hazlo más grande',
        help2Tail: ' — rehace el widget: la nueva versión aparece en el inicio en un minuto aproximadamente',
        help3: 'déjalo como estaba',
        help3Tail: ' — devuelve la versión anterior',
        helpNote: 'El tipo de cambio se actualiza solo; la respuesta por voz usa datos recientes.',
    },

    game: {
        workshop: 'Taller · Serpiente neón',
        codeComment: '// campo 20×20, la serpiente crece con la comida',
        todo1: 'Campo 20×20 y comida',
        todo2: 'Controles con flechas',
        todo3: 'Puntos y récord',
        todoCheck: 'Comprobando que todo funciona…',
        name: 'Serpiente neón',
        score: 'Puntos 3 · récord 12',
        keys: 'Flechas para moverte, espacio para pausar',
        making: 'Haciendo el juego «Serpiente neón»…',
        done: 'Listo: el juego está en Apps.',
        play: 'Jugar',
    },

    search: {
        searching: 'Buscando en la web…',
        source1: 'cartelera de la ciudad',
        source2: 'sitios de cines',
        source3: 'reseñas del público',
        note: 'Activa la búsqueda web en Apps → Conexiones: Exa o Apify, o elige un modelo con búsqueda.',
        title: 'Ahora en el cine',
        sources: '3 fuentes · Exa',
        film1: '«Puerto tranquilo»',
        film1About: 'drama · 2 h 05 min',
        film2: '«El cartero de las estrellas»',
        film2About: 'animación · 1 h 32 min',
        film3: '«El último ferri»',
        film3About: 'thriller · 1 h 58 min',
        reply: '«Ahora se proyectan tres películas. ¿Te cuento sobre alguna?»',
        suggest: '¿Hago con esto un widget «Cartelera»?',
        make: 'Hacer',
    },

    memory: {
        saved: 'Recordado: Mia es alérgica a los frutos secos',
        undo: 'Deshacer',
        ask: '¿qué cocino para cenar?',
        reply: '«Pasta con verduras y queso, sin frutos secos, así Mia puede comer. ¿Te envío la receta?»',
        homeTitle: 'La memoria vive en tu hogar',
        homeBody:
            'Se guarda y se ordena en el altavoz o en el ordenador, no en la nube de otro. Al modelo en la nube solo llega lo que necesita para responder; puedes verlo en la ventana de Memoria. Para que no llegue nada, elige un modelo en el ordenador.',
        homeNote: 'La memoria la comparten todos los personajes del hogar. Cualquier entrada se puede borrar: «olvida los frutos secos».',
    },

    links: {
        main: 'Mia · hija',
        allergy: 'alergia a los frutos secos · nuevo',
        brother: 'hermano — Pete',
        cat: 'gata Peach',
        birthday: 'cumpleaños — 3 de marzo',
        infer: 'suposición: entre semana se levanta a las 7',
        why: 'por qué: alarma a las 7:00 cinco días seguidos',
        reply: '«Mia es tu hija y es alérgica a los frutos secos. Su hermano es Pete, la gata es Peach y su cumpleaños es el 3 de marzo.»',
        more: 'Conexiones: quién es quién para quién, con fechas. Lo morado es una suposición: acéptala o recházala en la ventana de Memoria.',
    },

    sleep: {
        time: '04:00 · en casa todos duermen',
        dream: 'DuoWave está soñando: repasa el día.',
        row1: 'Fusioné repeticiones: «Mia no come frutos secos» y «Mia tiene alergia»',
        row2: 'Pete cambió de escuela; cerré la anterior con una fecha',
        row3: '«El viernes» se convirtió en una fecha: 21 de noviembre',
        row4: 'Escribí el resumen del día en el diario',
        title: 'Durante la noche',
        where: 'ventana de Memoria',
        summary: '2 repeticiones fusionadas · 1 dato obsoleto · una fecha en vez de «el viernes»',
        infer: 'suposición: los viernes es noche de pizza',
        accept: 'Aceptar',
        reject: 'Rechazar',
        note: 'El sueño sigue apagado hasta que lo enciendas: Memoria → Ajustes. Cualquier cambio nocturno se puede deshacer.',
    },

    phone: {
        widget: {
            title: 'El widget «Tipo de cambio del dólar» está en el inicio',
            body: 'Luego hablas con él: «¿cuál es el tipo de cambio ahora?», «añade el euro», «hazlo más grande».',
            grey: '',
        },
        game: {
            title: 'El juego está en Apps',
            body: 'Se abre en el teléfono con controles de deslizamiento. Para cambiarlo: «haz la serpiente más rápida».',
            grey: '',
        },
        search: {
            title: 'Una tarjeta «Ahora en el cine»',
            body: 'Tres películas con género y duración, más una respuesta por voz.',
            grey: 'Activa la búsqueda web en Apps → Conexiones: Exa o Apify, o un modelo con búsqueda.',
        },
        memory: {
            title: 'Recordado',
            body: 'Luego, «¿qué cocino para cenar?» recibe una respuesta sin frutos secos.',
            grey: 'La memoria vive en el hogar, en el altavoz o en el ordenador. Al modelo en la nube solo llega lo que necesita para responder.',
        },
        links: {
            title: 'Mia — hija',
            body: 'Alergia a los frutos secos · hermano Pete · gata Peach · cumpleaños el 3 de marzo. Suposición: entre semana se levanta a las 7.',
            grey: '',
        },
        sleep: {
            title: 'Durante la noche',
            body: '2 repeticiones fusionadas, 1 dato obsoleto, «el viernes» se convirtió en una fecha. La suposición «los viernes es noche de pizza»: acéptala o recházala.',
            grey: 'El sueño sigue apagado hasta que lo enciendas: Memoria → Ajustes.',
        },
    },
};

export default es;
