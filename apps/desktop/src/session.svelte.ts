/** What was open and shown last. Kept between starts, on this computer only. */
const KEY = 'session';

function start() {
  return {
    /** The folder read last, or empty. */
    folder: '',
    /** The folder with tracks chosen last, or empty. */
    trackFolder: '',
    onlyUnplaced: false,
    showPhotos: true,
    showDirection: true,
    showDirections: true,
    showFavorites: false,
    /** The map moves to the photo selected last. */
    follow: false,
  };
}

/** Takes over only what still makes sense, so that a damaged or older entry does no harm. */
function restore(json: string | null) {
  const out = start();
  try {
    const old = JSON.parse(json ?? '{}') ?? {};
    const same = Object.entries(out).filter(([key, value]) => typeof old[key] === typeof value);
    return { ...out, ...Object.fromEntries(same.map(([key]) => [key, old[key]])) };
  } catch {
    return out;
  }
}

export const session = $state(restore(localStorage.getItem(KEY)));

$effect.root(() => {
  $effect(() => localStorage.setItem(KEY, JSON.stringify(session)));
});
