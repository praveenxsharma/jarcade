export interface Game {
  name: string;
  path: string;
  icon: string | null;
  vendor: string | null;
  version: string | null;
  favorite: boolean;
  playtime: number;
}
export interface ScanResult { games: Game[]; folder: string; skipped: number }
export interface Preferences { games_directory?: string | null; plus_jar?: string | null }
export interface RuntimeStatus { java_available: boolean; legacy_available: boolean; plus_available: boolean }
export type Engine = "legacy" | "plus";
export type Collection = "all" | "favorites" | "played";
export type Sort = "name" | "playtime" | "vendor";

export function selectGames(games: Game[], query: string, collection: Collection, sort: Sort): Game[] {
  const words = query.toLowerCase().trim().split(/\s+/).filter(Boolean);
  const result = games.filter(game => {
    const text = [game.name, game.vendor, game.version].filter(Boolean).join(" ").toLowerCase();
    return words.every(word => text.includes(word))
      && (collection === "all" || (collection === "favorites" ? game.favorite : game.playtime > 0));
  });
  return result.sort((a, b) => (
    sort === "playtime" ? b.playtime - a.playtime :
    sort === "vendor" ? (a.vendor || "").localeCompare(b.vendor || "") : 0
  ) || a.name.localeCompare(b.name) || a.path.localeCompare(b.path));
}
export function formatPlaytime(seconds: number): string {
  if (seconds <= 0) return "Never played";
  if (seconds < 60) return `${seconds}s`;
  if (seconds < 3600) return `${Math.floor(seconds / 60)}m`;
  return `${Math.floor(seconds / 3600)}h ${Math.floor((seconds % 3600) / 60)}m`;
}
