// What a result's page and the panel that shows it tell each other (client/result_pages.rs; panel/src/results/page-frame.tsx).
// The gateway puts this first into each of the page's own HTML files. The page has no origin, no network and no way out
// of its frame, so what it needs of the outside is asked of the panel, and the panel asks the person.
//
// The page says `{duowavePage: …}`: `{is: 'asked', host}` — it wanted an address and did not get it; `{is: 'link', href}`
// — a link out of it was pressed; `{is: 'place', text, path}` — the part the person showed; `{is: 'key', key: 'Escape'}`.
// The panel says `{duowavePick: true | false, accent}`: «Показать место» is on or off, its frame in the panel's own
// colour, for it is the panel's mark on somebody else's page.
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

    // ───────── «Показать место» ─────────

    var frame = null;
    var shown = null;
    var hand = null;

    function outline(element) {
        shown = element;
        var box = element.getBoundingClientRect();
        frame.style.display = box.width && box.height ? 'block' : 'none';
        frame.style.left = box.left + 'px';
        frame.style.top = box.top + 'px';
        frame.style.width = box.width + 'px';
        frame.style.height = box.height + 'px';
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
        outline(under(event));
    }

    function pressed(event) {
        hold(event);
        if (event.type !== 'click') return;
        var element = under(event);
        pick(false);
        tell({ is: 'place', text: words(element), path: path(element) });
    }

    function pick(on, accent) {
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
        frame = document.createElement('div');
        frame.setAttribute('aria-hidden', 'true');
        frame.style.cssText =
            'position:fixed;z-index:2147483647;pointer-events:none;display:none;box-sizing:border-box;' +
            'border:2px solid;border-radius:6px';
        frame.style.borderColor = accent;
        frame.style.background = 'color-mix(in srgb, ' + accent + ' 12%, transparent)';
        document.documentElement.appendChild(frame);
    }

    window.addEventListener('scroll', function () {
        if (shown) outline(shown);
    }, true);
    function heard(said) {
        if (!said || typeof said.duowavePick !== 'boolean') return;
        var accent = String(said.accent || '');
        pick(said.duowavePick, CSS.supports('color', accent) ? accent : 'Highlight');
    }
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
        if (frame) pick(false);
        tell({ is: 'key', key: 'Escape' });
    });
})();
