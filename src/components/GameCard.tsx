import { Gamepad2, Star } from "lucide-react";
import type { Game } from "../model";

export function GameArtwork({ game, size = "small" }: { game: Game; size?: "small" | "large" }) {
  return <span className={`artwork artwork-${size}`} aria-hidden="true">
    {game.icon ? <img src={game.icon} alt="" loading="lazy" decoding="async" />
      : <Gamepad2 strokeWidth={1.3} />}
  </span>;
}

export default function GameCard({ game, selected, running, onSelect, onFavorite }: {
  game: Game;
  selected: boolean;
  running: boolean;
  onSelect: () => void;
  onFavorite: () => void;
}) {
  return <article className={`game-card ${selected ? "selected" : ""}`}>
    <button className="game-select" onFocus={onSelect} onClick={onSelect} aria-pressed={selected} data-game={game.path}>
      <GameArtwork game={game} />
      <span className="game-card-title">
        <strong>{game.name}</strong>
        <small>{running ? "Running now" : game.vendor || "Java ME"}</small>
      </span>
      {running && <span className="running-dot" aria-label="Running" />}
    </button>
    <button className={`icon-button favorite ${game.favorite ? "starred" : ""}`}
      onClick={onFavorite} aria-pressed={game.favorite} aria-label={`${game.favorite ? "Remove" : "Add"} ${game.name} ${game.favorite ? "from" : "to"} favorites`}>
      <Star size={17} fill={game.favorite ? "currentColor" : "none"} />
    </button>
  </article>;
}
