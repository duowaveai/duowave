// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/marks.ts (a person who checked it writes «// checked» here).

import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/marks';

const words: PartialTranslation<typeof ru> = {
    // The window with the file.
    start: 'Marcar',
    ready: 'Concluído',
    title: 'Marcas',
    startOn: (title) => `Marcar em “${title}”`,
    empty: 'Mostre um lugar do arquivo e escreva o que fazer com ele. As marcas se juntam aqui.',
    none: 'Nenhuma marca.',
    waiting: 'Ainda não enviadas',
    sent: 'Enviadas',
    count: (count) => `${count} ${plural(count, { one: 'marca', many: 'marcas', other: 'marcas' })}`,
    inFiles: (count) => `em ${count} ${plural(count, { one: 'arquivo', many: 'arquivos', other: 'arquivos' })}`,
    send: 'Enviar',
    sendAll: 'Enviar tudo',
    toList: 'Adicionar à lista',
    drop: (n) => `Remover a marca ${n}`,
    more: (count) => `Mais ${count}`,

    // The place.
    mark: (n, words) => (words ? `Marca ${n}: ${words}` : `Marca ${n}`),
    fresh: 'Nova marca',
    page: (page) => `Página ${page}`,
    cell: (cell) => `célula ${cell}`,
    cells: (from, to) => `células ${from}–${to}`,
    part: 'Uma parte da página',
    whole: 'O arquivo inteiro',
    all: 'Tudo',
    answerOf: (n) => `Resposta à pergunta ${n}`,
    secondOrWhole: 'Este segundo ou o arquivo inteiro',
    unpick: 'Remover o lugar',

    // The line.
    show: {
        picture: 'Toque em um lugar da foto',
        first: 'Toque em um lugar da página',
        pdf: 'Toque em um lugar da página',
        page: 'Toque em um lugar da página',
        text: 'Selecione palavras ou um parágrafo',
        markdown: 'Selecione palavras ou um parágrafo',
        document: 'Selecione palavras ou um parágrafo',
        message: 'Selecione palavras ou um parágrafo',
        table: 'Toque em uma célula',
        film: 'Toque no quadro ou escreva',
        sound: 'Arraste pela faixa',
    },
    here: 'O que mudar aqui?',
    toWhole: 'O que fazer com o arquivo inteiro?',
    change: 'Mudar a marca',
    answer: 'Sua resposta',
    noRoom: {
        many: 'No máximo 50 marcas vão de uma vez. Envie estas e comece uma nova lista.',
        long: 'Longo demais para uma marca, cabem até 1000 caracteres.',
        all: 'Já há texto demais nas marcas. Envie estas e comece uma nova lista.',
    },

    // The track of a film or a sound.
    play: 'Reproduzir',
    pause: 'Pausar',
    track: 'Tempo',

    // The task that makes them.
    doing: 'Fazendo as mudanças',

    // What became of it.
    states: { wait: 'Aguardando', done: 'Feito', asks: 'Precisa de resposta', left: 'Não feito', said: 'Respondida no chat' },
    was: 'Antes',
    became: 'Depois',
    compare: 'Comparar as versões',
};

export default words;
