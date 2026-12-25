import { useCallback, useEffect, useMemo, useRef, useState, type CSSProperties, type FormEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Gamepad2, LibraryBig, Star, History, Settings, Search, RefreshCw, FolderOpen, LayoutGrid, List, Play, ChevronRight, CircleCheck, CircleAlert, X, Keyboard, Cpu } from "lucide-react";
import GameCard, { GameArtwork } from "./components/GameCard";
import { useTheme } from "./theme/ThemeContext";
import { themes } from "./theme/themes";
import { formatPlaytime, selectGames, type Collection, type Engine, type Game, type Preferences, type RuntimeStatus, type ScanResult, type Sort } from "./model";

const PAGE_SIZE = 36;
const ICON_BATCH = 12;

const collections = [
  { id: "all", title: "All games", icon: LibraryBig },
  { id: "favorites", title: "Favorites", icon: Star },
  { id: "played", title: "Play history", icon: History },
] as const;

function StatusChip({ ready, label }: { ready: boolean; label: string }) {
  return <span className={`status-chip ${ready ? "ready" : ""}`}>{ready ? <CircleCheck size={14} /> : <CircleAlert size={14} />}{label}</span>;
}

export default function App() {
  const { theme, setTheme, error: themeError, clearError: clearThemeError } = useTheme();
  const [scan, setScan] = useState<ScanResult>({ games: [], folder: "", skipped: 0 });
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [scanError, setScanError] = useState<string | null>(null);
  const [collection, setCollection] = useState<Collection>("all");
  const [settings, setSettings] = useState(false);
  const [query, setQuery] = useState("");
  const [sort, setSort] = useState<Sort>("name");
  const [layout, setLayout] = useState<"grid" | "list">("grid");
  const [page, setPage] = useState(0);
  const [scanVersion, setScanVersion] = useState(0);
  const [icons, setIcons] = useState<Record<string, string | null>>({});
  const [selected, setSelected] = useState<string | null>(null);
  const [running, setRunning] = useState<Set<string>>(new Set());
  const [launching, setLaunching] = useState<string | null>(null);
  const [engine, setEngine] = useState<Engine>("legacy");
  const [runtime, setRuntime] = useState<RuntimeStatus | null>(null);
  const [directory, setDirectory] = useState("");
  const [plusJar, setPlusJar] = useState("");
  const [saving, setSaving] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const refreshId = useRef(0);
  const scanBusy = useRef(false);
  const scanAgain = useRef(false);
  const metadataRevision = useRef(0);
  const launchBusy = useRef(false);
  const favoriteBusy = useRef(new Set<string>());
  const searchRef = useRef<HTMLInputElement>(null);
  const resultsRef = useRef<HTMLDivElement>(null);

  const refresh = useCallback(async () => {
    if (scanBusy.current) { scanAgain.current = true; return; }
    scanBusy.current = true;
    setLoading(true);
    try {
      do {
        scanAgain.current = false;
        const id = ++refreshId.current;
        try {
          const next = await invoke<ScanResult>("scan_directory");
          if (id === refreshId.current && !scanAgain.current) { setScan(next); setScanVersion(v => v + 1); setScanError(null); }
        } catch (err) {
          if (id === refreshId.current && !scanAgain.current) setScanError(String(err));
        }
      } while (scanAgain.current);
    } finally {
      scanBusy.current = false;
      setLoading(false);
    }
  }, []);

  const refreshMetadata = useCallback(async () => {
    if (scanBusy.current) { scanAgain.current = true; return; }
    const version = ++metadataRevision.current;
    try {
      const data = await invoke<{ games: Record<string,{favorite:boolean; playtime:number}> }>("get_library_data");
      if (version === metadataRevision.current) setScan(previous => ({
        ...previous, games: previous.games.map(game => ({ ...game, ...data.games[game.path] })),
      }));
    } catch (err) { setError(String(err)); }
  }, []);
  const refreshRuntime = useCallback(async () => {
    try { setRuntime(await invoke<RuntimeStatus>("get_runtime_status")); }
    catch (err) { setError(String(err)); }
  }, []);

  useEffect(() => {
    let active = true;
    invoke<Preferences>("get_library_data").then(p => {
      if (active) { setDirectory(p.games_directory || ""); setPlusJar(p.plus_jar || ""); }
    }).catch(err => { if (active) setError(String(err)); });
    refresh();
    refreshRuntime();
    return () => { active = false; ++refreshId.current; };
  }, [refresh, refreshRuntime]);

  useEffect(() => {
    let active = true;
    const deltas: Array<{path:string; running:boolean}> = [];
    let initializing = true;
    const unlisteners: Array<() => void> = [];
    const register = async () => {
      const registration = await Promise.allSettled([
        listen<string>("game-started", ({ payload }) => {
          if (initializing) deltas.push({path:payload,running:true});
          if (active) setRunning(prev => new Set(prev).add(payload));
        }),
        listen<string>("game-exited", ({ payload }) => {
          if (initializing) deltas.push({path:payload,running:false});
          if (active) { setRunning(prev => { const next = new Set(prev); next.delete(payload); return next; }); refreshMetadata(); }
        }),
        listen<string>("game-error", ({ payload }) => { if (active) setError(payload); }),
      ]);
      const callbacks = registration.flatMap(result => result.status === "fulfilled" ? [result.value] : []);
      const rejected = registration.find(result => result.status === "rejected");
      if (!active || rejected) {
        callbacks.forEach(fn => fn());
        if (rejected && rejected.status === "rejected") throw rejected.reason;
        return;
      }
      unlisteners.push(...callbacks);
      const before = deltas.length;
      const snapshot = new Set(await invoke<string[]>("get_running_games"));
      for (const delta of deltas.slice(before)) {
        if (delta.running) snapshot.add(delta.path);
        else snapshot.delete(delta.path);
      }
      if (active) setRunning(snapshot);
      initializing = false;
      deltas.length = 0;
    };
    register().catch(err => { if (active) setError(String(err)); });
    return () => { active = false; unlisteners.forEach(fn => fn()); };
  }, [refreshMetadata]);

  const visible = useMemo(() => selectGames(scan.games, query, collection, sort), [scan.games, query, collection, sort]);
  const pageCount = Math.max(1, Math.ceil(visible.length / PAGE_SIZE));
  const currentPage = Math.min(page, pageCount - 1);
  const pageGames = useMemo(() => visible.slice(currentPage * PAGE_SIZE, (currentPage + 1) * PAGE_SIZE), [visible, currentPage]);
  const pageKey = JSON.stringify(pageGames.map(item => item.path));
  const game = pageGames.find(item => item.path === selected) || pageGames[0];
  const decorated = (item: Game): Game => ({ ...item, icon: icons[item.path] ?? item.icon });
  useEffect(() => { setPage(0); }, [query, collection, sort]);
  useEffect(() => {
    setPage(current => Math.min(current, pageCount - 1));
    setSelected(current => pageGames.some(g => g.path === current) ? current : pageGames[0]?.path ?? null);
  }, [pageGames, pageCount]);
  useEffect(() => {
    let active = true;
    setIcons({});
    if (settings) return () => { active = false; };
    const paths: string[] = JSON.parse(pageKey);
    const load = async () => {
      for (let offset = 0; offset < paths.length && active; offset += ICON_BATCH) {
        try {
          const result = await invoke<Record<string, string | null>>("get_game_icons", { paths: paths.slice(offset, offset + ICON_BATCH) });
          if (active) setIcons(previous => ({ ...previous, ...result }));
        } catch { /* artwork is optional; keep the local placeholder */ }
      }
    };
    load();
    return () => { active = false; };
  }, [pageKey, scanVersion, settings]);

  async function favorite(game: Game) {
    if (favoriteBusy.current.has(game.path)) return;
    favoriteBusy.current.add(game.path);
    ++metadataRevision.current;
    try {
      const value = await invoke<boolean>("toggle_favorite", { gamePath: game.path });
      setScan(prev => ({ ...prev, games: prev.games.map(g => g.path === game.path ? { ...g, favorite: value } : g) }));
      if (loading) refresh();
    } catch (err) { setError(String(err)); }
    finally { favoriteBusy.current.delete(game.path); }
  }

  async function launch(item: Game) {
    if (launchBusy.current || running.has(item.path)) return;
    const available = runtime?.java_available && (engine === "legacy" ? runtime.legacy_available : runtime.plus_available);
    if (!available) { setError("Prepare the selected engine and Java in Settings first."); return; }
    launchBusy.current = true;
    setLaunching(item.path);
    setError(null);
    try { await invoke("launch_game", { gamePath: item.path, engine }); }
    catch (err) { setError(String(err)); }
    finally { launchBusy.current = false; setLaunching(null); }
  }

  async function savePreferences(event: FormEvent) {
    event.preventDefault();
    setSaving(true); setNotice(null);
    try {
      await invoke("save_preferences", { gamesDirectory: directory.trim() ? directory : null, plusJar: plusJar.trim() ? plusJar : null });
      setNotice("Preferences saved.");
      if (!plusJar.trim()) setEngine("legacy");
      await Promise.all([refresh(), refreshRuntime()]);
    } catch (err) { setError(String(err)); }
    finally { setSaving(false); }
  }

  const favorites = scan.games.filter(item => item.favorite).length;
  const played = scan.games.filter(item => item.playtime > 0).length;
  const counts = { all: scan.games.length, favorites, played };
  const style = { "--accent": theme.accent, "--accent-soft": theme.accentSoft, "--backdrop": theme.backdrop, "--surface": theme.surface } as CSSProperties;
  const engineReady = Boolean(runtime?.java_available && (engine === "legacy" ? runtime?.legacy_available : runtime?.plus_available));

  function handleKeys(event: React.KeyboardEvent<HTMLDivElement>) {
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
      event.preventDefault(); setSettings(false); setTimeout(() => searchRef.current?.focus(), 0); return;
    }
    if (settings || !game || event.altKey || event.metaKey || event.ctrlKey) return;
    if (event.target instanceof HTMLElement && !resultsRef.current?.contains(event.target) && event.target !== event.currentTarget) return;
    if (event.target instanceof HTMLElement && event.target.closest(".favorite")) return;
    const focusedPath = event.target instanceof HTMLElement ? event.target.closest<HTMLButtonElement>(".game-select")?.dataset.game : undefined;
    const focusedGame = pageGames.find(item => item.path === focusedPath) || game;
    const index = pageGames.indexOf(focusedGame);
    if (["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown"].includes(event.key)) {
      const columns = layout === "grid" ? Math.max(1, (resultsRef.current ? getComputedStyle(resultsRef.current).gridTemplateColumns.split(" ").length : 1)) : 1;
      const delta = event.key === "ArrowLeft" ? -1 : event.key === "ArrowRight" ? 1 : event.key === "ArrowUp" ? -columns : columns;
      const next = pageGames[Math.max(0, Math.min(pageGames.length - 1, index + delta))];
      if (next) {
        event.preventDefault(); setSelected(next.path);
        Array.from(resultsRef.current?.querySelectorAll<HTMLButtonElement>(".game-select") || []).find(el => el.dataset.game === next.path)?.focus();
      }
    }
    if (event.key === "Enter" && event.target instanceof HTMLElement && event.target.closest(".game-select")) {
      event.preventDefault(); launch(focusedGame);
    }
  }

  return <div className="app-shell" style={style} onKeyDown={handleKeys}>
    <aside className="sidebar" aria-label="Main navigation">
      <button className="brand" onClick={() => { setSettings(false); setCollection("all"); }} aria-label="JArcade library">
        <span className="brand-mark"><Gamepad2 size={24} strokeWidth={1.6} /></span>
        <span><strong>JARCADE</strong><small>JAVA ME PLAYER</small></span>
      </button>
      <p className="sidebar-label">COLLECTION</p>
      <nav>
        {collections.map(({ id, title, icon: Icon }) => <button key={id} className={`nav-link ${!settings && collection === id ? "active" : ""}`}
          aria-label={title} aria-current={!settings && collection === id ? "page" : undefined} onClick={() => { setSettings(false); setCollection(id); }}>
          <Icon size={19} /><span>{title}</span><b>{counts[id]}</b>
        </button>)}
      </nav>
      <p className="sidebar-label system-label">SYSTEM</p>
      <button className={`nav-link ${settings ? "active" : ""}`} aria-label="Settings" aria-current={settings ? "page" : undefined} onClick={() => { setSettings(true); setNotice(null); }}>
        <Settings size={19} /><span>Settings</span>
      </button>
      <div className="sidebar-footer">
        <div className="mini-status"><span className={runtime?.java_available ? "running-dot" : "offline-dot"} /><span>{runtime ? (runtime.java_available ? "Java detected" : "Java missing") : "Checking Java…"}</span></div>
        <small>Local library · No account required</small>
      </div>
    </aside>

    <main className="workspace">
      <header className="topbar">
        <div className="breadcrumb">JArcade <ChevronRight size={13} /> <span>{settings ? "Settings" : collections.find(c => c.id === collection)?.title}</span></div>
        <button className="secondary-button refresh" onClick={() => { refresh(); refreshRuntime(); }} disabled={loading}><RefreshCw size={16} className={loading ? "spin" : ""} /> Refresh</button>
      </header>
      {(error || scanError || themeError) && <div className="banner error" role="alert"><CircleAlert size={19} /><span>{error || scanError || themeError}</span><button className="icon-button" onClick={() => { setError(null); setScanError(null); clearThemeError(); }} aria-label="Dismiss error"><X size={17} /></button></div>}

      {settings ? <section className="settings-pane">
        <div className="page-intro"><p className="eyebrow">YOUR WORKSPACE</p><h1>Settings</h1><p>Manage your local games, emulator engines and appearance.</p></div>
        <form className="settings-card" onSubmit={savePreferences}>
          <div className="section-heading"><FolderOpen size={20} /><div><h2>Library location</h2><p>Your original JAR files stay where you keep them.</p></div></div>
          <label htmlFor="directory">Games folder</label>
          <input id="directory" value={directory} onChange={event => setDirectory(event.target.value)} placeholder="Use the default Documents/JArcade/games" />
          <p className="field-help">Enter an absolute folder path, or leave it blank for the default location.</p>
          <hr />
          <div className="section-heading"><Cpu size={20} /><div><h2>Emulator engines</h2><p>Use the original engine for existing saves or configure Plus separately.</p></div></div>
          <div className="runtime-row"><div><strong>FreeJ2ME Legacy</strong><small>Built from the bundled source</small></div><StatusChip ready={Boolean(runtime?.legacy_available)} label={runtime?.legacy_available ? "Ready" : "Unavailable"} /></div>
          <div className="runtime-row"><div><strong>Java runtime</strong><small>Available on your system PATH</small></div><StatusChip ready={Boolean(runtime?.java_available)} label={runtime?.java_available ? "Detected" : "Not detected"} /></div>
          <label htmlFor="plus">FreeJ2ME-Plus standalone JAR (optional)</label>
          <input id="plus" value={plusJar} onChange={event => setPlusJar(event.target.value)} placeholder="Absolute path to freej2me_plus.jar" />
          <p className="field-help">Download the standalone release from the official TASEmulators/freej2me-plus repository. Its saves and configuration are kept separate; existing legacy data is never migrated automatically. Only configure software you trust.</p>
          <StatusChip ready={Boolean(runtime?.plus_available)} label={runtime?.plus_available ? "Plus configured" : "Plus not configured"} />
          <div className="save-row"><button className="primary-button" disabled={saving}>{saving ? "Saving…" : "Save preferences"}</button>{notice && <p role="status">{notice}</p>}</div>
        </form>
        <section className="settings-card">
          <div className="section-heading"><Settings size={20} /><div><h2>Appearance</h2><p>All themes work offline and without continuous animation.</p></div></div>
          <div className="theme-grid">{Object.values(themes).map(t => <button key={t.id} className={`theme-option ${theme.id === t.id ? "chosen" : ""}`} onClick={() => setTheme(t.id)} aria-pressed={theme.id === t.id}>
            <span className="theme-swatch" style={{ background: t.backdrop, borderColor: t.accent }}><i style={{ background: t.accent }} /><i style={{ background: t.surface }} /></span>
            <strong>{t.name}</strong><small>{t.description}</small>
          </button>)}</div>
        </section>
      </section> : <>
        <section className="page-intro library-intro">
          <div><p className="eyebrow">THE POCKET CLASSICS ARCHIVE</p><h1>{collections.find(c => c.id === collection)?.title}</h1>
            <p>Rediscover your Java ME collection, one game at a time.</p></div>
          <div className="library-stat"><b>{scan.games.length}</b><span>titles in library</span></div>
        </section>
        <div className="toolbar">
          <label className="search-field"><Search size={19} /><input ref={searchRef} aria-label="Search games" placeholder="Search titles, publishers…" value={query} onChange={event => setQuery(event.target.value)} /><kbd>⌘/Ctrl K</kbd></label>
          <label className="sort-field"><span className="sr-only">Sort games</span><select value={sort} onChange={event => setSort(event.target.value as Sort)}><option value="name">Title A–Z</option><option value="playtime">Most played</option><option value="vendor">Publisher</option></select></label>
          <div className="layout-switch" aria-label="Library view">
            <button className="icon-button" aria-label="Grid view" aria-pressed={layout === "grid"} onClick={() => setLayout("grid")}><LayoutGrid size={18} /></button>
            <button className="icon-button" aria-label="List view" aria-pressed={layout === "list"} onClick={() => setLayout("list")}><List size={19} /></button>
          </div>
        </div>
        <div className="section-meta"><span>{loading ? "Scanning library…" : `${visible.length} ${visible.length === 1 ? "title" : "titles"}`}</span><span title={scan.folder}><FolderOpen size={14} />{scan.folder || "Local games folder"}</span></div>
        {scan.skipped > 0 && <p className="skip-note" role="status">{scan.skipped} invalid or unreadable JAR file(s) skipped.</p>}
        <section className="library-content">
          <div ref={resultsRef} className={`game-list ${layout}`} aria-label="Games">
            {!visible.length ? <div className="empty-state"><Gamepad2 size={44} /><h2>{loading ? "Reading your games…" : query ? "No matching titles" : collection === "all" ? "Your library is empty" : "Nothing here yet"}</h2>
              <p>{loading ? "Please wait a moment." : query ? "Try a different search." : collection === "favorites" ? "Star any title in your library to save it here." : collection === "played" ? "Launch a game to start building your play history." : "Add your legally obtained Java ME JAR files to your games folder."}</p>
              {!loading && (query ? <button className="secondary-button" onClick={() => setQuery("")}>Clear search</button> : collection === "all" ? <button className="primary-button" onClick={() => setSettings(true)}><FolderOpen size={17} /> Configure library</button> : <button className="secondary-button" onClick={() => setCollection("all")}>All games</button>)}
            </div> : pageGames.map(item => <GameCard key={item.path} game={decorated(item)} selected={game?.path === item.path} running={running.has(item.path)} onSelect={() => setSelected(item.path)} onFavorite={() => favorite(item)} />)}
          </div>
          {game && <aside className="detail-panel" aria-label="Selected game">
            <div className="detail-top"><span>SELECTED TITLE</span>{running.has(game.path) && <span className="running-label"><i className="running-dot" /> Running</span>}</div>
            <div className="detail-art"><GameArtwork game={decorated(game)} size="large" /><div className="art-caption">J2ME • CLASSIC COLLECTION</div></div>
            <h2>{game.name}</h2><p className="publisher">{game.vendor || "Java ME application"}{game.version ? ` · v${game.version}` : ""}</p>
            <div className="detail-stat"><span><History size={15} /> Total playtime</span><strong>{formatPlaytime(game.playtime)}</strong></div>
            <div className="detail-stat"><span><Star size={15} /> Collection</span><strong>{game.favorite ? "Favorite" : "Standard"}</strong></div>
            <label className="engine-select">Launch engine<select value={engine} onChange={event => setEngine(event.target.value as Engine)}><option value="legacy">FreeJ2ME Legacy</option><option value="plus" disabled={!runtime?.plus_available}>FreeJ2ME-Plus</option></select></label>
            <button className="primary-button launch-button" disabled={!engineReady || Boolean(launching) || running.has(game.path)} onClick={() => launch(game)}><Play size={18} fill="currentColor" />{running.has(game.path) ? "Already running" : launching === game.path ? "Starting…" : "Play game"}</button>
            {!engineReady && <button className="text-button" onClick={() => setSettings(true)}>Check emulator setup <ChevronRight size={15} /></button>}
            <p className="detail-foot">Games open in a separate emulator window. Use trusted JAR files only.</p>
          </aside>}
        </section>
        {pageCount > 1 && <nav className="page-nav" aria-label="Library pages">
          <button className="secondary-button" disabled={currentPage === 0} onClick={() => setPage(currentPage - 1)}>Previous</button>
          <span role="status">Page {currentPage + 1} of {pageCount} · {visible.length} titles</span>
          <button className="secondary-button" disabled={currentPage >= pageCount - 1} onClick={() => setPage(currentPage + 1)}>Next</button>
        </nav>}
        <footer className="workspace-footer"><Keyboard size={15} /><span>Arrow keys to navigate titles · Enter to play</span><span>{running.size} running</span></footer>
      </>}
    </main>
  </div>;
}
