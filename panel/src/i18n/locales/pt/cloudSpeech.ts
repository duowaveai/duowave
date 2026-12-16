// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/cloudSpeech.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/cloudSpeech';

const pt: PartialTranslation<typeof ru> = {
    hearingTitle: 'Audição na nuvem',
    voiceTitle: 'Voz na nuvem',
    hearingWindow: 'Audição na nuvem',
    voiceWindow: 'Voz na nuvem',
    hearingAbout: 'Um serviço na internet reconhece a fala, sem os modelos do computador e sem a nuvem do alto-falante. Cada frase vai para lá como um pedido próprio.',
    voiceAbout: 'Um serviço na internet dá voz às respostas, sem os modelos do computador e sem a nuvem do alto-falante.',
    service: 'Serviço',
    openai: 'OpenAI',
    groq: 'Groq',
    custom: 'Endereço próprio',
    off: 'Desligado',
    model: 'Modelo',
    voice: 'Voz',
    url: 'Endereço do serviço',
    urlHint: 'https://… /v1, compatível com OpenAI',
    keyOf: (service: string) => `Chave do ${service}`,
    keyShared: (service: string) => `A chave do ${service} já está aqui: a mesma do modelo.`,
    keySharedNote: 'Esta chave é compartilhada com o modelo: uma nova a substitui lá também.',
    keyOwn: 'A chave está salva.',
    keyOptional: 'Chave, se o serviço pedir uma',
    newKey: 'Nova chave',
    save: 'Salvar',
    check: 'Verificar',
    works: 'Funciona.',
    ready: 'funciona',
    notReady: 'não configurado',
    fromEnv: 'Definida no .env do DuoWave. Salve aqui para gerenciar pelo painel.',
    keyKept: 'A chave fica guardada no cofre do DuoWave.',
    adminOnly: 'Só um administrador pode configurar.',
    whereKey: 'Onde conseguir uma chave',
    saved: 'Salvo. Funciona a partir da próxima frase.',
};

export default pt;
