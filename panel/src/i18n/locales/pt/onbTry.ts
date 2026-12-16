// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/onbTry.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbTry';

const pt: PartialTranslation<typeof ru> = {
    title: 'Tente dizer',
    howComputer: 'Diga você mesmo ou toque em uma frase — eu mostro como fica. Enquanto o DuoWave trabalha, você pode continuar falando.',
    howStation: 'Fale com o alto-falante — o resultado aparece aqui, no início. Toque em uma frase para ver como fica.',
    wake: { station: 'a palavra do alto-falante', computer: 'Deevi' },
    readyTitle: 'Ainda não está tudo pronto',
    setupInstalling: (title: string, done: number, total: number) => `${title} ainda está sendo instalado: ${done} de ${total} prontos.`,
    setupWakeMeanwhile: (wake: string) => `Enquanto isso, diga “${wake}”.`,
    setupWordWaits: (word: string) => `A palavra “${word}” começa a funcionar quando você escolher o Modo de raciocínio: ela só é ouvida no modo “Alto-falante + sua IA”.`,
    setupNoThinking: (name: string) => `O personagem “${name}” está escolhido, mas por enquanto quem responde é o alto-falante. Ele fala quando você escolher o Modo de raciocínio.`,
    setupVoiceAway: (name: string) => `A voz de “${name}” só toca em um computador Turbo. Até lá, as respostas usam a voz do alto-falante.`,
    ask: (name: string, text: string) => `“${name}, ${text}”`,

    keyAlt: '⌥',
    keySpace: 'Espaço',
    keyBody: 'Segure e fale, solte e o DuoWave pensa. Ou use o botão verde-limão na barra.',
    stationChip: (name: string) => `“${name}, …”`,
    stationBody: 'Fale com o alto-falante como de costume. O que for feito aparece aqui, no início.',

    stageLabel: 'Como acontece',
    again: 'De novo',

    demos: {
        widget: { phrase: 'crie um widget com a cotação do dólar', kind: 'um widget em um minuto — depois você conversa com ele' },
        game: { phrase: 'crie um jogo — uma cobrinha neon', kind: 'um jogo a partir de uma descrição — abre em uma janela' },
        search: { phrase: 'ache o que está passando no cinema', kind: 'busca na web — resposta por voz e em um cartão' },
        memory: { phrase: 'lembre-se: a Mia é alérgica a nozes', kind: 'memória — compartilhada por todos os personagens' },
        links: { phrase: 'o que você lembra sobre a Mia?', kind: 'conexões — quem é quem para quem' },
        sleep: {
            phrase: 'o que você descobriu durante a noite?',
            phraseStation: 'o que você descobriu durante a noite?',
            kind: 'sono — de noite o DuoWave arruma tudo',
        },
    },

    status: {
        hearing: 'Ouvindo…',
        busy: 'Trabalhando, pode continuar falando',
        done: 'Pronto',
        thinking: 'Pensando…',
        asleep: 'Dormindo · sonhando',
        awake: 'Acordado',
        station: (status: string) => `Alto-falante · ${status.toLowerCase()}`,
    },

    widget: {
        drawing: 'Novo widget · desenhando…',
        name: 'Cotação do dólar',
        kind: 'widget',
        price: 'R$ 5,47',
        change: '▲ 0,3% hoje',
        euro: '€',
        euroPrice: 'R$ 5,94',
        euroChange: '▼ 0,1%',
        making: 'Criando o widget “Cotação do dólar”…',
        ready: 'Pronto. Colocar no início?',
        toDesk: 'Colocar no início',
        tryOn: 'Experimentar',
        landed: 'O widget está no início. Agora você pode conversar com ele.',
        talk: 'adicione o euro e me avise se o dólar passar de 5,50',
        watch: 'Adicionei o euro. De olho: eu aviso se o dólar passar de R$ 5,50',
        helpTitle: 'Você pode conversar com o widget',
        help1: 'qual é a cotação agora?',
        help1Tail: ' — resposta falada com dados atualizados',
        help2: 'deixe maior',
        help2Tail: ' — refaz o widget: a nova versão chega ao início em cerca de um minuto',
        help3: 'volte como era',
        help3Tail: ' — traz a versão anterior de volta',
        helpNote: 'A cotação se atualiza sozinha; a resposta falada usa dados atualizados.',
    },

    game: {
        workshop: 'Oficina · Cobrinha neon',
        codeComment: '// campo 20×20, a cobra cresce com a comida',
        todo1: 'Campo 20×20 e comida',
        todo2: 'Controles pelas setas',
        todo3: 'Pontuação e recorde',
        todoCheck: 'Verificando se está tudo funcionando…',
        name: 'Cobrinha neon',
        score: 'Pontos 3 · recorde 12',
        keys: 'Setas para mover, espaço para pausar',
        making: 'Criando o jogo “Cobrinha neon”…',
        done: 'Pronto: o jogo está em Apps.',
        play: 'Jogar',
    },

    search: {
        searching: 'Buscando na web…',
        source1: 'programação da cidade',
        source2: 'sites de cinema',
        source3: 'avaliações do público',
        note: 'Ative a busca na web em Apps → Conexões: Exa ou Apify — ou escolha um modelo com busca.',
        title: 'Em cartaz',
        sources: '3 fontes · Exa',
        film1: '“Porto Tranquilo”',
        film1About: 'drama · 2 h 05 min',
        film2: '“O Carteiro das Estrelas”',
        film2About: 'animação · 1 h 32 min',
        film3: '“A Última Balsa”',
        film3About: 'suspense · 1 h 58 min',
        reply: '“Três filmes estão em cartaz. Quer ouvir sobre algum?”',
        suggest: 'Transformar isso em um widget “Em cartaz”?',
        make: 'Fazer',
    },

    memory: {
        saved: 'Lembrei: a Mia é alérgica a nozes',
        undo: 'Desfazer',
        ask: 'o que eu cozinho para o jantar?',
        reply: '“Macarrão com legumes e queijo — sem nozes, a Mia pode comer. Quer que eu envie a receita?”',
        homeTitle: 'A memória mora na sua casa',
        homeBody:
            'Ela fica guardada e organizada no alto-falante ou no computador, não na nuvem de outra pessoa. O modelo na nuvem recebe só o que precisa para a resposta — dá para ver na janela Memória. Para não enviar nada, escolha um modelo no computador.',
        homeNote: 'A memória é compartilhada por todos os personagens da casa. Qualquer registro pode ser apagado — “esqueça as nozes”.',
    },

    links: {
        main: 'Mia · filha',
        allergy: 'alergia a nozes · novo',
        brother: 'irmão — Pedro',
        cat: 'gata Pêssego',
        birthday: 'aniversário — 3 de março',
        infer: 'dedução: acorda às 7 nos dias úteis',
        why: 'por quê: alarme às 7:00 cinco dias seguidos',
        reply: '“Mia é sua filha, ela é alérgica a nozes. O irmão é Pedro, a gata é Pêssego, o aniversário é 3 de março.”',
        more: 'Conexões — quem é quem para quem, com datas. Roxo é uma dedução: aceite ou rejeite na janela Memória.',
    },

    sleep: {
        time: '04:00 · todos em casa estão dormindo',
        dream: 'O DuoWave está sonhando: revendo o dia.',
        row1: 'Uniu repetições: “Mia não come nozes” e “Mia tem alergia”',
        row2: 'Pedro mudou de escola — fechou a antiga com uma data',
        row3: '“Na sexta” virou uma data: 21 de novembro',
        row4: 'Escreveu o resumo do dia no diário',
        title: 'Durante a noite',
        where: 'janela Memória',
        summary: '2 repetições unidas · 1 fato desatualizado · data no lugar de “na sexta”',
        infer: 'dedução: sexta é dia de pizza',
        accept: 'Aceitar',
        reject: 'Rejeitar',
        note: 'O sono fica desligado até você ativar: Memória → Configurações. Qualquer mudança da noite pode ser desfeita.',
    },

    phone: {
        widget: {
            title: 'O widget “Cotação do dólar” está no início',
            body: 'Depois você conversa com ele: “qual é a cotação agora?”, “adicione o euro”, “deixe maior”.',
            grey: '',
        },
        game: {
            title: 'O jogo está em Apps',
            body: 'Abre no celular com controles por gesto. Para mudar — “deixe a cobra mais rápida”.',
            grey: '',
        },
        search: {
            title: 'Um cartão “Em cartaz”',
            body: 'Três filmes com gênero e duração, mais uma resposta falada.',
            grey: 'Ative a busca na web em Apps → Conexões: Exa ou Apify — ou um modelo com busca.',
        },
        memory: {
            title: 'Lembrei',
            body: 'Depois, “o que eu cozinho para o jantar?” recebe uma resposta sem nozes.',
            grey: 'A memória mora em casa, no alto-falante ou no computador. O modelo na nuvem recebe só o que a resposta precisa.',
        },
        links: {
            title: 'Mia — filha',
            body: 'Alergia a nozes · irmão Pedro · gata Pêssego · aniversário 3 de março. Dedução: acorda às 7 nos dias úteis.',
            grey: '',
        },
        sleep: {
            title: 'Durante a noite',
            body: '2 repetições unidas, 1 fato desatualizado, “na sexta” virou uma data. A dedução “sexta é dia de pizza” — aceite ou rejeite.',
            grey: 'O sono fica desligado até você ativar: Memória → Configurações.',
        },
    },
};

export default pt;
