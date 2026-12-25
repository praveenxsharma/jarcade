/*
 * Part of FreeJ2ME; distributed under GPL-3.0-or-later, see emulator/LICENSE.
 */
package org.recompile.mobile;

import javax.microedition.lcdui.Canvas;

/** One action mapping for callback-based Canvas and polling-based GameCanvas. */
public final class GameKeyMap {
    private GameKeyMap() { }

    public static int actionForKey(int key) {
        if (Mobile.siemens && key < 0) {
            switch (key) {
                case Mobile.SIEMENS_UP: return Canvas.UP;
                case Mobile.SIEMENS_DOWN: return Canvas.DOWN;
                case Mobile.SIEMENS_LEFT: return Canvas.LEFT;
                case Mobile.SIEMENS_RIGHT: return Canvas.RIGHT;
                case Mobile.SIEMENS_FIRE: return Canvas.FIRE;
                default: return 0;
            }
        }
        if (Mobile.motorola && key < 0) {
            switch (key) {
                case Mobile.MOTOROLA_UP: return Canvas.UP;
                case Mobile.MOTOROLA_DOWN: return Canvas.DOWN;
                case Mobile.MOTOROLA_LEFT: return Canvas.LEFT;
                case Mobile.MOTOROLA_RIGHT: return Canvas.RIGHT;
                case Mobile.MOTOROLA_FIRE: return Canvas.FIRE;
                default: return 0;
            }
        }
        switch (key) {
            case Mobile.KEY_NUM2: case Mobile.NOKIA_UP: return Canvas.UP;
            case Mobile.KEY_NUM8: case Mobile.NOKIA_DOWN: return Canvas.DOWN;
            case Mobile.KEY_NUM4: case Mobile.NOKIA_LEFT: return Canvas.LEFT;
            case Mobile.KEY_NUM6: case Mobile.NOKIA_RIGHT: return Canvas.RIGHT;
            case Mobile.KEY_NUM5: case Mobile.NOKIA_SOFT3: return Canvas.FIRE;
            case Mobile.KEY_NUM1: return Canvas.GAME_A;
            case Mobile.KEY_NUM3: return Canvas.GAME_B;
            case Mobile.KEY_NUM7: return Canvas.GAME_C;
            case Mobile.KEY_NUM9: return Canvas.GAME_D;
            default: return 0;
        }
    }

    public static int keyForAction(int action) {
        // Return the primary key for the selected phone profile. The number
        // pad remains available as an alias on all profiles.
        switch (action) {
            case Canvas.UP: return Mobile.siemens ? Mobile.SIEMENS_UP : Mobile.motorola ? Mobile.MOTOROLA_UP : Mobile.nokia ? Mobile.NOKIA_UP : Mobile.KEY_NUM2;
            case Canvas.DOWN: return Mobile.siemens ? Mobile.SIEMENS_DOWN : Mobile.motorola ? Mobile.MOTOROLA_DOWN : Mobile.nokia ? Mobile.NOKIA_DOWN : Mobile.KEY_NUM8;
            case Canvas.LEFT: return Mobile.siemens ? Mobile.SIEMENS_LEFT : Mobile.motorola ? Mobile.MOTOROLA_LEFT : Mobile.nokia ? Mobile.NOKIA_LEFT : Mobile.KEY_NUM4;
            case Canvas.RIGHT: return Mobile.siemens ? Mobile.SIEMENS_RIGHT : Mobile.motorola ? Mobile.MOTOROLA_RIGHT : Mobile.nokia ? Mobile.NOKIA_RIGHT : Mobile.KEY_NUM6;
            case Canvas.FIRE: return Mobile.siemens ? Mobile.SIEMENS_FIRE : Mobile.motorola ? Mobile.MOTOROLA_FIRE : Mobile.nokia ? Mobile.NOKIA_SOFT3 : Mobile.KEY_NUM5;
            case Canvas.GAME_A: return Mobile.KEY_NUM1;
            case Canvas.GAME_B: return Mobile.KEY_NUM3;
            case Canvas.GAME_C: return Mobile.KEY_NUM7;
            case Canvas.GAME_D: return Mobile.KEY_NUM9;
            default: throw new IllegalArgumentException("Unknown game action: " + action);
        }
    }

    public static int maskForKey(int key) {
        int action = actionForKey(key);
        return action == 0 ? 0 : (1 << action);
    }
}
