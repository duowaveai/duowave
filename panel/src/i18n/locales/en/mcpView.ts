// The windows of MCP servers' tools (panel/src/mcp-view; docs/plans/mcp-apps.md).
import type { Translation } from '../../types';
import type ru from '../ru/mcpView';

const en: Translation<typeof ru> = {
    closed: 'Window closed',
    stopped: 'The window wrote too often, so it was stopped.',
    failed: (why: string) => `The window did not open. ${why}`,
    fullscreen: 'Full screen',
    inline: 'Exit full screen',
    close: 'Close the window',
    frameTitle: (tool: string, server: string) => `Window “${tool}”, server “${server}”`,
    asked: (list: string) => `The window needs more addresses: ${list}. You can allow them in “Connections”.`,
    callTitle: 'The window asks to run a tool',
    callOk: 'Run',
    messageTitle: 'The window wants to write into the talk',
    messageOk: 'Send',
    linkTitle: 'Open the link?',
    linkText: (server: string, url: string) => `The window of “${server}” opens ${url}`,
    linkOk: 'Open',
    declined: 'The person did not agree.',
    appFrameTitle: (title: string) => `Window “${title}”`,
    appFailed: (why: string) => `The window did not open: ${why}`,
    appNoResources: 'An app window does not read resources. Get data with an app function.',
    appFileTooBig: 'The picture is too large for the window.',
};

export default en;
