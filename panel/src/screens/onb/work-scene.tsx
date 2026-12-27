// The picture of «Кто делает работу» (docs/plans/onboarding-simple.md): one request goes to DiVi, DiVi hands the weekend
// to its agent and the site to the person's own program, and both results come back. A story of nine seconds in a loop,
// CSS alone (ui/onb-scene.css). The programs found here take turns, a round each; none found, it is Claude Code. The
// light agent has commands where the full one has a browser. It is a dark screen in both themes. For a screen reader it
// is one picture with one sentence; with «Уменьшить движение» the last frame stands still.
//
// On a phone the wide picture would be too small to read, so the same story goes in four frames, one after another, as
// stories do: the request, DiVi who gives it out, the ones who work, the results. A press turns to the next frame, on
// the left third to the one before.

import type { ComponentChildren } from 'preact';
import { useEffect, useRef, useState } from 'preact/hooks';

import { tr } from '../../i18n';
import { KAgent, KCheck, KCode, KComputer, KFolder, KGlobe, KPendant, KPhone, KSpeaker, KWatch } from '../../kit/icons';
import { DuoWaveMark } from '../../ui/duowave';
import { ToolMark } from './tools';
import '../../ui/onb-scene.css';

/** The size it is drawn in; the frame scales it to the width it has. */
const WIDTH = 1152;
/** Narrower than this the words of the wide picture are too small: the frames instead. */
const NARROW = 780;

/** A program of the picture: its id and title as the gateway names it. */
export interface SceneProgram {
    id: string;
    title: string;
}
const USUAL: SceneProgram = { id: 'claude-code', title: 'Claude Code' };

/** Where DuoWave hears: the devices around DiVi, lit one after another (the owner, 28.12: it listens everywhere). */
const HEARS = [KPhone, KWatch, KSpeaker, KComputer, KPendant];
function Devices() {
    return (
        <>
            {HEARS.map((Icon, index) => (
                <span key={index} class={`ws-hears is-${index + 1}`}>
                    <Icon size={15} />
                </span>
            ))}
        </>
    );
}

/** What a hand of the agent does, with its ✓. */
function Hand({ at, icon, who, does }: { at: 'c' | 'd'; icon: ComponentChildren; who: string; does: string }) {
    return (
        <span class={`ws-hand at-${at}`}>
            <i>{icon}</i>
            <b>{who}</b>
            <span>{does}</span>
            <em>
                <KCheck size={11} />
            </em>
        </span>
    );
}

/** Saturday and Sunday, drawn: a park with a wheel, the sea with a boat. */
function Weekend() {
    return (
        <svg width="250" height="50" viewBox="0 0 250 50" preserveAspectRatio="xMidYMid slice">
            <defs>
                <linearGradient id="ws-day" x1="0" y1="0" x2="0" y2="1">
                    <stop offset="0" stop-color="#7DBDF2" />
                    <stop offset="1" stop-color="#D6EEFC" />
                </linearGradient>
                <linearGradient id="ws-dusk" x1="0" y1="0" x2="0" y2="1">
                    <stop offset="0" stop-color="#F58F6C" />
                    <stop offset="1" stop-color="#FFD79A" />
                </linearGradient>
            </defs>
            <rect width="125" height="50" fill="url(#ws-day)" />
            <circle cx="106" cy="13" r="7" fill="#FFDB5C" />
            <g fill="none" stroke="#FFFFFF" stroke-width="1.6">
                <circle cx="78" cy="22" r="14" />
                <path d="M78 8v28M64 22h28M68.1 12.1l19.8 19.8M87.9 12.1L68.1 31.9" />
                <path d="M78 22l-8 22M78 22l8 22" stroke-width="2" />
            </g>
            <circle cx="78" cy="8" r="2.4" fill="#E9573F" />
            <circle cx="92" cy="22" r="2.4" fill="#F5B72E" />
            <circle cx="64" cy="22" r="2.4" fill="#F5B72E" />
            <circle cx="68" cy="12" r="2.4" fill="#7A5BD6" />
            <circle cx="88" cy="12" r="2.4" fill="#7A5BD6" />
            <circle cx="68" cy="32" r="2.4" fill="#E9573F" />
            <circle cx="88" cy="32" r="2.4" fill="#E9573F" />
            <path d="M0 38c18-8 36-7 54-2s46 6 71-3v17H0z" fill="#7CC27C" />
            <path d="M0 45c26-7 48-5 70-2s40 2 55-2v9H0z" fill="#4C9F5E" />
            <path d="M20 45v-9M34 46v-7M110 44v-8" stroke="#6B4A32" stroke-width="2.4" />
            <circle cx="20" cy="32" r="7" fill="#2F7F48" />
            <circle cx="34" cy="36" r="5.4" fill="#3C9155" />
            <circle cx="110" cy="32" r="6.4" fill="#2F7F48" />
            <g transform="translate(125 0)">
                <rect width="125" height="50" fill="url(#ws-dusk)" />
                <circle cx="52" cy="33" r="12" fill="#FFF1C4" />
                <path d="M0 33h125v17H0z" fill="#2F6FA8" />
                <path d="M40 36.5h24M44 40.5h16M48 44.5h8" stroke="#FFE3A8" stroke-width="1.8" stroke-linecap="round" />
                <path d="M84 6v29" stroke="#5A3326" stroke-width="1.8" />
                <path d="M86 7c9 7 14 15 15 24H86z" fill="#FFFFFF" />
                <path d="M82 12c-7 6-11 12-12 19h12z" fill="#FFE9DC" />
                <path d="M66 34h40l-6 8H73z" fill="#8C3F2B" />
                <path d="M56 45c4-2.4 8-2.4 12 0s8 2.4 12 0 8-2.4 12 0 8 2.4 12 0" stroke="#8FC0E6" stroke-width="1.6" stroke-linecap="round" fill="none" />
            </g>
        </svg>
    );
}

