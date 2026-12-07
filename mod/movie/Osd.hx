// LarpFPV's overlay: Betaflight's OSD (drawn with Betaflight's own font) or a simple one, the
// drone's front props at the edges of the picture, and the F8 options menu. The game advances and
// draws this movie every frame by itself; the mod calls the root's fpv_* functions when
// something changes.
//
// The game shows the movie unscaled in a viewport the size of its UI (not 1920x1080), so
// everything is laid out from the stage's real size, again whenever it changes.
//
// Build: ../../tools/build-movie.ps1 (Haxe 4.3). AS3. Fonts: DejaVu Sans Bold (DejaVu-LICENSE)
// and Betaflight's OSD font, bfont.bin from betaflight-default.mcm (GPL-3.0, BFONT-README.md).
// Structure after Z-ROX's menu movie (GPL-3.0-or-later).

import flash.display.GradientType;
import flash.display.Graphics;
import flash.display.Shape;
import flash.display.Sprite;
import flash.display.StageAlign;
import flash.display.StageScaleMode;
import flash.events.Event;
import flash.filters.GlowFilter;
import flash.geom.Matrix;
import flash.text.Font;
import flash.text.TextField;
import flash.text.TextFormat;
import flash.text.TextFormatAlign;

@:font("DejaVuSans-Bold.ttf", " -~°")
class OsdFont extends Font {}

class Overlay extends Sprite {
	static inline var COLS = 30;
	static inline var CELLS = 16 * 30;

	var font:String;
	var w = 0.0;
	var h = 0.0;
	var digital = false;
	var wide = false;

	// The simple OSD.
	var volts:TextField;
	var speed:TextField;
	var alt:TextField;
	var osdOn = false;

	// Betaflight's OSD.
	var bfont:Array<Int> = [];
	var grid:Sprite;
	var cells:Array<Shape> = [];
	var codes:Array<Int> = [];
	var rows = 16;
	var gridOn = false;

	// Props.
	var props:Shape;
	var propsOn = false;
	var propsAmount = 0.0;

	// The analog video look: 4:3 picture, scan lines, snow.
	var fx:Sprite;
	var lines:Shape;
	var snow:Shape;
	var videoOn = false;
	var noise = 0.0;
	// libfpv's analog field, 5 bytes a line (fpvhost.c publish_signal); empty: no signal data
	var sig:Array<Int> = [];
	var sigCount = 0;
	var sigPic = 0;
	var sigRoll = 0.0;
	var veil:Shape;

	// The menu.
	var menu:Sprite;
	var panel:Shape;
	var title:TextField;
	var labels:Array<TextField> = [];
	var values:Array<TextField> = [];
	var footer:TextField;
	var hint:TextField;
	var menuOn = false;
	var menuRows:Array<Array<String>> = [];
	var menuSel = -1;
	var menuFooter = "";

	public function new() {
		super();
		Font.registerFont(OsdFont);
		font = new OsdFont().fontName;
		var hex = BFontData.HEX;
		var i = 0;
		while (i + 1 < hex.length) {
			bfont.push(hexDigit(hex.charCodeAt(i)) * 16 + hexDigit(hex.charCodeAt(i + 1)));
			i += 2;
		}
		props = new Shape();
		addChild(props);
		fx = new Sprite();
		addChild(fx);
		veil = new Shape();
		fx.addChild(veil);
		snow = new Shape();
		fx.addChild(snow);
		lines = new Shape();
		fx.addChild(lines);
		addEventListener(Event.ENTER_FRAME, onFrame);
		grid = new Sprite();
		addChild(grid);
		for (i in 0...CELLS) {
			var s = new Shape();
			grid.addChild(s);
			cells.push(s);
			codes.push(0x20);
		}
		volts = field(this);
		speed = field(this);
		alt = field(this);
		menu = new Sprite();
		addChild(menu);
		panel = new Shape();
		menu.addChild(panel);
		title = field(menu);
		footer = field(menu);
		footer.multiline = true;
		footer.wordWrap = true;
		hint = field(menu);
		apply();
	}

	static function hexDigit(c:Int):Int {
		return c >= 97 ? c - 87 : (c >= 65 ? c - 55 : c - 48);
	}

	function field(parent:Sprite):TextField {
		var t = new TextField();
		t.embedFonts = true;
		t.selectable = false;
		parent.addChild(t);
		return t;
	}

