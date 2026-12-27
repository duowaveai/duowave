// What a result's page and the panel that shows it tell each other (client/result_pages.rs; panel/src/results/page-frame.tsx).
// The gateway puts this first into each of the page's own HTML files. The page has no origin, no network and no way out
// of its frame, so what it needs of the outside is asked of the panel, and the panel asks the person.
//
// The page says `{duowavePage: …}`: `{is: 'asked', host}` — it wanted an address and did not get it; `{is: 'link', href}`
// — a link out of it was pressed; `{is: 'place', text, path}` — the part the person showed; `{is: 'mark', n}` — a number
// on it was pressed; `{is: 'key', key: 'Escape'}`.
// The panel says `{duowavePick: true | false, stay, accent}`: a press shows a part, or no more; without `stay` the first
// press ends it. `accent`: the frame's colour, where the one who shows the page has its own. And `{duowaveMarks: [{n,
// path, text, now}]}` (docs/plans/file-marks.md): the numbers of the marks stand on their parts, and the one that is
// `now` is shown and framed; `n` 0 is a part that has no number yet. An empty list takes them off.
//
// On a phone the app shows the page as a web view's own document, in no frame. Then the app is the one who shows it: it
// puts `window.duowaveHost` there before the page's code, an object as Android's `addWebMessageListener` makes one
// (`postMessage(text)`, `onmessage`), and both say the same as JSON (docs/plans/phone-tasks/README.md).
(function () {
    'use strict';
    var panel = window.parent;
    var app = panel === window ? window.duowaveHost : null;
    if (panel === window && !app) return;
    function tell(what) {
        if (app) app.postMessage(JSON.stringify({ duowavePage: what }));
        else panel.postMessage({ duowavePage: what }, '*');
    }

    var asked = {};
    document.addEventListener('securitypolicyviolation', function (event) {
        var to;
        try {
            to = new URL(event.blockedURI);
        } catch (_) {
            return; // not an address: a frame, a form
        }
        if (!to.host || to.host === location.host || asked[to.host]) return;
        asked[to.host] = true;
        tell({ is: 'asked', host: to.host });
    });

    // A link's word: a link in a drawing (SVG) keeps it one step deeper.
    function plain(value) {
        return value && value.baseVal !== undefined ? value.baseVal : value;
    }

    // After the page's own handlers: a press they took is theirs.
    window.addEventListener('click', function (event) {
        if (event.defaultPrevented || event.button || !event.target.closest) return;
        // In the text, in a drawing, on a picture's map.
        var link = event.target.closest('a, area');
        var href = link && plain(link.href);
        if (!href) return;
        var to;
        try {
            to = new URL(href, document.baseURI);
        } catch (_) {
            return;
        }
        if (to.protocol === 'javascript:') return;
        if (to.origin === new URL(location.href).origin) {
            // A page beside it: in the same frame, there is no other.
            var target = plain(link.target);
            if (target && target !== '_self') {
                event.preventDefault();
                location.href = to.href;
            }
            return;
        }
        event.preventDefault();
        if (/^(https?|mailto|tel):$/.test(to.protocol)) tell({ is: 'link', href: to.href });
    });

    // ───────── A part shown by a press ─────────

    // The marks have one look on whatever they stand: black, and this for the one that is meant.
    var LIME = '#b6f36a';

    var frame = null;
    var shown = null;
    var hand = null;
    var stays = false;

    function over(css) {
        var made = document.createElement('div');
        made.setAttribute('data-duowave', '');
        made.style.cssText = 'all:initial;position:fixed;z-index:2147483647;pointer-events:none;box-sizing:border-box;' + css;
        document.documentElement.appendChild(made);
        return made;
    }

    function around(box, element) {
        var seen = element.getBoundingClientRect();
        box.style.display = seen.width && seen.height ? 'block' : 'none';
        box.style.left = seen.left + 'px';
        box.style.top = seen.top + 'px';
        box.style.width = seen.width + 'px';
        box.style.height = seen.height + 'px';
    }

    function outline(element) {
        shown = element;
        around(frame, element);
    }

    function ours(element) {
        return !!(element && element.closest && element.closest('[data-duowave]'));
    }

    function under(event) {
        var found = document.elementFromPoint(event.clientX, event.clientY);
        return found && found !== document.documentElement ? found : document.body;
    }

    // From the nearest named part: `main > section:nth-of-type(2) > h2`.
    function path(element) {
        var parts = [];
        for (var at = element; at && at.nodeType === 1 && parts.length < 6; at = at.parentElement) {
            var name = at.localName;
            if (at.id) {
                parts.unshift(name + '#' + at.id);
                break;
            }
            var alike = at.parentElement
                ? Array.prototype.filter.call(at.parentElement.children, function (one) {
                      return one.localName === name;
                  })
                : [];
            parts.unshift(alike.length > 1 ? name + ':nth-of-type(' + (alike.indexOf(at) + 1) + ')' : name);
            if (name === 'body') break;
        }
        return parts.join(' > ');
    }

    function words(element) {
        var said = element.innerText || element.getAttribute('alt') || element.getAttribute('aria-label') || '';
        return said.replace(/\s+/g, ' ').trim().slice(0, 200);
    }

    function hold(event) {
        event.preventDefault();
        event.stopImmediatePropagation();
    }

    function moved(event) {
        if (ours(event.target)) frame.style.display = 'none';
        else outline(under(event));
    }

    function pressed(event) {
        // A number of ours has its own press.
        if (ours(event.target)) return;
        hold(event);
        if (event.type !== 'click') return;
        var element = under(event);
        if (!stays) pick(false);
        tell({ is: 'place', text: words(element), path: path(element) });
    }

    function pick(on, accent, stay) {
        stays = !!stay;
        if (on === !!frame) return;
        var listen = on ? 'addEventListener' : 'removeEventListener';
        window[listen]('pointermove', moved, true);
        ['pointerdown', 'pointerup', 'mousedown', 'mouseup', 'click'].forEach(function (name) {
            window[listen](name, pressed, true);
        });
        // WebKit on a phone makes no click of a finger on plain words: something above them has to listen, and the
        // window does not count, and the cursor over them has to be the hand. Either alone is not enough.
        document.documentElement[listen]('click', hold);
        if (!on) {
            frame.remove();
            hand.remove();
            frame = shown = hand = null;
            return;
        }
        hand = document.createElement('style');
        hand.textContent = 'body, body * { cursor: pointer !important }';
        document.documentElement.appendChild(hand);
        frame = over('display:none;border:2px solid #111;border-radius:6px;box-shadow:0 0 0 1.5px rgba(255,255,255,.8)');
        frame.setAttribute('aria-hidden', 'true');
        if (accent) frame.style.borderColor = accent;
        frame.style.background = 'color-mix(in srgb, ' + (accent || LIME) + ' 18%, transparent)';
    }

    // ───────── The numbers of the marks ─────────

    var numbers = [];

    // The part by its path; a page made anew may have it elsewhere, then it is found by its words.
    function partOf(mark) {
        var found = null;
        try {
            found = mark.path ? document.querySelector(mark.path) : null;
        } catch (_) {
            // not a path of ours
        }
        if (!mark.text || (found && words(found) === mark.text)) return found;
        var named = /[a-z][a-z0-9-]*(?=[^>]*$)/.exec(String(mark.path || ''));
        var alike = named ? document.getElementsByTagName(named[0]) : [];
        for (var at = 0; at < alike.length && at < 2000; at += 1) if (words(alike[at]) === mark.text) return alike[at];
        return found;
    }

    function stand(mark) {
        if (!mark.part.isConnected) mark.part = partOf(mark.of) || mark.part;
        around(mark.box, mark.part);
        // The number of a part at the page's edge stays inside.
        if (!mark.sign) return;
        var seen = mark.part.getBoundingClientRect();
        mark.sign.style.left = seen.left < 14 ? '4px' : '-15px';
        mark.sign.style.top = seen.top + window.scrollY < 14 ? '4px' : '-15px';
    }

    function marks(list) {
        numbers.forEach(function (mark) {
            mark.box.remove();
        });
        numbers = [];
        list.slice(0, 60).forEach(function (of) {
            var part = of && typeof of === 'object' && partOf(of);
            if (!part) return;
            var n = Number(of.n) || 0;
            var box = over(
                'border:2px solid ' + (of.now ? LIME : '#111') + ';border-radius:9px;box-shadow:0 0 0 1.5px ' +
                    (of.now ? 'rgba(0,0,0,.55)' : 'rgba(255,255,255,.8)') + ';background:rgba(182,243,106,' + (of.now ? '.3' : '.12') + ')'
            );
            var sign = null;
            if (n > 0) {
                sign = document.createElement('button');
                sign.type = 'button';
                sign.textContent = String(n);
                sign.style.cssText =
                    'all:initial;position:absolute;width:26px;height:26px;box-sizing:border-box;border:2px solid ' + (of.now ? '#111' : '#fff') +
                    ';border-radius:50%;background:' + (of.now ? LIME : '#111') + ';color:' + (of.now ? '#0b0f0a' : '#fff') +
                    ';font:500 12px/22px system-ui,sans-serif;text-align:center;cursor:pointer;pointer-events:auto;box-shadow:0 2px 7px rgba(0,0,0,.4)';
                sign.addEventListener('click', function (event) {
                    hold(event);
                    tell({ is: 'mark', n: n });
                });
                box.appendChild(sign);
            }
            var mark = { of: of, part: part, box: box, sign: sign };
            numbers.push(mark);
            stand(mark);
            if (of.now && n > 0) seen(part);
        });
        if (numbers.length) follow();
    }

    function seen(part) {
        var box = part.getBoundingClientRect();
        if (box.top < 20 || box.bottom > window.innerHeight - 20) part.scrollIntoView({ block: 'center', behavior: 'smooth' });
    }

    // Pictures that came, a menu that opened, a scroll of any part: the numbers follow while there are some.
    var following = false;
    function follow() {
        if (following) return;
        following = true;
        requestAnimationFrame(function step() {
            following = numbers.length > 0;
            if (!following) return;
            numbers.forEach(stand);
            requestAnimationFrame(step);
        });
    }

    window.addEventListener('scroll', function () {
        if (shown) outline(shown);
    }, true);
    var last = null;
    function heard(said) {
        if (!said || typeof said !== 'object') return;
        if (typeof said.duowavePick === 'boolean') {
            var accent = String(said.accent || '');
            pick(said.duowavePick, CSS.supports('color', accent) ? accent : '', said.stay);
        }
        if (Array.isArray(said.duowaveMarks)) {
            last = said.duowaveMarks;
            if (document.body) marks(last);
        }
    }
    // Told before the page was there, and once more when its pictures have their place.
    ['DOMContentLoaded', 'load'].forEach(function (name) {
        window.addEventListener(name, function () {
            if (last) marks(last);
        });
    });
    if (app) {
        app.onmessage = function (event) {
            heard(JSON.parse(event.data));
        };
    } else {
        window.addEventListener('message', function (event) {
            if (event.source === panel) heard(event.data);
        });
    }
    window.addEventListener('keydown', function (event) {
        if (event.key !== 'Escape' || event.defaultPrevented) return;
        // With `stay` it is the one who shows the page who ends it.
        if (frame && !stays) pick(false);
        tell({ is: 'key', key: 'Escape' });
    });
})();