/** The agent with what it works by: a browser, or commands for the light one, and files. */
function AgentAtWork({ light }: { light: boolean }) {
    const t = tr.onbSteps.scene;
    return (
        <div class="ws-agent">
            <span class="ws-agent-who">
                <i>
                    <KAgent size={29} />
                </i>
                {t.agent}
            </span>
            <svg width="34" height="98" viewBox="0 0 34 98">
                <path d="M1 38h7c10 0 7-11 16-11h8M1 38h7c12 0 5 32 16 32h8" />
            </svg>
            <span class="ws-hands">
                {light ? (
                    <Hand at="c" icon={<KCode size={15} />} who={t.commands} does={t.commandsDo} />
                ) : (
                    <Hand at="c" icon={<KGlobe size={15} />} who={t.browser} does={t.browserDoes} />
                )}
                <Hand at="d" icon={<KFolder size={15} />} who={t.files} does={t.filesDo} />
            </span>
        </div>
    );
}

/** The person's own program at the site. */
function ProgramAtWork({ program }: { program: SceneProgram }) {
    return (
        <div class="ws-program at-e">
            <i>
                <ToolMark id={program.id} title={program.title} size={18} />
            </i>
            <b>{program.title}</b>
            <span>{tr.onbSteps.scene.programDoes}</span>
            <em>
                <KCheck size={11} />
            </em>
        </div>
    );
}

/** What comes back: the weekend's plan as a card, and a line that the site works. */
function Results({ program }: { program: SceneProgram }) {
    const t = tr.onbSteps.scene;
    return (
        <>
            <div class="ws-plan at-f">
                <Weekend />
                <span class="ws-day">{t.saturday}</span>
                <span class="ws-day is-second">{t.sunday}</span>
                <span class="ws-days">
                    <span>
                        <b>{t.saturdayPlan}</b>
                        <small>{t.saturdayTime}</small>
                    </span>
                    <span>
                        <b>{t.sundayPlan}</b>
                        <small>{t.sundayTime}</small>
                    </span>
                </span>
            </div>
            <div class="ws-fixed at-f">
                <i>
                    <ToolMark id={program.id} title={program.title} size={16} />
                </i>
                <span>
                    <small>{program.title}</small>
                    <b>{t.fixed}</b>
                </span>
                <em>
                    <KCheck size={12} />
                </em>
            </div>
        </>
    );
}

function Request({ program }: { program: SceneProgram }) {
    const t = tr.onbSteps.scene;
    return (
        <>
            {t.ask1}
            <br />
            {t.askAnd} <b>{program.title}</b>
            <br />
            {t.ask2}
        </>
    );
}

export function WorkScene({ programs, light }: { programs: SceneProgram[]; light: boolean }) {
    const t = tr.onbSteps.scene;
    const box = useRef<HTMLDivElement>(null);
    const [width, setWidth] = useState(WIDTH);
    useEffect(() => {
        const node = box.current;
        if (!node) return;
        const fit = () => setWidth(node.clientWidth || WIDTH);
        fit();
        const watch = new ResizeObserver(fit);
        watch.observe(node);
        return () => watch.disconnect();
    }, []);
    // The next program comes when the loop begins again: everything is out of sight then.
    const turns = programs.length > 0 ? programs.slice(0, 4) : [USUAL];
    const [round, setRound] = useState(0);
    const program = turns[round % turns.length];
    const next = () => setRound((n) => n + 1);
    const narrow = width < NARROW;
    return (
        <div ref={box} class={`ws${narrow ? ' is-frames' : ''}`} role="img" aria-label={t.said(program.title)} style={{ '--ws-scale': Math.min(1, width / WIDTH) }}>
            {narrow ? <Frames program={program} light={light} onRound={next} /> : <Wide program={program} light={light} onRound={next} />}
        </div>
    );
}

interface StoryProps {
    program: SceneProgram;
    light: boolean;
    /** The story begins again. */
    onRound: () => void;
}

