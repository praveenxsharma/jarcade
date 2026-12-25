"""Exercise production UI with invented metadata and a mocked desktop bridge.
Does not launch any actual JARs. Requires Python Playwright and Chromium.
"""
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from threading import Thread
import os
from playwright.sync_api import sync_playwright, expect

MOCK = r"""
(() => {
  const games = [
    {name:'Amber Orbit', path:'/games/amber.jar', icon:null, vendor:'Studio A', version:'1.0', favorite:false, playtime:0},
    {name:'Blue Circuit', path:'/games/blue.jar', icon:null, vendor:'Studio B', version:'1.2', favorite:true, playtime:125},
    {name:'Cedar Maze', path:'/games/cedar.jar', icon:null, vendor:null, version:null, favorite:false, playtime:0}
  ];
  const prefs = {active_theme:'xmb', games_directory:null, plus_jar:null};
  const callbacks = new Map(), subscriptions = new Map(), running = new Set();
  let nextId = 0;
  window.testState = {games, prefs, calls:[]};
  function emit(event,payload) {
    for (const [id, entry] of subscriptions)
      if (entry.event === event) callbacks.get(entry.handler)?.({event,id,payload});
  }
  window.testLargeLibrary = n => {
    games.splice(0, games.length, ...Array.from({length:n}, (_,i)=>({
      name:'Synthetic '+String(i).padStart(4,'0'),path:'/games/demo-'+i+'.jar',
      icon:null,vendor:'Fixture',version:'1.0',favorite:false,playtime:0
    })));
  };
  window.testExit = path => {
    running.delete(path);
    games.find(g=>g.path===path).playtime += 65;
    emit('game-exited',path);
  };
  window.testFail = path => { emit('game-error', 'Emulator failed (synthetic)'); window.testExit(path); };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = {unregisterListener(){}};
  window.__TAURI_INTERNALS__ = {
    transformCallback(fn) {callbacks.set(++nextId,fn); return nextId},
    async invoke(cmd,args={}) {
      window.testState.calls.push({cmd,args});
      if (cmd==='plugin:event|listen') {subscriptions.set(++nextId,args);return nextId}
      if (cmd==='plugin:event|unlisten') {subscriptions.delete(args.eventId);return}
      if (cmd==='get_library_data') return {...structuredClone(prefs), games:Object.fromEntries(games.map(g=>[g.path,{favorite:g.favorite,playtime:g.playtime}]))};
      if (cmd==='get_runtime_status') return {java_available:true,legacy_available:true,plus_available:!!prefs.plus_jar};
      if (cmd==='scan_directory') return {games:structuredClone(games),folder:prefs.games_directory||'/games',skipped:0};
      if (cmd==='get_running_games') return [...running];
      if (cmd==='get_game_icons') return Object.fromEntries(args.paths.map(path => [path,null]));
      if (cmd==='toggle_favorite') {const g=games.find(g=>g.path===args.gamePath);return (g.favorite=!g.favorite)}
      if (cmd==='set_theme') {prefs.active_theme=args.id;return}
      if (cmd==='save_preferences') {prefs.games_directory=args.gamesDirectory; prefs.plus_jar=args.plusJar;return}
      if (cmd==='launch_game') {running.add(args.gamePath);emit('game-started',args.gamePath);return}
      throw Error('Unknown invoke: '+cmd);
    }
  }
})();
"""

