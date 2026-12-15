/** What the single-playback rule needs of a media element. */
export type Playable = { readonly paused: boolean; pause(): void };

const players = new Set<Playable>();

/** Adds a player to the app-wide set; returns its removal. */
export function registerPlayback(player: Playable): () => void {
  players.add(player);
  return () => void players.delete(player);
}

/** Only one player plays at a time: starting `player` pauses the others. */
export function claimPlayback(player: Playable): void {
  for (const other of players)
    if (other !== player && !other.paused) other.pause();
}
