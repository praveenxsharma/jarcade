export interface Theme {
  id: string;
  name: string;
  description: string;
  accent: string;
  accentSoft: string;
  backdrop: string;
  surface: string;
}

export const themes: Record<string, Theme> = {
  xmb: {
    id: "xmb", name: "Midnight", description: "Deep ink, cool blue and crisp glass-free surfaces.",
    accent: "#94c6ff", accentSoft: "#2a4666", backdrop: "#101723", surface: "#192331",
  },
  xmb_wave: {
    id: "xmb_wave", name: "Aurora", description: "Quiet teal and violet with a static atmospheric wash.",
    accent: "#86efca", accentSoft: "#234b48", backdrop: "#102322", surface: "#183431",
  },
  minimal: {
    id: "minimal", name: "Graphite", description: "Warmer charcoal with amber highlights.",
    accent: "#f2c48d", accentSoft: "#594333", backdrop: "#20201f", surface: "#2c2b29",
  },
};