	/** The screen size: the stage's, unless the player reports nothing sensible. */
	function measure():Bool {
		var nw:Float = 1920, nh:Float = 1080;
		var st = flash.Lib.current.stage;
		if (st != null && st.stageWidth > 100 && st.stageHeight > 100) {
			nw = st.stageWidth;
			nh = st.stageHeight;
		}
		if (nw == w && nh == h) return false;
		w = nw;
		h = nh;
		return true;
	}

	/** The OSD's area: 4:3 for analog goggles, 16:9 for digital, centred. */
	function osdBox():{x:Float, y:Float, w:Float, h:Float} {
		if (wide) {
			var bw = Math.min(w, h * 16 / 9);
			var bh = bw * 9 / 16;
			return {x: (w - bw) / 2, y: (h - bh) / 2, w: bw, h: bh};
		}
		var bw = Math.min(w, h * 4 / 3);
		return {x: (w - bw) / 2, y: 0.0, w: bw, h: h};
	}

	function layout() {
		var box = osdBox();
		var size = Math.round(h * 0.042);
		var left = box.x + box.w * 0.05;
		var right = box.x + box.w * 0.95;
		var y = box.y + box.h * 0.865;
		place(volts, TextFormatAlign.LEFT, left, y, box.w * 0.3, size, true);
		place(speed, TextFormatAlign.CENTER, w / 2 - box.w * 0.15, y, box.w * 0.3, size, true);
		place(alt, TextFormatAlign.RIGHT, right - box.w * 0.3, y, box.w * 0.3, size, true);
		layoutGrid();
		drawProps();
		drawLines();
		layoutMenu();
	}

	function place(t:TextField, align:TextFormatAlign, x:Float, y:Float, width:Float, size:Int, outline:Bool, color = 0xFFFFFF) {
		var keep = t.text;
		t.defaultTextFormat = new TextFormat(font, size, color, null, null, null, null, null, align);
		t.x = x;
		t.y = y;
		t.width = width;
		t.height = size * 1.5;
		t.filters = outline ? [new GlowFilter(0x000000, 1.0, 4, 4, 6, 1)] : [];
		t.text = keep;
	}

	// ---- Betaflight's OSD ----------------------------------------------------------------------

	function layoutGrid() {
		var box = osdBox();
		var cw = box.w / COLS, ch = box.h / rows;
		for (i in 0...CELLS) {
			var s = cells[i];
			var r = Std.int(i / COLS), c = i % COLS;
			s.x = box.x + c * cw;
			s.y = box.y + r * ch;
			s.visible = r < rows;
			drawCell(i);
		}
	}

	/** One character of Betaflight's font: 12 x 18 pixels, black outline then white. */
	function drawCell(i:Int) {
		var g = cells[i].graphics;
		g.clear();
		var code = codes[i];
		if (code == 0x20 || code == 0) return;
		var box = osdBox();
		var px = box.w / COLS / 12, py = box.h / rows / 18;
		var base = code * 54;
		for (pass in 0...2) {
			g.beginFill(pass == 0 ? 0x000000 : 0xFFFFFF, 1.0);
			for (row in 0...18) {
				var x0 = -1;
				for (col in 0...13) {
					var on = false;
					if (col < 12) {
						var b = bfont[base + row * 3 + (col >> 2)];
						var v = (b >> (6 - 2 * (col & 3))) & 3;
						on = pass == 0 ? v == 0 : v == 2;
					}
					if (on && x0 < 0) {
						x0 = col;
					} else if (!on && x0 >= 0) {
						g.drawRect(x0 * px, row * py, (col - x0) * px, py);
						x0 = -1;
					}
				}
			}
			g.endFill();
		}
	}

	public function fpv_grid(on:Bool, n:Int, hex:String):String {
		try {
			grid_(on, n, hex);
		} catch (e:Dynamic) {
			return "error: " + Std.string(e);
		}
		var shown = 0;
		for (c in codes) if (c != 0 && c != 0x20) shown++;
		return w + "x" + h + ", " + shown + " characters, font " + bfont.length;
	}

	function grid_(on:Bool, n:Int, hex:String) {
		gridOn = on;
		if (on) {
			var relayout = n != rows && n >= 1 && n <= 16;
			if (relayout) rows = n;
			for (i in 0...CELLS) {
				var code = i * 2 + 1 < hex.length ? hexDigit(hex.charCodeAt(i * 2)) * 16 + hexDigit(hex.charCodeAt(i * 2 + 1)) : 0x20;
				if (code != codes[i]) {
					codes[i] = code;
					if (!relayout) drawCell(i);
				}
			}
			if (relayout) layoutGrid();
		}
		apply();
	}

	// ---- Props -----------------------------------------------------------------------------------