def main():
    root = Path(__file__).resolve().parents[1]
    server = ThreadingHTTPServer(("127.0.0.1", 0), partial(SimpleHTTPRequestHandler, directory=root / "dist"))
    Thread(target=server.serve_forever, daemon=True).start()
    url = f"http://127.0.0.1:{server.server_port}"
    try:
        with sync_playwright() as pw:
            launch_args = {"headless": True, "args": ["--no-sandbox"]}
            if os.environ.get("CHROMIUM_PATH"):
                launch_args["executable_path"] = os.environ["CHROMIUM_PATH"]
            browser = pw.chromium.launch(**launch_args)
            page = browser.new_page(viewport={"width":1280,"height":800})
            errors, remote = [], []
            page.on("pageerror", lambda error: errors.append(str(error)))
            page.on("request", lambda req: remote.append(req.url) if not req.url.startswith(url) else None)
            page.add_init_script(MOCK)
            page.goto(url)
            expect(page.locator(".game-card")).to_have_count(3)
            page.get_by_role("textbox", name="Search games").fill("studio a")
            expect(page.locator(".game-card")).to_have_count(1)
            page.get_by_role("button", name="Add Amber Orbit to favorites").click()
            page.get_by_role("textbox", name="Search games").fill("")
            page.get_by_role("button", name="Favorites", exact=True).click()
            expect(page.locator(".game-card")).to_have_count(2)
            page.get_by_role("button", name="All games", exact=True).click()
            page.get_by_role("button", name="List view").click()
            # Tab/focus can enter a different title than the preceding detail panel.
            page.locator(".game-select").nth(1).focus()
            page.keyboard.press("Enter")
            expect(page.get_by_role("button",name="Already running")).to_be_disabled()
            assert page.evaluate("window.testState.calls.filter(x=>x.cmd==='launch_game').at(-1).args.gamePath") == "/games/blue.jar"
            page.evaluate("window.testExit('/games/blue.jar')")
            expect(page.get_by_role("button",name="Play game")).to_be_enabled()
            # Restore invented fixture history before the later lifecycle checks.
            page.evaluate("window.testState.games[1].playtime = 125")
            page.get_by_role("button",name="Refresh").click()
            page.locator(".game-select").first.focus()
            page.keyboard.press("ArrowDown")
            expect(page.locator(".detail-panel h2")).to_have_text("Blue Circuit")
            page.get_by_role("button", name="Settings", exact=True).click()
            page.get_by_label("Games folder", exact=True).fill("/games")
            page.get_by_label("FreeJ2ME-Plus standalone JAR (optional)").fill("/trusted/freej2me_plus.jar")
            page.get_by_role("button", name="Save preferences").click()
            expect(page.get_by_text("Preferences saved.", exact=True)).to_be_visible()
            page.get_by_role("button", name="Graphite", exact=False).click()
            expect(page.get_by_role("button", name="Graphite", exact=False)).to_have_attribute("aria-pressed","true")
            page.get_by_role("button", name="All games", exact=True).click()
            page.get_by_label("Launch engine").select_option("plus")
            page.get_by_role("button",name="Play game").click()
            expect(page.get_by_role("button",name="Already running")).to_be_disabled()
            assert page.evaluate("window.testState.calls.filter(x=>x.cmd==='launch_game').at(-1).args.engine") == "plus"
            scans_before = page.evaluate("window.testState.calls.filter(x=>x.cmd==='scan_directory').length")
            page.evaluate("window.testExit('/games/blue.jar')")
            expect(page.get_by_role("button",name="Play game")).to_be_enabled()
            expect(page.locator(".detail-panel")).to_contain_text("3m")
            assert page.evaluate("window.testState.calls.filter(x=>x.cmd==='scan_directory').length") == scans_before
            page.get_by_role("button",name="Play game").click()
            page.evaluate("window.testFail('/games/blue.jar')")
            expect(page.get_by_role("button",name="Play game")).to_be_enabled()
            expect(page.get_by_role("alert")).to_contain_text("Emulator failed (synthetic)")
            page.get_by_role("button",name="Dismiss error").click()
            expect(page.get_by_role("alert")).to_have_count(0)
            for width,height in [(1280,800),(800,600),(380,720)]:
                page.set_viewport_size({"width":width,"height":height})
                assert page.evaluate("document.documentElement.scrollWidth <= innerWidth"), f"Overflow at {width}"
                expect(page.get_by_role("button",name="Play game")).to_be_visible()
                page.get_by_role("button",name="Settings",exact=True).click()
                expect(page.get_by_label("Games folder",exact=True)).to_be_visible()
                assert page.evaluate("document.documentElement.scrollWidth <= innerWidth"), f"Settings overflow at {width}"
                page.get_by_role("button",name="All games",exact=True).click()
            if os.environ.get("JARCADE_SCREENSHOT"):
                page.set_viewport_size({"width":1280,"height":800})
                page.screenshot(path=os.environ["JARCADE_SCREENSHOT"],full_page=True)
            # A large library must not allocate a card or thumbnail request per title.
            page.evaluate("window.testLargeLibrary(1500)")
            page.get_by_role("button",name="Refresh").click()
            expect(page.locator(".game-card")).to_have_count(36)
            expect(page.get_by_role("navigation",name="Library pages")).to_contain_text("Page 1 of 42")
            page.get_by_role("button",name="Next",exact=True).click()
            expect(page.get_by_role("navigation",name="Library pages")).to_contain_text("Page 2 of 42")
            expect(page.locator(".game-card").first).to_contain_text("Synthetic 0036")
            page.get_by_role("textbox",name="Search games").fill("Synthetic 1499")
            expect(page.locator(".game-card")).to_have_count(1)
            expect(page.locator(".game-card").first).to_contain_text("Synthetic 1499")
            assert page.evaluate("window.testState.calls.filter(x=>x.cmd==='get_game_icons').every(x=>x.args.paths.length<=12)")
            assert not errors, errors
            assert not remote, remote
            browser.close()
            print("Passed: search, favorites, keyboard, settings, themes, engine selection, launch/exit lifecycle, and three responsive sizes; no external requests.")
    finally:
        server.shutdown()

if __name__ == "__main__":
    main()
