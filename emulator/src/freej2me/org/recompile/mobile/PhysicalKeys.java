/*
 * Part of FreeJ2ME; distributed under GPL-3.0-or-later, see emulator/LICENSE.
 */
package org.recompile.mobile;

import java.util.HashMap;
import java.util.HashSet;
import java.util.Map;
import java.util.Set;

/** Keeps host-key aliases separate; a logical key releases only when its last alias releases. */
public final class PhysicalKeys {
    public enum Kind { FIRST, REPEAT, ALIAS }
    public static final class Press {
        public final int key;
        public final Kind kind;
        Press(int key, Kind kind) { this.key = key; this.kind = kind; }
    }

    private final Map<Integer, Integer> physical = new HashMap<Integer, Integer>();
    private final Map<Integer, Integer> counts = new HashMap<Integer, Integer>();

    public Press press(int host, int logical) {
        Integer previous = physical.get(host);
        if (previous != null) return new Press(previous, Kind.REPEAT);
        int count = counts.containsKey(logical) ? counts.get(logical) : 0;
        physical.put(host, logical);
        counts.put(logical, count + 1);
        return new Press(logical, count == 0 ? Kind.FIRST : Kind.ALIAS);
    }

    public int release(int host) {
        Integer logical = physical.remove(host);
        if (logical == null) return 0;
        int remaining = counts.get(logical) - 1;
        if (remaining != 0) {
            counts.put(logical, remaining);
            return 0;
        }
        counts.remove(logical);
        return logical;
    }

    public boolean contains(int host) { return physical.containsKey(host); }
    public Set<Integer> hostKeys() { return new HashSet<Integer>(physical.keySet()); }

    public Set<Integer> clear() {
        Set<Integer> keys = new HashSet<Integer>(counts.keySet());
        physical.clear();
        counts.clear();
        return keys;
    }
}