	/** The two front props: spinning blurs reaching in from the lower left and right corners. */
	function drawProps() {
		var g = props.graphics;
		g.clear();
		var rx = h * 0.42, ry = h * 0.30;
		for (cx in [-h * 0.06, w + h * 0.06]) {
			var cy = h * 1.04;
			var m = new Matrix();
			m.createGradientBox(rx * 2, ry * 2, 0, cx - rx, cy - ry);
			g.beginGradientFill(GradientType.RADIAL, [0x2A2A2A, 0x1A1A1A, 0x0E0E0E, 0x0E0E0E], [0.08, 0.22, 0.34, 0.0],
				[0, 160, 238, 255], m);
			g.drawEllipse(cx - rx, cy - ry, rx * 2, ry * 2);
			g.endFill();
		}
	}

	// ---- Analog video ----------------------------------------------------------------------------

	/** Black bars beside the 4:3 picture and the faint dark lines between an analog field's lines. */
	function drawLines() {
		var g = lines.graphics;
		g.clear();
		var bw = wide ? w : Math.min(w, h * 4 / 3);
		var side = (w - bw) / 2;
		if (side > 0) {
			g.beginFill(0x000000, 1.0);
			g.drawRect(0, 0, side, h);
			g.drawRect(w - side, 0, side, h);
			g.endFill();
		}
		var lh = h / 480;
		var v = veil.graphics;
		v.clear();
		if (digital) return;
		// The look of a cheap analog camera and receiver: dark corners and blacks lifted to grey.
		var m = new Matrix();
		m.createGradientBox(bw * 1.25, h * 1.35, 0, side - bw * 0.125, -h * 0.175);
		v.beginGradientFill(GradientType.RADIAL, [0x000000, 0x000000, 0x000000], [0.0, 0.18, 0.62], [0, 170, 255], m);
		v.drawRect(side, 0, bw, h);
		v.endFill();
		v.beginFill(0x2A2A30, 0.10);
		v.drawRect(side, 0, bw, h);
		v.endFill();
		g.beginFill(0x000000, 0.16);
		var y = 0.0;
		while (y < h) {
			g.drawRect(side, y, bw, lh * 0.9);
			y += lh * 2;
		}
		g.endFill();
	}

	/** Snow and torn lines, more as the signal gets worse; redrawn every frame. */
	function onFrame(_:Event) {
		if (!videoOn || digital) return;
		var g = snow.graphics;
		g.clear();
		var bw = wide ? w : Math.min(w, h * 4 / 3);
		var side = (w - bw) / 2;
		if (sigCount > 0 && sigPic > 0) {
			drawSignal(g, side, bw);
			return;
		}
		var lh = h / 480;
		var specks = Std.int(40 + noise * 1400);
		for (pass in 0...2) {
			g.beginFill(pass == 0 ? 0xFFFFFF : 0x000000, 0.18 + noise * 0.55);
			for (i in 0...Std.int(specks / 2)) {
				var sw = lh * (1 + Math.random() * 5);
				g.drawRect(side + Math.random() * (bw - sw), Math.floor(Math.random() * 480) * lh, sw, lh);
			}
			g.endFill();
		}
		if (noise > 0.25 && Math.random() < noise) {
			g.beginFill(0xFFFFFF, 0.08 + noise * 0.3);
			var band = Math.floor(Math.random() * 480) * lh;
			g.drawRect(side, band, bw, lh * (2 + Math.random() * 10 * noise));
			g.endFill();
		}
	}

