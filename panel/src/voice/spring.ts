// Springs that add up, for the voice island's shape (voice/pill.tsx). Ported from drip's DripCore/Spring.swift
// (github.com/jrnxf/drip, MIT, © 2026 Colby Thomas; THIRD_PARTY.md).
//
// A spring is described as Apple describes one: how long it takes to look settled and how much it bounces, the same
// parameters as SwiftUI's `spring(duration:bounce:)` and `CASpringAnimation(perceptualDuration:bounce:)`. A value that
// gets a new target does not restart: a spring towards the new target is added on top of the ones still running, so
// the value keeps its place and its speed through any interruption (owner 01.12: the island lagged and flickered when
// its state changed mid-move; CSS transitions start again from rest).

/** A damped spring: seconds until it looks settled, and 0 (no overshoot) up to below 1. */
export interface Spring {
    duration: number;
    bounce: number;
}

/** Progress from 0 towards 1, `time` seconds after the spring starts; above 1 while it overshoots. */
export function springProgress(spring: Spring, time: number): number {
    if (time <= 0) return 0;
    const natural = (2 * Math.PI) / spring.duration;
    const ratio = 1 - spring.bounce;
    if (ratio < 1) {
        const damped = natural * Math.sqrt(1 - ratio * ratio);
        const decay = Math.exp(-ratio * natural * time);
        return 1 - decay * (Math.cos(damped * time) + ((ratio * natural) / damped) * Math.sin(damped * time));
    }
    return 1 - Math.exp(-natural * time) * (1 + natural * time);
}

const settling = new Map<string, number>();

/** Seconds after which the spring stays within 0.1 % of its target. */
export function settlingTime(spring: Spring): number {
    const key = `${spring.duration}:${spring.bounce}`;
    const known = settling.get(key);
    if (known !== undefined) return known;
    const step = 0.001;
    let last = 0;
    for (let time = step; time < 4 * spring.duration + 1; time += step) {
        if (Math.abs(1 - springProgress(spring, time)) > 0.001) last = time;
    }
    settling.set(key, last + step);
    return last + step;
}

interface Part {
    change: number;
    spring: Spring;
    start: number;
    settled: number;
}

/** A value that springs towards each new target, keeping its velocity: a new target adds a spring, never restarts. */
export class SpringValue {
    private base: number;
    private parts: Part[] = [];

    constructor(value: number) {
        this.base = value;
    }

    /** Where the value ends up once every spring has settled. */
    get target(): number {
        return this.parts.reduce((sum, part) => sum + part.change, this.base);
    }

    /** Springs from wherever the value is heading towards `target`, starting at `at` (seconds). */
    animate(target: number, spring: Spring, at: number): void {
        const change = target - this.target;
        if (Math.abs(change) < 1e-6) return;
        this.parts.push({ change, spring, start: at, settled: settlingTime(spring) });
    }

    /** When the last spring settles, in seconds on the clock `animate` was given; null while none runs. */
    get end(): number | null {
        return this.parts.length ? Math.max(...this.parts.map((part) => part.start + part.settled)) : null;
    }

    /** Jumps to `value` with no motion. */
    jump(value: number): void {
        this.base = value;
        this.parts = [];
    }

    value(at: number): number {
        return this.parts.reduce((sum, part) => sum + part.change * springProgress(part.spring, at - part.start), this.base);
    }

    /** Whether every spring has settled by `at`; settled springs fold into the base, so the list stays short. */
    settled(at: number): boolean {
        const running = this.parts.filter((part) => at - part.start < part.settled);
        if (running.length !== this.parts.length) {
            this.base += this.parts.filter((part) => at - part.start >= part.settled).reduce((sum, part) => sum + part.change, 0);
            this.parts = running;
        }
        return running.length === 0;
    }
}

/**
 * The island's springs, the same numbers its CSS had (Vorssaint's feel, 28.11): growing, the width 0.44 s with a
 * bounce of 0.25 and the height 0.38 s with 0.22, the height leading; shrinking, 0.30 s and 0.26 s with no bounce.
 */
export const ISLAND_SPRINGS = {
    grow: { width: { duration: 0.44, bounce: 0.25 }, height: { duration: 0.38, bounce: 0.22 } },
    shrink: { width: { duration: 0.3, bounce: 0 }, height: { duration: 0.26, bounce: 0 } },
} as const;

/** A new state's mark lands with a small pop (drip's IslandUpdate: from 0.86 on a spring of 0.4 s, bounce 0.35). */
export const POP = { from: 0.86, spring: { duration: 0.4, bounce: 0.35 } as Spring };

/** The spring as keyframes of a Web Animation, sampled every 1/60 s up to its settling time. */
export function springKeyframes(spring: Spring, from: number, to: number, map: (value: number) => Keyframe): { frames: Keyframe[]; seconds: number } {
    const seconds = settlingTime(spring);
    const count = Math.max(2, Math.ceil(seconds * 60));
    const frames: Keyframe[] = [];
    for (let index = 0; index <= count; index++) {
        const progress = springProgress(spring, (index / count) * seconds);
        frames.push(map(from + (to - from) * progress));
    }
    return { frames, seconds };
}
