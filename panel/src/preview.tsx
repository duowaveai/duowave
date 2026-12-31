// Служебная страница-превью всех рисунков станций: собирается вручную (esbuild), в панель не входит.
// Назначение — глазами проверить новый силуэт и анимацию до того, как их увидит пульт:
//   node_modules/.bin/esbuild src/preview.tsx --bundle --jsx=automatic --jsx-import-source=preact --loader:.webp=file --loader:.png=file --loader:.mp3=file --define:import.meta.glob=Object --outfile=<папка>/preview.js
// и открыть рядом html с <link rel="stylesheet" href="preview.css"> и <script src="preview.js">.
// Адрес: ?only=lite2,max — только эти модели, ?w=210 — ширина рисунка, ?stage=idle,think — состояния, ?color=sand — цвет, ?light — светлая.

import { render } from 'preact';

import { MODELS } from './stations/models';
import { PICTURES } from './stations/pictures';
import './stations/stations.css';
import type { StationStage } from './stations/types';

const CLOCKS: Record<string, boolean[]> = { lite2: [true, false], mini2: [true, false], mini3: [true, false] };

/** Every model in every colour its picture has; those sold without a clock too are shown both ways. */
const CARDS = Object.keys(MODELS).map((id) => ({ id, colors: Object.keys(PICTURES[id].colors), clock: CLOCKS[id] ?? [true] }));

const STAGES: StationStage[] = ['idle', 'listen', 'think', 'speak'];
const RING = '#B6F36A';

function App() {
    const params = new URLSearchParams(location.search);
    const only = params.get('only');
    const big = Number(params.get('w') ?? 130);
    const stages = params.get('stage')?.split(',') ?? STAGES;
    const light = params.has('light');
    const wanted = params.get('color');
    return (
        <main style={`display: grid; grid-template-columns: repeat(auto-fill, minmax(${big * 4 + 50}px, 1fr)); gap: 16px; padding: 24px; background: ${light ? '#eceef2' : '#10151c'}; color: ${light ? '#1b1d22' : '#e8edf4'}; --station-shadow: ${light ? 0.22 : 0.5};`}>
            {CARDS.filter((card) => !only || only.split(',').includes(card.id)).map((card) => {
                const { Art, Glyph, title } = MODELS[card.id];
                return (
                    <section key={card.id} style={`background: ${light ? '#ffffff' : '#1a2230'}; border-radius: 14px; padding: 12px;`}>
                        <h2 style="margin: 0 0 8px; font: 600 15px/1.3 system-ui; display: flex; gap: 8px; align-items: center;">
                            <Glyph color={card.colors[0]} /> <Glyph color={card.colors[0]} size={18} /> {title}
                        </h2>
                        <div style="display: flex; gap: 6px;">
                            {(stages as StationStage[]).map((stage) => (
                                <div key={stage} style={{ width: `${big}px` }}>
                                    <Art skin={wanted ?? card.colors[0]} clock={card.clock[0]} sticker={card.id === 'lite2' && !wanted} ring={RING} stage={stage} />
                                    <div style="font: 11px/1.4 system-ui; opacity: 0.7; text-align: center;">{stage}</div>
                                </div>
                            ))}
                        </div>
                        <div style="display: flex; gap: 6px; flex-wrap: wrap; align-items: end; margin-top: 6px;">
                            {card.clock.map((clock) =>
                                card.colors.map((color) => (
                                    <div key={`${clock}-${color}`} style="width: 64px;">
                                        <Art skin={color} clock={clock} ring={RING} stage="idle" />
                                        <div style="font: 10px/1.3 system-ui; opacity: 0.6; text-align: center;">
                                            {color}
                                            {clock ? ' ⏰' : ''}
                                        </div>
                                    </div>
                                )),
                            )}
                            <div style="width: 64px;">
                                <Art skin={card.colors[0]} clock={card.clock[0]} ring={RING} stage="idle" offline />
                                <div style="font: 10px/1.3 system-ui; opacity: 0.6; text-align: center;">offline</div>
                            </div>
                        </div>
                    </section>
                );
            })}
        </main>
    );
}

render(<App />, document.body);
