// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/placementMap.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/placementMap';

const pt: PartialTranslation<typeof ru> = {
    modelsTitle: 'Modelos e agentes',
    modelsSub: 'ChatGPT, DeepSeek…',
    serviceTitle: 'Serviço na nuvem',
    alice: 'Alto-falante',
    columnTitle: 'Alto-falante',
    columnSub: 'ouve e fala',
    computerTitle: 'Computador',
    pcOffSub: 'pode ser desligado',
    pcHelpsSub: 'ajudando',
    homeSubPc: 'alto-falante e computador na sua rede',
    captionPc: 'A audição e a voz funcionam em casa, no computador. Só o texto do pedido vai para fora, para o modelo e o serviço na nuvem.',
    homeSubStation: 'só o alto-falante, sem computador',
    captionStation: 'O hub funciona no próprio alto-falante. Quem ouve e fala é o alto-falante ou a nuvem, você escolhe, e quem pensa é um modelo na nuvem.',
    homeSubTogether: 'alto-falante e computador juntos',
    captionTogether: 'Enquanto o computador está ligado, ele reconhece a fala e fala as respostas. Quando está desligado, a nuvem ou o alto-falante faz isso, e o alto-falante nunca fica mudo.',
    capEar: 'Audição',
    capVoice: 'Voz',
    capConn: 'Conexões',
    silent: 'A voz não tem para onde ir: o hub funciona no computador, e o computador está dormindo.',
    mapLabel: (text: string) => `Diagrama: para onde vai a voz. ${text}`,
    zoneHome: 'Casa',
    zoneCloud: 'Nuvem',
    zoneCloudSub: 'pela internet',
    legendHome: 'fica em casa',
    legendNet: 'pela internet',
    legendGateway: 'hub',
    legendSettings: 'configurações',
    hears: 'Ouve',
    thinks: 'Pensa',
    speaks: 'Fala',
};

export default pt;