	/** One field of libfpv's analog signal, line by line: snow where the picture is lost, grain,
		sparkles, a black edge where the line tore sideways, brightness swings, and the blanking
		lines rolling through when the receiver loses sync. */
	function drawSignal(g:Graphics, side:Float, bw:Float) {
		var n = sigCount, pic = sigPic;
		var lh = h / pic;
		var r = sigRoll - Math.floor(sigRoll);
		var off = Math.round(r * n);
		var px = bw / 640;
		var ys:Array<Float> = [];
		for (i in 0...n) ys.push(((i + off) % n) * lh);

		// Black: blanking lines and the edge a torn line leaves.
		g.beginFill(0x000000, 1.0);
		for (i in 0...n) {
			var y = ys[i];
			if (y >= h) continue;
			if (i >= pic) {
				g.drawRect(side, y, bw, lh);
				continue;
			}
			var sh = sig[i * 5 + 3];
			if (sh > 127) sh -= 256;
			if (sh != 0) {
				var sw = Math.abs(sh) / 127 * 0.25 * bw;
				g.drawRect(sh > 0 ? side : side + bw - sw, y, sw, lh);
			}
		}
		g.endFill();

		// Brightness swings, in steps of alpha so lines share fills.
		for (pass in 0...2) {
			for (step in 1...6) {
				var any = false;
				for (i in 0...pic) {
					var y = ys[i];
					if (y >= h) continue;
					var lo = sig[i * 5 + 4] / 255 - 0.5;
					if ((lo > 0) != (pass == 0)) continue;
					var q = Std.int(Math.min(5, Math.abs(lo) * 12));
					if (q != step) continue;
					if (!any) {
						g.beginFill(pass == 0 ? 0xFFFFFF : 0x000000, step * 0.12);
						any = true;
					}
					g.drawRect(side, y, bw, lh);
				}
				if (any) g.endFill();
			}
		}

		// Snow's grey veil where the picture fades out.
		for (step in 1...9) {
			var any = false;
			for (i in 0...pic) {
				var y = ys[i];
				if (y >= h) continue;
				var q = Math.round((1 - sig[i * 5 + 2] / 255) * 8);
				if (q != step) continue;
				if (!any) {
					g.beginFill(0x8A8A8A, step / 8 * 0.85);
					any = true;
				}
				g.drawRect(side, y, bw, lh);
			}
			if (any) g.endFill();
		}

		// Specks: snow and grain. Capped so a lost signal stays cheap to draw.
		var counts:Array<Int> = [];
		var total = 0.0;
		for (i in 0...pic) {
			var c = (1 - sig[i * 5 + 2] / 255) * 26 + sig[i * 5] / 255 * 14;
			counts.push(Std.int(c));
			total += c;
		}
		var scale = total > 1800 ? 1800 / total : 1.0;
		for (pass in 0...2) {
			g.beginFill(pass == 0 ? 0xF4F4F4 : 0x050505, 0.75);
			for (i in 0...pic) {
				var y = ys[i];
				if (y >= h) continue;
				var k = Std.int(counts[i] * scale * 0.5 + Math.random());
				for (_ in 0...k) {
					var sw = px * (1 + Math.random() * 4);
					g.drawRect(side + Math.random() * (bw - sw), y, sw, lh * 0.6);
				}
			}
			g.endFill();
		}

		// Sparkles: short bright streaks, the analog receiver's clicks.
		var left = 500;
		g.beginFill(0xFFFFFF, 0.95);
		for (i in 0...pic) {
			var y = ys[i];
			if (y >= h || left <= 0) continue;
			var d = sig[i * 5 + 1] / 255;
			d = d * d * d;
			var k = Std.int(d * 80 + Math.random());
			if (k > left) k = left;
			left -= k;
			for (_ in 0...k) {
				var sw = px * (2 + Math.random() * 6);
				g.drawRect(side + Math.random() * (bw - sw), y, sw, lh * 0.7);
			}
		}
		g.endFill();
	}

	/** libfpv's analog field from the mod: line count, picture lines, roll, and 5 bytes a line
		as hex. 0 lines: no signal data (digital, or the drone isn't flying). */
	public function fpv_signal(n:Int, pic:Int, roll:Float, hex:String):String {
		var want = n * 5;
		if (n <= 0 || hex.length < want * 2) {
			sigCount = 0;
			return "none";
		}
		if (sig.length != want) sig = [for (_ in 0...want) 0];
		for (i in 0...want)
			sig[i] = hexDigit(hex.charCodeAt(i * 2)) * 16 + hexDigit(hex.charCodeAt(i * 2 + 1));
		sigCount = n;
		sigPic = pic > 0 && pic <= n ? pic : n;
		sigRoll = roll;
		return n + " lines";
	}

	public function fpv_video(on:Bool, n:Float):String {
		videoOn = on;
		noise = Math.min(1.0, Math.max(0.0, n));
		if (!on || digital) snow.graphics.clear();
		drawLines();
		apply();
		return "ok";
	}

	// ---- Menu ------------------------------------------------------------------------------------

