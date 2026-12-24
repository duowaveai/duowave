// Runs first in every frame of the hidden window that draws a result for its small picture (shots.rs), and in no other
// window. The panel's page there (panel/src/results/shot.tsx) says `{duowaveStill: true}` once all is loaded: what moves
// comes to its end, pictures and letters are waited for, and the frame answers `{duowaveStill: 'done'}`.
(function () {
    'use strict';
    // The window is seen by nobody, and with the screen asleep a frame of the picture may never come: a page that draws
    // by frames gets one by the clock then.
    var ask = window.requestAnimationFrame.bind(window);
    var drop = window.cancelAnimationFrame.bind(window);
    var clocks = {};
    window.requestAnimationFrame = function (draw) {
        var id = 0;
        function run(at) {
            if (!(id in clocks)) return;
            clearTimeout(clocks[id]);
            delete clocks[id];
            drop(id);
            draw(at);
        }
        id = ask(run);
        clocks[id] = setTimeout(function () {
            run(performance.now());
        }, 120);
        return id;
    };
    window.cancelAnimationFrame = function (id) {
        clearTimeout(clocks[id]);
        delete clocks[id];
        drop(id);
    };

    function still() {
        var waits = [document.fonts && document.fonts.ready];
        Array.prototype.forEach.call(document.images, function (image) {
            // One further down that waits for its turn never comes.
            if (image.complete || image.loading === 'lazy') return;
            waits.push(
                new Promise(function (done) {
                    image.addEventListener('load', done);
                    image.addEventListener('error', done);
                })
            );
        });
        return Promise.all(waits).then(function () {
            // No bar for scrolling in a picture.
            var style = document.createElement('style');
            style.textContent = '*{scrollbar-width:none!important}*::-webkit-scrollbar{display:none!important}';
            document.documentElement.appendChild(style);
            (document.getAnimations ? document.getAnimations() : []).forEach(function (move) {
                try {
                    move.finish();
                } catch (_) {
                    move.cancel(); // it has no end
                }
            });
        });
    }

    if (window.parent === window) return;
    window.addEventListener('message', function (event) {
        if (event.source !== window.parent || !event.data || event.data.duowaveStill !== true) return;
        function done() {
            window.parent.postMessage({ duowaveStill: 'done' }, '*');
        }
        still().then(done, done);
    });
})();
