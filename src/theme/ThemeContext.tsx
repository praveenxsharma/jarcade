import { createContext, useContext, useEffect, useRef, useState, type ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";
import { themes, type Theme } from "./themes";

interface ThemeContextType {
  theme: Theme;
  setTheme: (id: string) => Promise<void>;
  isLoading: boolean;
  error: string | null;
  clearError: () => void;
}

const ThemeContext = createContext<ThemeContextType | undefined>(undefined);

export function ThemeProvider({ children }: { children: ReactNode }) {
  const [theme, setCurrent] = useState(themes.xmb);
  const [isLoading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const busy = useRef(false);
  useEffect(() => {
    let active = true;
    invoke<{ active_theme?: string }>("get_library_data").then(data => {
      if (active && data.active_theme && themes[data.active_theme]) setCurrent(themes[data.active_theme]);
    }).catch(err => {
      if (active) setError(String(err));
    }).finally(() => {
      if (active) setLoading(false);
    });
    return () => { active = false; };
  }, []);

  async function setTheme(id: string) {
    if (!themes[id] || busy.current) return;
    busy.current = true;
    try {
      await invoke("set_theme", { id });
      setCurrent(themes[id]);
      setError(null);
    } catch (err) { setError(String(err)); }
    finally { busy.current = false; }
  }

  return <ThemeContext.Provider value={{ theme, setTheme, isLoading, error, clearError: () => setError(null) }}>{children}</ThemeContext.Provider>;
}

export function useTheme() {
  const value = useContext(ThemeContext);
  if (!value) throw new Error("Missing theme provider");
  return value;
}
