// Small views that run a page of their own (a page a task made, a connection's window, a widget): drawn only while they
// are on the screen, eight at most at once (docs/plans/task-threads.md, section 6). The rest wait with their mark.

import { useEffect, useRef, useState } from 'preact/hooks';

const SEATS = 8;
const seated = new Set<object>();
let queue: Array<() => void> = [];

function next(): void {
    while (seated.size < SEATS && queue.length > 0) queue.shift()!();
}

/** Whether this view may run now: it is on the screen (or close to it), and there is a place for it. */
export function useSeat<T extends Element>(wants: boolean): [{ current: T | null }, boolean] {
    const box = useRef<T>(null);
    const [near, setNear] = useState(false);
    const [runs, setRuns] = useState(false);
    useEffect(() => {
        const node = box.current;
        if (!wants || !node) return setNear(false);
        if (typeof IntersectionObserver === 'undefined') return setNear(true);
        const look = new IntersectionObserver((seen) => setNear(seen[seen.length - 1].isIntersecting), { rootMargin: '120px' });
        look.observe(node);
        return () => look.disconnect();
    }, [wants]);
    useEffect(() => {
        if (!near) return;
        const me = {};
        const sit = () => {
            seated.add(me);
            setRuns(true);
        };
        queue.push(sit);
        next();
        return () => {
            queue = queue.filter((one) => one !== sit);
            seated.delete(me);
            setRuns(false);
            next();
        };
    }, [near]);
    return [box, runs];
}