	function layoutMenu() {
		var size = Math.round(h * 0.024);
		var rowH = size * 1.65;
		var pw = Math.min(w * 0.9, h * 0.95);
		var px = h * 0.05, py = h * 0.06;
		var pad = size * 0.9;
		while (labels.length < menuRows.length) {
			labels.push(field(menu));
			values.push(field(menu));
		}
		place(title, TextFormatAlign.LEFT, px + pad, py + pad * 0.6, pw - pad * 2, Math.round(size * 1.3), false, 0xFFC832);
		title.text = "LarpFPV options";
		var top = py + pad * 0.6 + size * 2.4;
		for (i in 0...labels.length) {
			var used = i < menuRows.length;
			labels[i].visible = values[i].visible = used;
			if (!used) continue;
			var y = top + i * rowH;
			place(labels[i], TextFormatAlign.LEFT, px + pad, y, pw * 0.5, size, false, i == menuSel ? 0x000000 : 0xFFFFFF);
			place(values[i], TextFormatAlign.RIGHT, px + pw * 0.42, y, pw * 0.58 - pad, size, false, i == menuSel ? 0x000000 : 0xFFFFFF);
			labels[i].text = menuRows[i][0];
			values[i].text = (i == menuSel ? "<  " : "") + menuRows[i][1] + (i == menuSel ? "  >" : "");
		}
		var fy = top + menuRows.length * rowH + size * 0.6;
		place(footer, TextFormatAlign.LEFT, px + pad, fy, pw - pad * 2, Math.round(size * 0.85), false, 0xD8D8D8);
		footer.height = size * 4.2;
		footer.text = menuFooter;
		var hy = fy + size * 4.4;
		place(hint, TextFormatAlign.LEFT, px + pad, hy, pw - pad * 2, Math.round(size * 0.8), false, 0xFFC832);
		hint.text = "Up/Down: choose    Left/Right: change    Enter: open    F8 or Backspace: close";
		var ph = hy + size * 1.6 - py;
		var g = panel.graphics;
		g.clear();
		g.beginFill(0x000000, 0.78);
		g.drawRect(px, py, pw, ph);
		g.endFill();
		g.beginFill(0xFFC832, 1.0);
		g.drawRect(px, py, pw, Math.max(2, size * 0.12));
		g.endFill();
		if (menuSel >= 0 && menuSel < menuRows.length) {
			g.beginFill(0xFFFFFF, 0.92);
			g.drawRect(px + pad * 0.5, top + menuSel * rowH - size * 0.12, pw - pad, rowH * 0.95);
			g.endFill();
		}
	}

	public function fpv_menu(on:Bool, text:String, sel:Int, foot:String):String {
		menuOn = on;
		if (on) {
			menuRows = [];
			for (line in text.split("\n")) {
				var parts = line.split("\t");
				menuRows.push([parts[0], parts.length > 1 ? parts[1] : ""]);
			}
			menuSel = sel;
			menuFooter = foot;
			if (measure()) layout() else layoutMenu();
		}
		apply();
		return w + "x" + h;
	}

	// ---- Common ----------------------------------------------------------------------------------

	function apply() {
		if (measure()) layout();
		volts.visible = speed.visible = alt.visible = osdOn;
		grid.visible = gridOn;
		props.visible = propsOn;
		props.alpha = 1.0 - 0.35 * Math.min(1.0, Math.max(0.0, propsAmount));
		menu.visible = menuOn;
		fx.visible = videoOn;
		snow.visible = !digital;
	}

	public function fpv_style(isDigital:Bool, isWide:Bool):String {
		if (isDigital != digital || isWide != wide) {
			digital = isDigital;
			wide = isWide;
			measure();
			layout();
		}
		apply();
		return w + "x" + h;
	}

	public function fpv_osd(on:Bool, v:String, s:String, a:String):String {
		osdOn = on;
		if (on) {
			if (volts.text != v) volts.text = v;
			if (speed.text != s) speed.text = s;
			if (alt.text != a) alt.text = a;
		}
		apply();
		return w + "x" + h;
	}

	public function fpv_props(on:Bool, amount:Float):String {
		propsOn = on;
		propsAmount = amount;
		apply();
		return w + "x" + h;
	}
}

class Osd {
	static function main() {
		var st = flash.Lib.current.stage;
		if (st != null) {
			st.scaleMode = StageScaleMode.NO_SCALE;
			st.align = StageAlign.TOP_LEFT;
		}
		var o = new Overlay();
		var root:Dynamic = flash.Lib.current;
		root.addChild(o);
		root.fpv_osd = o.fpv_osd;
		root.fpv_props = o.fpv_props;
		root.fpv_grid = o.fpv_grid;
		root.fpv_menu = o.fpv_menu;
		root.fpv_style = o.fpv_style;
		root.fpv_video = o.fpv_video;
		root.fpv_signal = o.fpv_signal;
		#if osd_preview
		o.fpv_props(true, 0.4);
		o.fpv_menu(true, "Drone\tFreestyler\nVideo\tAnalog\nOSD\tBetaflight", 1, "Help text here.");
		#end
	}
}