/** The whole story at once, for a computer's window. */
function Wide({ program, light, onRound }: StoryProps) {
    const t = tr.onbSteps.scene;
    return (
        <div class="ws-in" aria-hidden="true">
            <div class="ws-ask at-a" onAnimationIteration={onRound}>
                <Request program={program} />
            </div>
            <span class="ws-wire is-ask" />
            <span class="ws-ring" />
            <span class="ws-divi">
                <DuoWaveMark size={104} />
                <Devices />
            </span>
            <svg class="ws-fork" width="66" height="148" viewBox="0 0 66 148">
                <path d="M2 74h14c18 0 14-27 32-27h16M2 74h14c18 0 14 50 32 50h16" />
            </svg>
            <AgentAtWork light={light} />
            <ProgramAtWork program={program} />
            <span class="ws-wire is-plan" />
            <span class="ws-wire is-site" />
            <Results program={program} />
            {(
                [
                    [21, 200, t.you, t.youSub],
                    [229, 210, t.divi, t.diviSub],
                    [458, 346, t.work, t.workSub],
                    [874, 250, t.get, t.getSub],
                ] as const
            ).map(([left, width, title, sub]) => (
                <span key={left} class="ws-stop" style={{ left: `${left}px`, width: `${width}px` }}>
                    <b>{title}</b>
                    {sub}
                </span>
            ))}
        </div>
    );
}

/** How long each frame stands, in seconds. */
const STANDS = [2.8, 2.6, 3.4, 4.2];
const LAST = STANDS.length - 1;

/** The same story a frame at a time, for a phone. The bar of the frame shown fills up, and its end turns the frame. */
function Frames({ program, light, onRound }: StoryProps) {
    const t = tr.onbSteps.scene;
    // Nothing moves by itself with «Уменьшить движение»: the results stand, a press turns the frames.
    const [at, setAt] = useState(() => (window.matchMedia('(prefers-reduced-motion: reduce)').matches ? LAST : 0));
    const turn = (by: 1 | -1) => {
        if (by === 1 && at === LAST) onRound();
        setAt((at + by + STANDS.length) % STANDS.length);
    };
    const words = [
        [t.you, t.youSub],
        [t.divi, t.diviSub],
        [t.work, t.workSub],
        [t.get, t.getSub],
    ][at];
    return (
        <div
            class="wf"
            aria-hidden="true"
            onClick={(event) => {
                const frame = (event.currentTarget as HTMLElement).getBoundingClientRect();
                turn(event.clientX - frame.left < frame.width / 3 ? -1 : 1);
            }}
        >
            <span class="wf-bars">
                {STANDS.map((seconds, index) => (
                    <i key={index} class={index < at ? 'is-past' : index === at ? 'is-now' : undefined}>
                        {index === at && <u style={{ animationDuration: `${seconds}s` }} onAnimationEnd={() => turn(1)} />}
                    </i>
                ))}
            </span>
            <div key={at} class={`wf-frame is-${at + 1}`}>
                {at === 0 && (
                    <>
                        <span class="wf-ask">
                            <Request program={program} />
                        </span>
                        <DuoWaveMark size={72} />
                    </>
                )}
                {at === 1 && (
                    <>
                        <span class="wf-divi">
                            <DuoWaveMark size={84} />
                            <Devices />
                        </span>
                        <svg class="ws-fork" width="44" height="116" viewBox="0 0 44 116">
                            <path d="M2 58h6c16 0 8-30 24-30h10M2 58h6c16 0 8 30 24 30h10" />
                        </svg>
                        <span class="wf-who">
                            <span>
                                <i class="is-agent">
                                    <KAgent size={24} />
                                </i>
                                <b>{t.agent}</b>
                            </span>
                            <span>
                                <i>
                                    <ToolMark id={program.id} title={program.title} size={22} />
                                </i>
                                <b>{program.title}</b>
                            </span>
                        </span>
                    </>
                )}
                {at === 2 && (
                    <>
                        <AgentAtWork light={light} />
                        <ProgramAtWork program={program} />
                    </>
                )}
                {at === 3 && <Results program={program} />}
            </div>
            <span key={`words-${at}`} class="wf-words">
                <b>{words[0]}</b>
                {words[1]}
            </span>
        </div>
    );
}

/** What the full agent does: a page and a hand that presses its button. */
export function FullPicture() {
    return (
        <span class="ws-pic is-full" aria-hidden="true">
            <span class="ws-pic-bar">
                <KGlobe size={13} />
                <i />
            </span>
            <span class="ws-pic-tiles">
                <i />
                <i />
                <i />
            </span>
            <span class="ws-pic-button" />
            <svg width="16" height="16" viewBox="0 0 16 16">
                <path d="M2 1l11 6.6-5 1.1 3 5.6-2.2 1.1-3-5.6L2 13z" />
            </svg>
        </span>
    );
}

/** What the light agent does: commands, one line after another. */
export function LightPicture() {
    return (
        <span class="ws-pic is-light" aria-hidden="true">
            {[1, 2, 3].map((line) => (
                <span key={line}>
                    <svg width="11" height="11" viewBox="0 0 24 24">
                        <path d="M8 6l6 6-6 6" />
                    </svg>
                    <i class={`is-${line}`} />
                </span>
            ))}
        </span>
    );
}
