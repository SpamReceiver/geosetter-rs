<script lang="ts">
  import * as maplibregl from 'maplibre-gl';
  import { i18n, t } from './i18n.svelte';
  // Bundled as its own file, because MapLibre cannot find its worker inside an application bundle.
  import workerUrl from 'maplibre-gl/dist/maplibre-gl-worker.mjs?worker&url';
  import { onMount } from 'svelte';
  import type { LatLon, Photo, Place } from './api';
  import { basemap, label } from './basemap.svelte';
  import { ahead, aim, cone } from './geo';

  type Props = {
    photos: (Photo & { at: LatLon | null })[];
    selected: string[];
    marker: LatLon | null;
    showPhotos: boolean;
    /** Track lines to draw. */
    lines?: LatLon[][];
    /** Draw where the photo selected last was pointed, with its movable view point. */
    showDirection?: boolean;
    /** Draw where the other photos were pointed. */
    showDirections?: boolean;
    /** The next click names what was photographed, so nothing else may catch it. */
    aiming?: boolean;
    onview?: (path: string, view: LatLon) => void;
    /** `reach` is the radius of a photo's dot in metres: closer clicks hit the photo itself. */
    onplace: (at: LatLon, reach: number) => void;
    onpick: (path: string, more: boolean) => void;
    /** Photos can be dragged if this is given. The photo goes back if the answer is no. */
    onmove?: (path: string, at: LatLon) => Promise<boolean>;
  };
  let {
    photos, selected, marker, showPhotos, lines = [], showDirection = false, showDirections = false, aiming = false,
    onplace, onpick, onview, onmove,
  }: Props = $props();

  let box: HTMLDivElement;
  // Not reactive state: the map is created once and only updated afterwards.
  let map: maplibregl.Map | undefined;
  let ready = $state(false);
  let styled = $state(false);
  // Whether any tile of the map background has arrived, and whether waiting for one is over.
  let drawn = false;
  let empty = $state(false);
  let zoom = $state(3);
  let pin: maplibregl.Marker | undefined;
  let target: maplibregl.Marker | undefined;
  let alt = false;
  // The view point while it is being dragged.
  let dragged = $state.raw<LatLon | null>(null);
  let focused = $derived(photos.find((p) => p.path === selected.at(-1)));
  const dots = new globalThis.Map<string, maplibregl.Marker>();

  const lngLat = ([lat, lon]: LatLon): [number, number] => [lon, lat];

  onMount(() => {
    maplibregl.setWorkerUrl(workerUrl);
    map = new maplibregl.Map({
      container: box,
      center: [10, 50],
      zoom: 3,
      attributionControl: { compact: false },
    });
    map.addControl(new maplibregl.NavigationControl({ showCompass: false }));
    map.on('style.load', () => (styled = true));
    // Without a connection there is no map background; tracks and photos still show.
    map.on('error', (e) => {
      // Late tiles of the style before must not end the loading of the new one.
      if (styled || 'sourceId' in e) return;
      map!.setStyle({ version: 8, sources: {}, layers: [] });
    });
    map.on('sourcedata', (e) => {
      if (!styled || !e.tile || ['track', 'directions'].includes(e.sourceId)) return;
      drawn = true;
      empty = false;
    });
    map.on('idle', () => (empty = !drawn));
    map.on('click', (e) => {
      const p = e.lngLat.wrap();
      onplace([p.lat, p.lng], reach(e.lngLat));
    });
    // In steps, so that zooming does not redraw every cone all the time.
    map.on('zoom', () => (zoom = Math.round(map!.getZoom() * 4) / 4));
    const watch = (e: MouseEvent) => (alt = e.altKey);
    window.addEventListener('mousemove', watch, true);
    ready = true;
    return () => {
      window.removeEventListener('mousemove', watch, true);
      map?.remove();
    };
  });

  // MapLibre names its own controls only once, in English.
  $effect(() => {
    if (!ready) return;
    const names = { '.maplibregl-ctrl-zoom-in': t('Zoom in'), '.maplibregl-ctrl-zoom-out': t('Zoom out'), '.maplibregl-canvas': t('Map') };
    for (const [selector, name] of Object.entries(names)) {
      const el = box.querySelector(selector);
      el?.setAttribute('aria-label', name);
      if (el instanceof HTMLButtonElement) el.title = name;
    }
  });

  function reach(at: maplibregl.LngLat) {
    const p = map!.project(at);
    return at.distanceTo(map!.unproject([p.x + 12, p.y]));
  }

  // Tracks and directions belong to the style, so they are added again once the new one is there.
  $effect(() => {
    if (!ready || !map) return;
    styled = drawn = empty = false;
    map.setStyle(basemap.source, { diff: false });
  });

  // The built-in styles write names in English. An own style keeps the labels its author chose.
  $effect(() => {
    const { language } = i18n;
    if (!styled || !map || basemap.id === 'own') return;
    for (const layer of map.getStyle().layers) {
      // Other labels are road numbers.
      if (layer.type !== 'symbol' || !JSON.stringify(layer.layout?.['text-field'] ?? '').includes('"name')) continue;
      const along = (layer.layout?.['symbol-placement'] ?? 'point') !== 'point';
      map.setLayoutProperty(layer.id, 'text-field', label(language, along ? ' ' : '\n'));
    }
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

  /** Shows all of an area, or a place close enough to recognise it. */
  export function show({ at, area }: { at: LatLon; area?: Place['area'] }) {
    if (!map) return;
    map.resize(); // it can miss a change of its size, and would not be centred then
    if (!area) return map.jumpTo({ center: lngLat(at), zoom: Math.max(map.getZoom(), 14) });
    const [south, north, west, east] = area;
    map.fitBounds([[west, south], [east, north]], { padding: 40, maxZoom: 16, duration: 0 });
  }

  /** Moves a place to the middle, without zooming. */
  export function center(at: LatLon) {
    map?.resize();
    map?.jumpTo({ center: lngLat(at) });
  }

  /** The place at a point of the window, or null if the map is not there or something covers it. */
  export function under(x: number, y: number): LatLon | null {
    if (!map || !box.contains(document.elementFromPoint(x, y))) return null;
    const { left, top } = box.getBoundingClientRect();
    const p = map.unproject([x - left, y - top]).wrap();
    return [p.lat, p.lng];
  }

  async function move(path: string, dot: maplibregl.Marker) {
    const p = dot.getLngLat().wrap();
    if (await onmove?.(path, [p.lat, p.lng])) return;
    const at = photos.find((p) => p.path === path)?.at;
    if (at) dot.setLngLat(lngLat(at));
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
        const made = new maplibregl.Marker({ element: el, draggable: !!onmove }).setLngLat(lngLat(p.at)).addTo(map);
        made.on('dragend', () => move(p.path, made));
        dot = made;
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
    const features = photos.flatMap((p) => {
      const main = p.path === focused?.path;
      if (!p.at || !(main ? showDirection : showDirections && showPhotos)) return [];
      const moved = main && dragged ? aim(p.at, dragged) : null;
      const degrees = moved?.degrees ?? p.direction;
      if (degrees === null) return [];
      const ring = cone(p.at, degrees, moved?.view ?? p.view, p.fov, zoom);
      return [{ type: 'Feature' as const, properties: { main }, geometry: { type: 'Polygon' as const, coordinates: [ring] } }];
    });
    const data = { type: 'FeatureCollection' as const, features };
    const source = map.getSource<maplibregl.GeoJSONSource>('directions');
    if (source) source.setData(data);
    else if (features.length) {
      const color: maplibregl.ExpressionSpecification = ['case', ['get', 'main'], '#b4156b', '#1d5fb4'];
      map.addSource('directions', { type: 'geojson', data });
      map.addLayer({ id: 'directions', type: 'fill', source: 'directions', paint: { 'fill-color': color, 'fill-opacity': 0.28 } });
      map.addLayer({ id: 'direction-edges', type: 'line', source: 'directions', paint: { 'line-color': color, 'line-width': 1.5 } });
    }
  });

  $effect(() => {
    if (!ready || !map) return;
    const view = showDirection && focused?.at && focused.direction !== null ? focused.view : null;
    if (!view) {
      target?.remove();
      target = undefined;
      return;
    }
    if (!target) {
      const el = document.createElement('div');
      el.className = 'target';
      target = new maplibregl.Marker({ element: el, draggable: true }).setLngLat(lngLat(view)).addTo(map);
      target.on('drag', () => {
        const p = target!.getLngLat().wrap();
        dragged = [p.lat, p.lng];
        if (alt) {
          dragged = ahead(focused!.at!, focused!.direction!, dragged);
          target!.setLngLat(lngLat(dragged));
        }
      });
      target.on('dragend', () => {
        const view = dragged;
        dragged = null;
        if (view && focused?.at && aim(focused.at, view, reach(target!.getLngLat()))) onview?.(focused.path, view);
        else if (focused?.view) target!.setLngLat(lngLat(focused.view));
      });
    }
    target.getElement().title = t('Drag to change the direction. Hold Alt to change only the distance.');
    target.setLngLat(lngLat(view));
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
        onplace([p.lat, p.lng], 0);
      });
    }
  });
</script>

<!-- MapLibre adds classes to its own element, which keep photos inside the map, so no changing class there. -->
<div class={{ aiming }}><div class="map" bind:this={box}></div></div>
<p class="empty" aria-live="polite">{empty ? t('No map background. Check the internet connection or choose another map style.') : ''}</p>

<style>
  .map { position: absolute; inset: 0; }
  .empty { position: absolute; left: 14px; bottom: 34px; margin: 0; max-width: 70%; padding: 6px 10px; border-radius: 6px; background: var(--panel); color: var(--ink); pointer-events: none; }
  .empty:empty { display: none; }
  :global(.dot) { width: 18px; height: 18px; padding: 0; border-radius: 50%; border: 2.5px solid #fff; background: #1d5fb4; cursor: pointer; }
  :global(.dot.selected) { width: 22px; height: 22px; background: #b4156b; z-index: 1; }
  :global(.target) { width: 24px; height: 24px; box-sizing: border-box; border: 3px solid #b4156b; border-radius: 50%; background: radial-gradient(#b4156b 3px, #fffb 4px); cursor: grab; z-index: 2; }
  .aiming :global(.maplibregl-canvas) { cursor: crosshair; }
  .aiming :global(.maplibregl-marker) { pointer-events: none; }
</style>
