// The choice of the home's time zone: a search over every zone the browser knows, by the country or the city in the
// panel's language («Португалия»), by the zone's own name («Europe/Lisbon») and by its offset («GMT+7»).

import { useMemo, useState } from 'preact/hooks';

import { locale, tr } from '../i18n';
import { KCheck, KGlobe } from '../kit/icons';
import { Row, RowGroup, SearchField } from '../kit/parts';
import { timeIn } from '../stations/clock';
import { Sheet } from '../ui/sheet';

/** How many are shown at once: a search narrows the rest. */
const SHOWN = 60;

export interface Zone {
    id: string;
    /** «Таиланд», «Нью-Йорк». */
    place: string;
    /** «Индокитай», «Восточная Америка». */
    region: string;
    /** «GMT+7». */
    offset: string;
}

function part(zone: string, style: 'shortGeneric' | 'longGeneric' | 'shortOffset', at: Date): string {
    const name = new Intl.DateTimeFormat(locale(), { timeZone: zone, timeZoneName: style }).formatToParts(at);
    return name.find((piece) => piece.type === 'timeZoneName')?.value ?? '';
}

const cityOf = (zone: string): string => (zone.split('/').pop() ?? zone).replace(/_/g, ' ');

/** A zone in the panel's language; a name the browser does not know is said as it is. */
export function zoneOf(id: string, at = new Date()): Zone {
    try {
        const [place, region, offset] = [part(id, 'shortGeneric', at), part(id, 'longGeneric', at), part(id, 'shortOffset', at)];
        // An abbreviation («ET», «WEZ») says no place: the city does.
        const named = place && !/^[A-Z]{2,5}$/.test(place) && !/^(GMT|UTC)/.test(place);
        return { id, place: named ? place : cityOf(id), region, offset };
    } catch {
        return { id, place: cityOf(id), region: '', offset: '' };
    }
}

/** «Португалия, Lisbon», «Нью-Йорк»: the city by its own name when the place is the country. */
export const zoneTitle = (zone: Zone): string => (zone.place.toLowerCase().includes(cityOf(zone.id).toLowerCase()) ? zone.place : `${zone.place}, ${cityOf(zone.id)}`);

const two = (n: number) => String(n).padStart(2, '0');

export function zoneClock(id: string | undefined, at = new Date()): string {
    const { hours, minutes } = timeIn(at, id);
    return new Intl.DateTimeFormat(locale(), { hour: '2-digit', minute: '2-digit', timeZone: 'UTC' }).format(new Date(`2026-01-01T${two(hours)}:${two(minutes)}:00Z`));
}

export function ZoneSheet({ chosen, own, ownTitle, onPick, onClose }: { chosen: string | null; own: string | null; ownTitle: string; onPick: (zone: string) => void; onClose: () => void }) {
    const t = tr.time;
    const [query, setQuery] = useState('');
    const zones = useMemo(() => {
        const at = new Date();
        const names = typeof Intl.supportedValuesOf === 'function' ? Intl.supportedValuesOf('timeZone') : [];
        return names.map((id) => zoneOf(id, at)).sort((a, b) => zoneTitle(a).localeCompare(zoneTitle(b), locale()));
    }, []);
    const asked = query.trim().toLowerCase().replace(/ё/g, 'е');
    const found = asked
        ? zones.filter((zone) => `${zone.place} ${zone.region} ${zone.id.replace(/_/g, ' ')} ${zone.offset}`.toLowerCase().replace(/ё/g, 'е').includes(asked))
        : zones;
    const tick = <KCheck size={18} />;
    return (
        <Sheet title={t.zone} about={t.zoneAbout} onClose={onClose}>
            <SearchField value={query} onInput={setQuery} placeholder={t.zoneSearch} autoFocus />
            <div class="k-zone-list">
                <RowGroup>
                    {!asked && own && (
                        <Row icon={<KGlobe size={18} />} title={ownTitle} sub={zoneTitle(zoneOf(own))} value={zoneClock(own)} end={!chosen && tick} chevron={false} onClick={() => onPick('')} />
                    )}
                    {found.slice(0, SHOWN).map((zone) => (
                        <Row
                            key={zone.id}
                            compact
                            title={zoneTitle(zone)}
                            sub={[zone.region !== zone.place && zone.region, zone.offset].filter(Boolean).join(', ')}
                            value={zoneClock(zone.id)}
                            end={chosen === zone.id && tick}
                            chevron={false}
                            onClick={() => onPick(zone.id)}
                        />
                    ))}
                </RowGroup>
            </div>
            <p class="k-small">{found.length === 0 ? t.zoneNotFound : found.length > SHOWN ? t.zoneMore(SHOWN) : ' '}</p>
        </Sheet>
    );
}
