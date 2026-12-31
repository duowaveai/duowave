// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/onbStore.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbStore';

const pt: PartialTranslation<typeof ru> = {
    title1: 'Tudo o que você pode',
    title2: 'adicionar ao DuoWave',
    about: 'A loja dentro do DuoWave: personagens, vozes, personalidades e apps. Tudo se instala e se desinstala com um toque.',
    checkSigned: 'O catálogo só tem itens verificados. Cada app mostra o que pode acessar e onde roda.',
    checkUpdates: 'As atualizações chegam sozinhas; a quantidade aparece em “Apps”.',
    checkSources: 'Suas próprias fontes: feeds de outros autores são adicionados por um link.',
    ownLine: 'Não está no catálogo? Diga o que você precisa e o DuoWave faz o app sozinho, como a cobrinha do passo anterior.',
    open: 'Abrir o catálogo',
    tabsLabel: 'O que mostrar',
    tabs: {
        apps: 'Apps',
        chars: 'Personagens',
        voices: 'Vozes',
        manners: 'Personalidades',
    },
    abouts: {
        apps: 'Apps são widgets no início, habilidades de voz e janelas. Cada um mostra onde roda: no alto-falante, no computador ou online.',
        chars: 'Um personagem é uma personalidade e uma voz juntas. Trocar de personagem muda quem responde na hora; a memória da casa continua compartilhada.',
        voices: 'Vozes podem ser instaladas separadamente e dadas a qualquer personagem. Toque para ouvir.',
        manners: 'Uma personalidade é como o personagem fala: maneira, tamanho das respostas, o que lembra. Abaixo, exemplos para você ter uma ideia.',
    },
    install: 'Instalar',
    installing: 'Instalando…',
    installed: 'Instalado ✓',
    update: 'Atualizar',
    switchOn: 'Ativar',
    make: 'Criar',
    chipRecommended: 'recomendado',
    wordLine: (word: string) => `Palavra: “${word}”`,
    chipSoon: 'em breve',
    chipHave: 'disponível',
    chipExample: 'exemplo',
    chipUpdate: 'atualização',
    chipBoth: 'no alto-falante e no computador',
    reading: 'Lendo o catálogo…',
    noApps: 'O catálogo ainda não tem apps para esta casa — você pode criar o seu: “Criar o seu”.',
    noChars: 'O catálogo ainda não tem personagens — adicione por convite ou crie o seu em “Personagem”.',
    more: (count: number) => `Mais ${count} no catálogo.`,
    examples: {
        own: { t: 'Criar o seu', s: 'Descreva o que você precisa: um widget, uma habilidade ou uma janela. A oficina cria e mostra.' },
        vEn: { t: 'Vozes em inglês', s: 'Vozes para o inglês: o personagem responde no idioma em que você perguntou.' },
        vOwn: { t: 'Sua própria voz', s: 'Uma voz a partir de uma amostra, feita no laboratório de vozes neste computador.',
        s__mac: 'Uma voz a partir de uma amostra, feita no laboratório de vozes neste Mac.' },
        mShort: { t: 'Curto e direto', s: 'Uma ou duas frases, sem rodeios. “Quanto tempo até o trabalho?” “22 minutos.”' },
        mNanny: { t: 'Babá', s: 'Suave, simples e cuidadosa, para crianças: contos de fadas, “por que o céu é azul”.' },
        mTeacher: { t: 'Professor de inglês', s: 'Responde e corrige no caminho: “é I went, não I goed”.' },
        mCook: { t: 'Cozinheiro', s: 'Receitas com o que tem em casa, e lembra quem não come o quê.' },
        mCoach: { t: 'Treinador', s: 'Empurra você, conta séries e descanso, elogia quando é merecido.' },
        mOwn: { t: 'Sua personalidade', s: 'Descreva em palavras como o personagem deve ser, com qualquer voz.' },
    },
};

export default pt;
