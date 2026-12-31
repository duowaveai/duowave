// Icons of the one interface, drawn as on the canvas boards: 24 × 24, stroke 1.75, round ends.

import type { ComponentChildren } from 'preact';

export type KIconProps = { size?: number; class?: string };
export type KIcon = (props: KIconProps) => preact.JSX.Element;

const make =
    (children: ComponentChildren, filled = false): KIcon =>
    ({ size = 18, class: cls }: KIconProps) => (
        <svg
            aria-hidden="true"
            class={cls}
            width={size}
            height={size}
            viewBox="0 0 24 24"
            fill={filled ? 'currentColor' : 'none'}
            stroke={filled ? 'none' : 'currentColor'}
            stroke-width="1.75"
            stroke-linecap="round"
            stroke-linejoin="round"
        >
            {children}
        </svg>
    );

// Dock
export const KChat = make(<path d="M5 5h14a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-7l-4 3.5V17H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2z" />);
export const KProjects = make(<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7z" />);
export const KApps = make(
    <>
        <rect x="4" y="4" width="7" height="7" rx="1.5" />
        <rect x="13" y="4" width="7" height="7" rx="1.5" />
        <rect x="4" y="13" width="7" height="7" rx="1.5" />
        <rect x="13" y="13" width="7" height="7" rx="1.5" />
    </>,
);
export const KSettings = make(
    <>
        <circle cx="12" cy="12" r="3" />
        <path d="M12 3v3M12 18v3M3 12h3M18 12h3M5.6 5.6l2.1 2.1M16.3 16.3l2.1 2.1M5.6 18.4l2.1-2.1M16.3 7.7l2.1-2.1" />
    </>,
);
/** A gear: the top bar's button to the settings (docs/plans/simpler-hub.md, decision 39). */
export const KGear = make(
    <>
        <path d="M19.26 13.42L21.63 14.69L20.71 16.91L18.14 16.13L16.13 18.14L16.91 20.71L14.69 21.63L13.42 19.26L10.58 19.26L9.31 21.63L7.09 20.71L7.87 18.14L5.86 16.13L3.29 16.91L2.37 14.69L4.74 13.42L4.74 10.58L2.37 9.31L3.29 7.09L5.86 7.87L7.87 5.86L7.09 3.29L9.31 2.37L10.58 4.74L13.42 4.74L14.69 2.37L16.91 3.29L16.13 5.86L18.14 7.87L20.71 7.09L21.63 9.31L19.26 10.58Z" />
        <circle cx="12" cy="12" r="3" />
    </>,
);
export const KMic = make(
    <>
        <rect x="9" y="3" width="6" height="11" rx="3" />
        <path d="M5 11a7 7 0 0 0 14 0M12 18v3" />
    </>,
);
export const KMicOff = make(
    <>
        <path d="M15 9.3V6a3 3 0 0 0-5.7-1.3M9 9v2a3 3 0 0 0 4.6 2.5" />
        <path d="M5 11a7 7 0 0 0 11.3 5.5M19 11a7 7 0 0 1-.6 2.8M12 18v3M4 4l16 16" />
    </>,
);

// Top bar and lines
export const KSearch = make(
    <>
        <circle cx="11" cy="11" r="6.5" />
        <path d="M16 16l4 4" />
    </>,
);
export const KUser = make(
    <>
        <circle cx="12" cy="8.5" r="3.5" />
        <path d="M5 20a7 7 0 0 1 14 0" />
    </>,
);
export const KPlus = make(<path d="M12 5v14M5 12h14" />);
export const KSend = make(<path d="M12 19V5M6 11l6-6 6 6" />);
export const KStop = make(<rect x="7" y="7" width="10" height="10" rx="2" />);
export const KChevron = make(<path d="M9 6l6 6-6 6" />);
export const KChevronDown = make(<path d="M6 9l6 6 6-6" />);
/** «Выйти»: a door and an arrow out of it. */
export const KLogout = make(
    <>
        <path d="M14 4H6a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h8" />
        <path d="M17 8l4 4-4 4M21 12H10" />
    </>,
);
/** «Тонкие настройки»: three sliders. */
export const KSliders = make(
    <>
        <path d="M4 6h10M18 6h2M4 12h4M12 12h8M4 18h12M20 18h0" />
        <circle cx="16" cy="6" r="2" />
        <circle cx="10" cy="12" r="2" />
        <circle cx="18" cy="18" r="2" />
    </>,
);
export const KBackIcon = make(<path d="M15 6l-6 6 6 6" />);
export const KDown = make(<path d="M6 9l6 6 6-6" />);
export const KClose = make(<path d="M6 6l12 12M18 6L6 18" />);
export const KDots = make(
    <>
        <circle cx="5" cy="12" r="1.6" />
        <circle cx="12" cy="12" r="1.6" />
        <circle cx="19" cy="12" r="1.6" />
    </>,
    true,
);
/** Six dots: what a row is dragged by. */
export const KGrip = make(
    <>
        <circle cx="9" cy="6" r="1.5" />
        <circle cx="15" cy="6" r="1.5" />
        <circle cx="9" cy="12" r="1.5" />
        <circle cx="15" cy="12" r="1.5" />
        <circle cx="9" cy="18" r="1.5" />
        <circle cx="15" cy="18" r="1.5" />
    </>,
    true,
);
export const KCheck = make(<path d="M5 12.5l4.5 4.5L19 7.5" />);
export const KComputer = make(
    <>
        <rect x="3.5" y="4.5" width="17" height="11.5" rx="2" />
        <path d="M9 20h6M12 16v4" />
    </>,
);
export const KPhone = make(
    <>
        <rect x="7" y="3" width="10" height="18" rx="2.5" />
        <path d="M11 18h2" />
    </>,
);
/** A watch with its strap. */
export const KWatch = make(
    <>
        <rect x="6.5" y="7" width="11" height="10" rx="3" />
        <path d="M9 7l.6-4h4.8l.6 4M9 17l.6 4h4.8l.6-4M12 10v2.2l1.5 1" />
    </>,
);
/** A pendant on its cord: DuoWave's own device, worn. */
export const KPendant = make(
    <>
        <path d="M5 3c.6 4.6 3 7.6 7 8 4-.4 6.4-3.4 7-8" />
        <circle cx="12" cy="16" r="5" />
        <circle cx="12" cy="16" r="1.4" />
    </>,
);
/** A walkie-talkie: one phrase, the key held (voice/phrase.ts). */
export const KWalkie = make(
    <>
        <rect x="7" y="9" width="10" height="12.5" rx="2.5" />
        <path d="M9.5 9V2M10.5 13.5h3" />
    </>,
);
/** A handset: the call of the chat's line (docs/plans/simpler-hub.md, stage 1). */
export const KCall = make(<path d="M6.6 3.5h2.6l1.5 4-2 1.3a11 11 0 0 0 6.5 6.5l1.3-2 4 1.5v2.6a2 2 0 0 1-2.2 2A16.5 16.5 0 0 1 4.6 5.7a2 2 0 0 1 2-2.2z" />);
/** ☰: the list of chats and projects (docs/plans/simpler-hub.md, decision 2). */
export const KMenu = make(<path d="M4 7h16M4 12h16M4 17h16" />);
/** The cube: «Мои» and «Каталог» (decision 10). */
export const KCube = make(<path d="M12 3.5l7.5 4.2v8.6L12 20.5l-7.5-4.2V7.7L12 3.5zM4.8 7.9L12 12l7.2-4.1M12 12v8.3" />);
/** «Задачи»: a list with ticks (decision 4). */
export const KTasks = make(<path d="M4 6.5l1.5 1.5 2.5-3M4 12.5l1.5 1.5 2.5-3M4 18.5l1.5 1.5 2.5-3M11 7h9M11 13h9M11 19h9" />);
export const KSpeaker = make(
    <>
        <rect x="6" y="3" width="12" height="18" rx="4" />
        <circle cx="12" cy="14" r="3" />
    </>,
);
export const KPlay = make(<path d="M8 5.5v13l10-6.5-10-6.5z" />);
export const KPause = make(<path d="M8 5v14M16 5v14" />);
export const KFile = make(
    <>
        <path d="M7 3h7l5 5v11a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z" />
        <path d="M14 3v5h5" />
    </>,
);
export const KFolder = KProjects;
export const KLink = make(<path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1" />);
export const KExternal = make(<path d="M14 4h6v6M20 4l-9 9M18 14v4a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h4" />);
export const KTrash = make(<path d="M4 7h16M9 7V4.5h6V7M6.5 7l1 13h9l1-13" />);
export const KEdit = make(<path d="M4 20h4L19 9l-4-4L4 16v4zM13.5 6.5l4 4" />);
export const KRefresh = make(<path d="M20 12a8 8 0 1 1-2.6-5.9M20 4v5h-5" />);
export const KKey = make(
    <>
        <circle cx="8" cy="15" r="4" />
        <path d="M11 12l9-9M16 7l3 3" />
    </>,
);
export const KLock = make(
    <>
        <rect x="5" y="11" width="14" height="9" rx="2" />
        <path d="M8 11V8a4 4 0 0 1 8 0v3" />
    </>,
);
export const KWave = make(<path d="M4 10v4M8 7v10M12 4v16M16 8v8M20 11v2" />);
export const KSparkle = make(<path d="M12 3l1.8 5.2L19 10l-5.2 1.8L12 17l-1.8-5.2L5 10l5.2-1.8L12 3zM19 16l.7 2.3L22 19l-2.3.7L19 22l-.7-2.3L16 19l2.3-.7L19 16z" />);
export const KClock = make(
    <>
        <circle cx="12" cy="12" r="8.5" />
        <path d="M12 7.5V12l3 2" />
    </>,
);
/** «Работы» of the character's panel: a list with its dots. */
export const KList = make(
    <>
        <path d="M9.5 6.5H20M9.5 12H20M9.5 17.5H20" />
        <circle cx="4.75" cy="6.5" r="1.25" fill="currentColor" stroke="none" />
        <circle cx="4.75" cy="12" r="1.25" fill="currentColor" stroke="none" />
        <circle cx="4.75" cy="17.5" r="1.25" fill="currentColor" stroke="none" />
    </>,
);
/** «История»: a clock with its hand going back. */
export const KHistory = make(
    <>
        <path d="M3.5 12a8.5 8.5 0 1 0 8.5-8.5 9.2 9.2 0 0 0-6.36 2.59L3.5 8.2" />
        <path d="M3.5 4v4.2h4.2M12 7.5V12l3 2" />
    </>,
);
export const KInfo = make(
    <>
        <circle cx="12" cy="12" r="8.5" />
        <path d="M12 11v5M12 8v.5" />
    </>,
);
export const KWarn = make(<path d="M12 4l9 16H3l9-16zM12 10v4M12 17v.5" />);
export const KBell = make(<path d="M6 16v-5a6 6 0 0 1 12 0v5l1.5 2.5h-15L6 16zM10 21h4" />);
export const KMusic = make(
    <>
        <path d="M9 18V6l10-2v12" />
        <circle cx="6.5" cy="18" r="2.5" />
        <circle cx="16.5" cy="16" r="2.5" />
    </>,
);
/** «Включить», «Выключить». */
export const KPower = make(<path d="M12 3v8M6.8 6.8a7.5 7.5 0 1 0 10.4 0" />);
/** An app with a window of its own. */
export const KWindow = make(
    <>
        <rect x="3" y="5" width="18" height="14" rx="2" />
        <path d="M3 9.5h18" />
    </>,
);
/** A widget on the desk. */
export const KWidget = make(
    <>
        <rect x="4" y="4" width="16" height="16" rx="4" />
        <path d="M8 14.5l2.5-3 2 2 3.5-4.5" />
    </>,
);
/** Words: a character's text, a set's skills. */
export const KText = make(<path d="M5 6h14M5 12h14M5 18h9" />);
export const KGlobe = make(
    <>
        <circle cx="12" cy="12" r="8.5" />
        <path d="M3.5 12h17M12 3.5c2.5 2.5 3.5 5.5 3.5 8.5s-1 6-3.5 8.5c-2.5-2.5-3.5-5.5-3.5-8.5s1-6 3.5-8.5z" />
    </>,
);
// Where an answer was thought: at home, or in the cloud through the internet.
export const KHome = make(<path d="M4 11l8-6.5 8 6.5M6 9.5V19a1 1 0 0 0 1 1h3.5v-5h3v5H17a1 1 0 0 0 1-1V9.5" />);
export const KCloud = make(<path d="M7 18.5a4 4 0 0 1-.6-7.96A5.5 5.5 0 0 1 17 9.1a4.7 4.7 0 0 1 .3 9.4H7z" />);
export const KDownload = make(<path d="M12 4v11M7 10l5 5 5-5M5 20h14" />);
/** The archive: a box with its lid. */
export const KCopy = make(<path d="M9 9h10v10H9zM5 15V5h10" />);
export const KArchive = make(<path d="M4 5h16v4H4zM5 9v9a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1V9M10 13h4" />);
export const KPin = make(<path d="M9 4h6l-1 5 3 3v2H7v-2l3-3-1-5zM12 14v6" />);

// Settings pages
export const KOverview = make(
    <>
        <rect x="4" y="4" width="7" height="9" rx="1.5" />
        <rect x="13" y="4" width="7" height="5" rx="1.5" />
        <rect x="13" y="11" width="7" height="9" rx="1.5" />
        <rect x="4" y="15" width="7" height="5" rx="1.5" />
    </>,
);
export const KModel = make(
    <>
        <rect x="6" y="6" width="12" height="12" rx="2" />
        <path d="M9 3v3M15 3v3M9 18v3M15 18v3M3 9h3M3 15h3M18 9h3M18 15h3" />
    </>,
);
export const KCharacter = make(
    <>
        <circle cx="12" cy="12" r="8" />
        <path d="M9 14a4 4 0 0 0 6 0M9.5 10v.5M14.5 10v.5" />
    </>,
);
export const KMemory = make(
    <>
        <path d="M12 4l8 4-8 4-8-4 8-4z" />
        <path d="M4 12l8 4 8-4M4 16l8 4 8-4" />
    </>,
);
export const KAgent = make(
    <>
        <rect x="5" y="8" width="14" height="11" rx="3" />
        <path d="M12 4v4M9.5 13v1.5M14.5 13v1.5M3 13v2M21 13v2" />
    </>,
);
export const KPlug = make(<path d="M9 3v5M15 3v5M7 8h10v3a5 5 0 0 1-10 0V8zM12 16v5" />);
export const KDevices = make(
    <>
        <rect x="3" y="5" width="18" height="11" rx="2" />
        <path d="M2 19h20" />
    </>,
);
/** All the devices of the home at once: a screen and a phone in front of it (docs/plans/hub-and-devices.md). */
export const KAllDevices = make(
    <>
        <path d="M20 8V7a2 2 0 0 0-2-2H5a2 2 0 0 0-2 2v9h8.5M2 19h9.5" />
        <rect x="15" y="11" width="6" height="9" rx="1.5" />
    </>,
);
export const KPeople = make(
    <>
        <circle cx="9" cy="8" r="3.5" />
        <path d="M2.5 20a6.5 6.5 0 0 1 13 0M16 4.5a3.5 3.5 0 0 1 0 7M18 14.5a6.5 6.5 0 0 1 3.5 5.5" />
    </>,
);
export const KPalette = make(
    <>
        <circle cx="12" cy="12" r="8.5" />
        <circle cx="8.5" cy="10.5" r="1" />
        <circle cx="12" cy="8" r="1" />
        <circle cx="15.5" cy="10.5" r="1" />
    </>,
);
export const KShield = make(<path d="M12 3l7 3v5c0 4.5-3 8-7 10-4-2-7-5.5-7-10V6l7-3z" />);
/** «Доступ» of the character's panel: the shield with a tick. */
export const KShieldCheck = make(<path d="M12 3l7 3v5c0 4.5-3 8-7 10-4-2-7-5.5-7-10V6l7-3zM9 12l2.2 2.2L15.5 10" />);
export const KUpdates = KRefresh;
export const KCode = make(<path d="M8 8l-4 4 4 4M16 8l4 4-4 4M13.5 5l-3 14" />);
/** A branch of code a work made («Результаты», docs/plans/projects-board.md §8). */
export const KBranch = make(
    <>
        <circle cx="7" cy="5.5" r="2" />
        <circle cx="7" cy="18.5" r="2" />
        <circle cx="17" cy="7.5" r="2" />
        <path d="M7 7.5v9M17 9.5c0 4.5-6 3.5-9.2 7.2" />
    </>,
);

// The head of a sheet that asks before a step (docs/plans/landing-chat-tasks.md, §5): what the step is about.
/** A ticket: its stub split off by a dotted line. */
export const KTicket = make(
    <>
        <path d="M4 7h16v3a2 2 0 0 0 0 4v3H4v-3a2 2 0 0 0 0-4V7z" />
        <path d="M14 7v10" stroke-dasharray="2 2.5" />
    </>,
);
export const KCart = make(
    <>
        <path d="M3 4h2l2.2 10.5a1.5 1.5 0 0 0 1.5 1.2h8.6a1.5 1.5 0 0 0 1.5-1.2L20.5 8H6.2" />
        <circle cx="9.5" cy="19.5" r="1.2" />
        <circle cx="17" cy="19.5" r="1.2" />
    </>,
);
/** A trip: a suitcase. */
export const KTrip = make(
    <>
        <rect x="4" y="8" width="16" height="11" rx="2" />
        <path d="M9 8V6a1.5 1.5 0 0 1 1.5-1.5h3A1.5 1.5 0 0 1 15 6v2M9 12v3M15 12v3" />
    </>,
);
export const KLetter = make(
    <>
        <rect x="3.5" y="5.5" width="17" height="13" rx="2" />
        <path d="M4 7l8 6 8-6" />
    </>,
);
/** A command the agent's box runs: a prompt. */
export const KCommand = make(
    <>
        <rect x="3.5" y="4.5" width="17" height="15" rx="2" />
        <path d="M7.5 10l2.5 2-2.5 2M12.5 15h4" />
    </>,
);

// Tasks and what they make (docs/plans/task-threads.md, section 10)
export const KBulb = make(<path d="M9 18h6M10 21h4M12 3a6 6 0 0 0-3.7 10.7c.6.5.9 1.2.9 2h5.6c0-.8.3-1.5.9-2A6 6 0 0 0 12 3z" />);
/** «Показать место»: a sight over a page. */
export const KSpot = make(
    <>
        <circle cx="12" cy="12" r="6" />
        <path d="M12 3v4M12 17v4M3 12h4M17 12h4" />
    </>,
);
export const KSave = make(<path d="M5 5h11l3 3v11H5V5zM8 5v5h7V5M8 19v-5h8v5" />);
export const KFilter = make(<path d="M4 7h16M7 12h10M10 17h4" />);
export const KPage = make(
    <>
        <rect x="3.5" y="4.5" width="17" height="15" rx="2.5" />
        <path d="M3.5 9h17M6.8 6.8h.01M9.3 6.8h.01" />
    </>,
);
export const KTable = make(
    <>
        <rect x="3.5" y="4.5" width="17" height="15" rx="2.5" />
        <path d="M3.5 9.5h17M3.5 14.5h17M9.5 9.5v10" />
    </>,
);
export const KPicture = make(
    <>
        <rect x="3.5" y="4.5" width="17" height="15" rx="2.5" />
        <circle cx="9" cy="10" r="1.5" />
        <path d="M4 17l5-4 3.5 2.5L16 12l4.5 4" />
    </>,
);
