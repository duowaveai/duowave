// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/kit.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/kit';

const things = (n: number) => `${n === 1 ? 'Uma' : n} ${plural(n, { one: 'tarefa', other: 'tarefas' })}`;
const waits = (n: number) => plural(n, { one: 'espera', other: 'esperam' });
const runs = (n: number) => plural(n, { one: 'roda', other: 'rodam' });

const pt: PartialTranslation<typeof ru> = {
    faceLabel: (name: string, waiting: number, running: number) => {
        const parts: string[] = [];
        if (waiting > 0) parts.push(`${things(waiting)} ${waits(waiting)} por você`);
        if (running > 0) parts.push(`${waiting > 0 ? (running === 1 ? 'uma' : running) : things(running)} ${runs(running)}`);
        return parts.length ? `${name}. ${parts.join(', ')}. Configurações rápidas` : `${name}. Configurações rápidas`;
    },
    waitingWord: (n: number) => `${waits(n)} por você`,
    runningWords: (n: number) => `${n} ${runs(n)}`,
    // «Дополнительно» (kit/more.tsx): the fold at the bottom of a page or a window
    fold: 'Mais',
    foldChanged: (n: number) => `Alterado: ${n}`,
    backTo: (label: string) => `Voltar: ${label}`,
    close: 'Fechar',
    more: 'Mais',
    page: {
        title: 'O kit',
        lead: 'Cada parte foi desenhada a partir dos quadros do canvas «Uma interface DuoWave». Compare com eles.',
        buttons: 'Botões',
        dark: 'Salvar',
        plain: 'Cancelar',
        outline: 'Ajustar',
        danger: 'Desconectar',
        busy: 'Salvando',
        switches: 'Interruptores e escolhas',
        rows: 'Linhas',
        rowTitle: 'Escuta',
        rowSub: 'Reconhece a fala neste computador',
        rowSub__mac: 'Reconhece a fala neste Mac',
        works: 'funciona',
        toggleTitle: 'Manter o computador acordado',
        toggleSub: 'O agente termina suas tarefas enquanto você está fora. A tela pode apagar.',
        fields: 'Campos',
        fieldLabel: 'Assinatura das mensagens',
        search: 'Encontrar uma conexão',
        cards: 'Cartões',
        cardTitle: 'Notícias sobre o Linux 6.18',
        cardSub: 'O agente lê as fontes: 4 de 6',
        stop: 'Parar',
        progress: 'Fontes lidas',
        board: 'Quadro de projetos',
        boardPlan: [
            { text: 'Encontrar voos diretos de manhã', state: 'done' as const },
            { text: 'Um hotel tranquilo à beira-mar', state: 'working' as const },
            { text: 'Uma mesa para a primeira noite', state: 'pending' as const },
            { text: 'Reservar e pagar', state: 'pending' as const },
        ],
        boardLead: 'DuoWave',
        boardPerson: 'Lena',
        windows: 'Janelas',
        openWindow: 'Abrir uma janela',
        openConfirm: 'Perguntar',
        windowTitle: 'Telegram',
        windowAbout: 'conectado',
        innerTitle: 'Para quem escrever',
        innerOpen: 'Abrir uma janela a partir da janela',
        confirmTitle: 'Desconectar o Telegram?',
        confirmText: 'O DuoWave vai parar de escrever para você e de receber tarefas de lá. Você pode conectá-lo de novo a qualquer momento.',
        chips: ['Normal', 'Mais curto', 'Mais detalhe', 'Com piadas', 'Mais sério'],
        segments: ['Início', 'Lista', 'Catálogo'],
        filters: ['Todos', 'No início', 'Feito por você'],
        chip: 'widget',
    },
};

export default pt;
