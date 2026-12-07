// The height a person dragged a tall desk widget to (an app's window, mcp-view/app-window.tsx): the desk gives it to
// the widget it draws; none, the widget's own.
import { createContext } from 'preact';

export const DeskTall = createContext<number | undefined>(undefined);

/** A tall widget's height, the least and the most. */
export const TALL = { least: 120, most: 1200 };
