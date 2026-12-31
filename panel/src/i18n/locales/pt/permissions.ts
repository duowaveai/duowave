// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/permissions.ts (a person who checked it writes «// checked» here).
// Settings → Access, the guide window beside the Mac's System Settings and the drawn macOS windows.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/permissions';

const pt: PartialTranslation<typeof ru> = {
    stepTitleMac: 'Permita duas coisas ao DuoWave',
    stepAboutMac:
        'O macOS pergunta antes que um programa possa ouvir você ou encontrar dispositivos na sua rede doméstica. Toque em “Permitir” aqui e depois na janela do macOS.',
    stepTitleWindows: 'O Windows está bloqueando algo',
    stepAboutWindows: 'Sem isso, o DuoWave não encontra o alto-falante ou não consegue ouvir você. Cada linha tem um botão que resolve.',
    later: 'Mais tarde',
    allDone: 'Tudo permitido. Seguindo em frente.',

    localNetwork: 'Rede local',
    localNetworkWhy: 'Para encontrar o alto-falante e outros computadores em casa.',
    microphone: 'Microfone',
    microphoneWhy: 'Para ouvir você quando pressiona “Falar” ou a tecla de conversa.',
    microphoneWhyWindows: 'O Windows desligou o microfone para programas, então o DuoWave não consegue ouvir você.',
    notifications: 'Notificações',
    notificationsWhy: 'Para avisar quando uma tarefa termina ou o Deevi precisa da sua resposta.',
    accessibility: 'Acessibilidade',
    accessibilityWhy: 'Para colocar o texto ditado em qualquer programa.',
    screenRecording: 'Gravação de tela',
    screenRecordingWhy: 'Para controlar a tela pela voz: o DuoWave vê onde clicar.',
    firewall: 'Firewall',
    firewallWhy: 'O Firewall do Windows impede que outros dispositivos alcancem este computador: o alto-falante, o telefone, um segundo computador.',
    firewallWhyLinux: 'O firewall (ufw ou firewalld) impede o alto-falante, o telefone e o hub de alcançar este computador e de serem encontrados.',
    networkProfile: 'Rede pública',
    networkProfileWhy: (names: string) =>
        `O Windows marcou a rede “${names}” como pública. Em uma rede assim, o Windows não deixa ninguém alcançar o computador.`,

    granted: 'Permitido',
    waiting: 'Aguardando sua resposta',
    ask: 'Permitir',
    open: 'Abrir configurações',
    allowFirewall: 'Permitir no firewall',

    noWindowMac: 'A janela do macOS não apareceu, ou você tocou em “Não permitir”? Abra as configurações e ative o DuoWave.',
    stepsMicrophoneWindows: 'Nas configurações, ative “Acesso ao microfone” e “Permitir que apps da área de trabalho acessem seu microfone”.',
    stepsNetworkWindows: 'Abra a rede em que este computador está e escolha “Rede privada”.',
    stepsFirewall: 'O Windows vai pedir permissão de administrador.',
    stepsFirewallLinux: 'O sistema vai pedir sua senha. O DuoWave abre sua porta e a busca de dispositivos só para redes domésticas.',
    notHere: 'Os botões só funcionam no app DuoWave neste computador.',
    notHere__mac: 'Os botões só funcionam no app DuoWave neste Mac.',
    failed: 'Não funcionou. Tente de novo.',

    pictureCaption: 'É assim que a janela do macOS se parece. Toque em “Permitir” nela.',
    promptLocalNetwork: 'Permitir que “DuoWave” encontre dispositivos em redes locais?',
    promptLocalNetworkBody: 'O gateway encontra o alto-falante na sua rede doméstica e conversa com ele.',
    promptMicrophone: '“DuoWave” gostaria de acessar o Microfone.',
    promptMicrophoneBody: 'O DuoWave ouve você quando pressiona “Falar” ou a tecla de conversa, e grava sua voz para criar uma voz só sua.',
    promptDeny: 'Não permitir',
    promptAllow: 'Permitir',
    guideIn: 'Nas Configurações do Sistema, abra',
    guideFind: 'Encontre o DuoWave e ative-o.',

    guideMicrophone: 'Microfone',
    guideLocalNetwork: 'Rede Local',
    guideNotifications: 'Notificações',
    guideAccessibility: 'Acessibilidade',
    guideScreenRecording: 'Gravação de Tela e Áudio do Sistema',
    guideDoneTitle: 'Pronto',
    guideDone: 'Você já pode fechar as configurações.',
    guideClose: 'Fechar a dica',

    sectionTitle: 'Permissões neste computador',
    sectionTitle__mac: 'Permissões neste Mac',
    sectionAbout: 'O que o sistema precisa permitir ao DuoWave. Os ticks se atualizam sozinhos.',
    sectionEmpty: 'Nada precisa ser permitido neste computador.',

    micForComputer: 'O computador vai ouvir você diretamente. Permita o microfone.',
};

export default pt;
