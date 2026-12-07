// Окна инструментов MCP-серверов (panel/src/mcp-view; docs/plans/mcp-apps.md): в чате под ответом, в карточке дела
// агента и в «Спросить ИИ». Слова подтверждений, которые окно просит у человека, пишет шлюз.

export default {
    closed: 'Окно закрыто',
    stopped: 'Окно писало слишком часто, его остановили.',
    failed: (why: string) => `Окно не открылось. ${why}`,
    fullscreen: 'Во весь экран',
    inline: 'Свернуть',
    close: 'Закрыть окно',
    frameTitle: (tool: string, server: string) => `Окно «${tool}», сервер «${server}»`,
    asked: (list: string) => `Окну нужны ещё адреса: ${list}. Разрешить их можно в «Подключениях».`,
    callTitle: 'Окно просит запустить инструмент',
    callOk: 'Запустить',
    messageTitle: 'Окно хочет написать в разговор',
    messageOk: 'Отправить',
    linkTitle: 'Открыть ссылку?',
    linkText: (server: string, url: string) => `Окно «${server}» открывает ${url}`,
    linkOk: 'Открыть',
    // Окну, не человеку: так окно узнаёт, что человек не согласился.
    declined: 'Человек не согласился.',
    // Окошко приложения на HTML (mcp-view/app-window.tsx).
    appFrameTitle: (title: string) => `Окошко «${title}»`,
    appFailed: (why: string) => `Окошко не открылось: ${why}`,
    // Окошку, не человеку: ответы на его просьбы.
    appNoResources: 'Окошко приложения не читает ресурсы. Данные берите функцией приложения.',
    appFileTooBig: 'Картинка слишком большая для окошка.',
};
