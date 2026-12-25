/*
	This file is part of FreeJ2ME.

	FreeJ2ME is free software: you can redistribute it and/or modify
	it under the terms of the GNU General Public License as published by
	the Free Software Foundation, either version 3 of the License, or
	(at your option) any later version.

	FreeJ2ME is distributed in the hope that it will be useful,
	but WITHOUT ANY WARRANTY; without even the implied warranty of
	MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
	GNU General Public License for more details.

	You should have received a copy of the GNU General Public License
	along with FreeJ2ME.  If not, see http://www.gnu.org/licenses/
*/
package org.recompile.mobile;

import java.net.URL;
import java.io.InputStream;

import java.awt.event.KeyEvent;

import javax.microedition.lcdui.Display;
import javax.microedition.lcdui.Displayable;
import javax.microedition.lcdui.Canvas;
import javax.microedition.lcdui.game.GameCanvas;
import javax.microedition.lcdui.Image;
import javax.microedition.m3g.Graphics3D;

import java.awt.image.BufferedImage;


/*

	Mobile Platform

*/

public class MobilePlatform
{

	private PlatformImage lcd;
	private PlatformGraphics gc;
	public int lcdWidth;
	public int lcdHeight;

	public MIDletLoader loader;

	public Runnable painter;

	public String dataPath = "";

	private final KeyStateTracker keyState = new KeyStateTracker();

	public MobilePlatform(int width, int height)
	{
		lcdWidth = width;
		lcdHeight = height;

		lcd = new PlatformImage(width, height);
		gc = lcd.getGraphics();

		Mobile.setGraphics3D(new Graphics3D());

		painter = new Runnable()
		{
			public void run()
			{
				// Placeholder //
			}
		};
	}

	public void resizeLCD(int width, int height)
	{
		lcdWidth = width;
		lcdHeight = height;

		lcd = new PlatformImage(width, height);
		gc = lcd.getGraphics();
	}

	public BufferedImage getLCD()
	{
		return lcd.getCanvas();
	}

	public void setPainter(Runnable r)
	{
		painter = r;
	}

    private Displayable currentDisplayable() {
        Display display = Mobile.getDisplay();
        return display == null ? null : display.getCurrent();
    }

    private boolean deliverKey(Displayable display, int mask) {
        return display != null && (mask == 0 || !(display instanceof GameCanvas)
            || !((GameCanvas) display).suppressesGameKeyEvents());
    }

    public void keyPressed(int keycode) {
        Displayable display = currentDisplayable();
        if (display == null) return;
        int mask = gameMask(keycode);
        keyState.press(keycode, mask);
        if (deliverKey(display, mask)) display.keyPressed(keycode);
    }

    public void keyReleased(int keycode) {
        Displayable display = currentDisplayable();
        int mask = gameMask(keycode);
        keyState.release(keycode);
        if (deliverKey(display, mask)) display.keyReleased(keycode);
    }

    public void keyRepeated(int keycode) {
        Displayable display = currentDisplayable();
        if (deliverKey(display, gameMask(keycode))) display.keyRepeated(keycode);
    }

    public void pointerDragged(int x, int y) {
        Displayable display = currentDisplayable();
        if (display != null) display.pointerDragged(x, y);
    }

    public void pointerPressed(int x, int y) {
        Displayable display = currentDisplayable();
        if (display != null) display.pointerPressed(x, y);
    }

    public void pointerReleased(int x, int y) {
        Displayable display = currentDisplayable();
        if (display != null) display.pointerReleased(x, y);
    }

    public int readKeyStates() { return keyState.read(); }

    public void resetKeyStates() { keyState.reset(); }

    private int gameMask(int key) { return GameKeyMap.maskForKey(key); }

/*
	******** Jar Loading ********
*/

	public boolean loadJar(String jarurl)
	{
		try
		{
			URL jar = new URL(jarurl);
			loader = new MIDletLoader(new URL[]{jar});
			return true;
		}
		catch (Exception e)
		{
			StartupSignal.failed(e);
            System.out.println(e.getMessage());
            e.printStackTrace();
            return false;
		}

	}

	public void runJar()
	{
		try
		{
			loader.start();
		}
		catch (Exception e)
		{
			throw new IllegalStateException("Error running MIDlet", e);
		}
	}

/*
	********* Graphics ********
*/

	public void flushGraphics(Image img, int x, int y, int width, int height)
	{
		gc.flushGraphics(img, x, y, width, height);

		painter.run();

		//System.gc();
	}

	public void repaint(Image img, int x, int y, int width, int height)
	{
		gc.flushGraphics(img, x, y, width, height);

		painter.run();

		//System.gc();
	}

}
