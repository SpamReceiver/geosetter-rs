<script lang="ts">
  import maplibregl from 'maplibre-gl';
  import { onMount } from 'svelte';
  import type { LatLon, Photo } from './api';

  type Props = {
    photos: (Photo & { at: LatLon | null })[];
    selected: string[];
    marker: LatLon | null;
    showPhotos: boolean;
    /** Track lines to draw. */
    lines?: LatLon[][];
    onplace: (at: LatLon) => void;
    onpick: (path: string, more: boolean) => void;
  };
  let { photos, selected, marker, showPhotos, lines = [], onplace, onpick }: Props = $props();

  let box: HTMLDivElement;
  // Not reactive state: the map is created once and only updated afterwards.
  let map: maplibregl.Map | undefined;
  let ready = $state(false);
  let styled = $state(false);
  let pin: maplibregl.Marker | undefined;
  const dots = new globalThis.Map<string, maplibregl.Marker>();

  const lngLat = ([lat, lon]: LatLon): [number, number] => [lon, lat];

  onMount(() => {
    map = new maplibregl.Map({
      container: box,
      style: 'https://tiles.openfreemap.org/styles/liberty',
      center: [10, 50],
      zoom: 3,
      attributionControl: { compact: false },
    });
    map.addControl(new maplibregl.NavigationControl({ showCompass: false }));
    map.on('style.load', () => (styled = true));
    // Without a connection there is no map background; tracks and photos still show.
    map.on('error', () => {
      if (styled) return;
      map!.setStyle({ version: 8, sources: {}, layers: [] });
    });
    map.on('click', (e) => {
      const p = e.lngLat.wrap();
      onplace([p.lat, p.lng]);
    });
    ready = true;
    return () => map?.remove();
  });

  export function fit(paths?: string[]) {
    const points = photos.filter((p) => p.at && (!paths || paths.includes(p.path)));
    if (!map || (!points.length && (paths || !lines.length))) return;
    map.resize(); // it may have been created while hidden
    const bounds = new maplibregl.LngLatBounds();
    points.forEach((p) => bounds.extend(lngLat(p.at!)));
    if (!paths) lines.flat().forEach((at) => bounds.extend(lngLat(at)));
    map.fitBounds(bounds, { padding: 60, maxZoom: 15, duration: 0 });
  }

  $effect(() => {
    if (!ready || !map) return;
    const seen = new Set<string>();
    for (const p of photos) {
      if (!showPhotos || !p.at) continue;
      seen.add(p.path);
      let dot = dots.get(p.path);
      if (!dot) {
        const el = document.createElement('button');
        el.type = 'button';
        el.setAttribute('aria-label', p.name);
        el.title = p.name;
        el.addEventListener('click', (e) => {
          e.stopPropagation();
          onpick(p.path, e.ctrlKey || e.metaKey || e.shiftKey);
        });
        dot = new maplibregl.Marker({ element: el }).setLngLat(lngLat(p.at)).addTo(map);
        dots.set(p.path, dot);
      }
      dot.setLngLat(lngLat(p.at));
      dot.getElement().classList.add('dot');
      dot.getElement().classList.toggle('selected', selected.includes(p.path));
    }
    for (const [path, dot] of dots) {
      if (!seen.has(path)) {
        dot.remove();
        dots.delete(path);
      }
    }
  });

  $effect(() => {
    if (!styled || !map) return;
    const data = {
      type: 'Feature' as const,
      properties: {},
      geometry: { type: 'MultiLineString' as const, coordinates: lines.filter((l) => l.length > 1).map((l) => l.map(lngLat)) },
    };
    const source = map.getSource<maplibregl.GeoJSONSource>('track');
    if (source) source.setData(data);
    else if (lines.length) {
      map.addSource('track', { type: 'geojson', data });
      map.addLayer({
        id: 'track',
        type: 'line',
        source: 'track',
        layout: { 'line-join': 'round', 'line-cap': 'round' },
        paint: { 'line-color': '#b4156b', 'line-width': 4 },
      });
    }
  });

  $effect(() => {
    if (!ready || !map) return;
    if (!marker) {
      pin?.remove();
      pin = undefined;
    } else if (pin) {
      pin.setLngLat(lngLat(marker));
    } else {
      pin = new maplibregl.Marker({ color: '#c4201d', draggable: true }).setLngLat(lngLat(marker)).addTo(map);
      pin.on('dragend', () => {
        const p = pin!.getLngLat().wrap();
        onplace([p.lat, p.lng]);
      });
    }
  });
</script>

<div class="map" bind:this={box}></div>

<style>
  .map { position: absolute; inset: 0; }
  :global(.dot) { width: 18px; height: 18px; padding: 0; border-radius: 50%; border: 2.5px solid #fff; background: #1d5fb4; cursor: pointer; }
  :global(.dot.selected) { width: 22px; height: 22px; background: #b4156b; z-index: 1; }
</style>
