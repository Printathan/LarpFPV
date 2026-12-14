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

	// Props: the drone's own props, motors, arms (or ducts) where the camera really sees them.
	// Camera space: x right, y up, z forward, metres (fpvhost.c publish_props).
	var props:Shape;
	var propsOn = false;
	var pTan = 1.0;
	var pR = 0.065;
	var pBlades = 3;
	var pDucted = false;
	// Optional native guard section, in metres from the propeller plane.
	var rimOuter = 0.0;
	var rimInner = 0.0;
	var rimTop = 0.0;
	var rimDepth = 0.0;
	var pBroken = 0;
	var pAx:Array<Float> = [1, 0, 0, 0, 0, 1, 0, 1, 0]; // the drone's right, forward, up
	var pC:Array<Float> = [0, 0, 0];
	var pHub:Array<Float> = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
	var cFirst = true;
	var cX = 0.0;
	var cY = 0.0;
	var pRpm:Array<Float> = [0, 0, 0, 0];
	var pDir:Array<Float> = [1, -1, -1, 1];
	var pPhase:Array<Float> = [0.0, 0.0, 0.0, 0.0];
	var pPosed = false;
	var propErr = "";
	public var diag = "";
	var pLast = -1;
	var poly:Array<Float> = [];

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
	var fieldParity = 0;
	var veil:Shape;

	// The menu.
	var menu:Sprite;
	var panel:Shape;
	var title:TextField;
	var labels:Array<TextField> = [];
	var values:Array<TextField> = [];
	var footer:TextField;
	var hint:TextField;
	var notice:TextField;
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
		notice = field(this);
		notice.text = 'Please switch to a 5" and the Air65 or Meteor75 for tracked LOS';
		notice.visible = false;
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

	/** Betaflight's grid. Analog goggles set to 16:9 stretch the whole signal, characters included.
		Digital goggles draw the characters themselves: over a 16:9 picture the 30 columns keep their
		4:3 shape and sit in the middle, not stretched to a third wider. */
	function gridBox():{x:Float, y:Float, w:Float, h:Float} {
		var box = osdBox();
		if (!digital) return box;
		var gw = Math.min(box.w, box.h * 4 / 3);
		return {x: box.x + (box.w - gw) / 2, y: box.y, w: gw, h: box.h};
	}

	public function fpv_notice(on:Bool):String {
		notice.visible = on;
		measure();
		layout();
		return "ok";
	}

	function layout() {
		place(notice, TextFormatAlign.CENTER, w*0.05, h*0.26, w*0.9, Math.round(Math.min(h*0.031,w*0.023)), true);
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
		var box = gridBox();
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
		var box = gridBox();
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

	static inline var NEAR = 0.004;
	static inline var TWO_PI = 6.283185307179586;
	// Crossfade from sharp blades to the exposure-integrated disc and residual streaks.
	static inline var BLADE_RPM = 300.0;
	static inline var BLUR_RPM = 2400.0;

	/** The drone's props, motors and arms (or ducts), in 3D where the onboard camera sees them,
		redrawn every frame so the blades turn smoothly. At a normal field of view only the front
		props' tips reach into the lower corners; at a wide one the motors and arms show too. */
	function drawProps() {
		var g = props.graphics;
		g.clear();
		if (!propsOn || w <= 0) return;
		var now = flash.Lib.getTimer();
		var dt = pLast < 0 ? 0.0 : Math.min(0.1, (now - pLast) / 1000);
		pLast = now;
		for (m in 0...4) {
			if (Math.abs(pRpm[m]) > 10) pDir[m] = pRpm[m] > 0 ? 1 : -1;
			pPhase[m] = (pPhase[m] + pRpm[m] / 60 * TWO_PI * dt) % TWO_PI;
		}
		if (!pDucted)
			for (m in 0...4) drawArm(g, m);
		// far to near, so nearer parts cover farther ones
		var order = [0, 1, 2, 3];
		for (i in 1...4) {
			var j = i;
			while (j > 0 && dist2(order[j - 1]) < dist2(order[j])) {
				var s = order[j];
				order[j] = order[j - 1];
				order[j - 1] = s;
				j--;
			}
		}
		for (m in order) {
			var hx = pHub[m * 3], hy = pHub[m * 3 + 1], hz = pHub[m * 3 + 2];
			if (!inView(hx, hy, hz, pR * (pDucted ? 1.4 : 1.15))) continue;
			drawMotor(g, m);
			if (pDucted) drawDuct(g, m, false);
			drawProp(g, m);
			if (pDucted) drawDuct(g, m, true);
		}
	}

	inline function dist2(m:Int):Float {
		var x = pHub[m * 3], y = pHub[m * 3 + 1], z = pHub[m * 3 + 2];
		return x * x + y * y + z * z;
	}

	/** Whether a sphere around a camera-space point can show on screen. */
	function inView(x:Float, y:Float, z:Float, r:Float):Bool {
		if (z + r < NEAR) return false;
		var tw = pTan * w / h;
		var nx = 1 / Math.sqrt(1 + tw * tw), ny = 1 / Math.sqrt(1 + pTan * pTan);
		if ((x - z * tw) * nx > r || (-x - z * tw) * nx > r) return false;
		if ((y - z * pTan) * ny > r || (-y - z * pTan) * ny > r) return false;
		return true;
	}

	/** Adds a point to the polygon: base + u along the drone's right, v along its forward, o along
		its up. */
	inline function pt(bx:Float, by:Float, bz:Float, u:Float, v:Float, o:Float) {
		poly.push(bx + u * pAx[0] + v * pAx[3] + o * pAx[6]);
		poly.push(by + u * pAx[1] + v * pAx[4] + o * pAx[7]);
		poly.push(bz + u * pAx[2] + v * pAx[5] + o * pAx[8]);
	}

	/** Draws the polygon as one contour of the current fill: cut at the near plane, projected
		with the game camera's field of view; then empties it. */
	function contour(g:Graphics) {
		var n = Std.int(poly.length / 3);
		var f = h * 0.5 / pTan, cx = w * 0.5, cy = h * 0.5;
		cFirst = true;
		for (i in 0...n) {
			var a = i * 3, b = ((i + 1) % n) * 3;
			var za = poly[a + 2], zb = poly[b + 2];
			var ina = za >= NEAR, inb = zb >= NEAR;
			if (ina) put(g, cx + poly[a] / za * f, cy - poly[a + 1] / za * f);
			if (ina != inb) {
				var t = (NEAR - za) / (zb - za);
				put(g, cx + (poly[a] + t * (poly[b] - poly[a])) / NEAR * f, cy - (poly[a + 1] + t * (poly[b + 1] - poly[a + 1])) / NEAR * f);
			}
		}
		if (!cFirst) g.lineTo(cX, cY);
		poly = [];
	}

	function put(g:Graphics, sx:Float, sy:Float) {
		if (cFirst) {
			g.moveTo(sx, sy);
			cX = sx;
			cY = sy;
			cFirst = false;
		} else {
			g.lineTo(sx, sy);
		}
	}

	/** A circle (or arc) of radius r around the hub, at height o, as a contour. */
	function circle(g:Graphics, m:Int, r:Float, o:Float, segs:Int, reverse = false) {
		var hx = pHub[m * 3], hy = pHub[m * 3 + 1], hz = pHub[m * 3 + 2];
		for (i in 0...segs) {
			var t = (reverse ? segs - i : i) / segs * TWO_PI;
			pt(hx, hy, hz, Math.cos(t) * r, Math.sin(t) * r, o);
		}
		contour(g);
	}

	/** Whether the outside of a cylinder's wall faces the camera at angle t. */
	inline function facing(m:Int, t:Float, r:Float, o:Float):Bool {
		var c = Math.cos(t), s = Math.sin(t);
		var nx = c * pAx[0] + s * pAx[3], ny = c * pAx[1] + s * pAx[4], nz = c * pAx[2] + s * pAx[5];
		var px = pHub[m * 3] + nx * r + o * pAx[6], py = pHub[m * 3 + 1] + ny * r + o * pAx[7],
			pz = pHub[m * 3 + 2] + nz * r + o * pAx[8];
		return nx * px + ny * py + nz * pz < 0;
	}

	/** A cylinder's wall around the hub from height o1 down to o2: the half facing the camera,
		or the far half (seen from inside). */
	function wall(g:Graphics, m:Int, r:Float, o1:Float, o2:Float, segs:Int, front:Bool) {
		var hx = pHub[m * 3], hy = pHub[m * 3 + 1], hz = pHub[m * 3 + 2];
		for (i in 0...segs) {
			var t0 = i / segs * TWO_PI, t1 = (i + 1) / segs * TWO_PI;
			if (facing(m, (t0 + t1) * 0.5, r, (o1 + o2) * 0.5) != front) continue;
			var c0 = Math.cos(t0) * r, s0 = Math.sin(t0) * r, c1 = Math.cos(t1) * r, s1 = Math.sin(t1) * r;
			pt(hx, hy, hz, c0, s0, o1);
			pt(hx, hy, hz, c1, s1, o1);
			pt(hx, hy, hz, c1, s1, o2);
			pt(hx, hy, hz, c0, s0, o2);
			contour(g);
		}
	}

	/** The carbon arm from the frame's middle out under the motor, ending in the round motor mount. */
	function drawArm(g:Graphics, m:Int) {
		var dx = pHub[m * 3] - pC[0], dy = pHub[m * 3 + 1] - pC[1], dz = pHub[m * 3 + 2] - pC[2];
		var du = dx * pAx[0] + dy * pAx[1] + dz * pAx[2];
		var dv = dx * pAx[3] + dy * pAx[4] + dz * pAx[5];
		var dh = dx * pAx[6] + dy * pAx[7] + dz * pAx[8];
		var len = Math.sqrt(du * du + dv * dv);
		if (len < 1e-4) return;
		if (!inView(pC[0] + dx * 0.6, pC[1] + dy * 0.6, pC[2] + dz * 0.6, len * 0.5 + pR * 0.4)) return;
		var eu = du / len, ev = dv / len;
		var half = pR * 0.11, pad = pR * 0.25, o = dh - pR * 0.34;
		aE = [eu, ev, o];
		g.beginFill(0x17171A, 1.0);
		at(len * 0.7, -half);
		at(len - pad * 0.9, -half);
		for (i in 0...13) {
			var a = -Math.PI / 2 + i / 12 * Math.PI;
			at(len + Math.sin(a) * pad, -Math.cos(a) * pad);
		}
		at(len - pad * 0.9, half);
		at(len * 0.7, half);
		contour(g);
		g.endFill();
	}

	var aE:Array<Float> = [1, 0, 0];

	/** A point of the arm: s out along it, q across it. */
	function at(s:Float, q:Float) {
		pt(pC[0], pC[1], pC[2], aE[0] * s - aE[1] * q, aE[1] * s + aE[0] * q, aE[2]);
	}

	/** The motor's bell under the prop: its wall facing the camera and its top. */
	function drawMotor(g:Graphics, m:Int) {
		var rb = pR * 0.22, top = -pR * 0.05, bottom = -pR * 0.34;
		g.beginFill((five() ? 0x502078 : 0x1E1E22), 1.0);
		wall(g, m, rb, top, bottom, 20, true);
		g.endFill();
		g.beginFill((five() ? 0x9961D6 : 0x515961), 0.95);
		wall(g,m,rb,top,top-pR*0.024,24,true);
		wall(g,m,rb,bottom+pR*0.037,bottom+pR*0.021,24,true);
		g.endFill();
		g.beginFill(0x080A0F);
		wall(g,m,rb,top-pR*0.17,top-pR*0.22,24,true);
		g.endFill();
		g.beginFill(0xAF653C,0.8);
		wall(g,m,rb,top-pR*0.188,top-pR*0.207,24,true);
		g.endFill();
		var tx = pHub[m * 3] + top * pAx[6], ty = pHub[m * 3 + 1] + top * pAx[7], tz = pHub[m * 3 + 2] + top * pAx[8];
		if (tx * pAx[6] + ty * pAx[7] + tz * pAx[8] < 0) {
			g.beginFill((five() ? 0x7035AD : 0x34343A), 1.0);
			circle(g, m, rb, top, 20);
			g.endFill();
		}
	}

	/** A whoop's duct around the prop: the far half (seen from inside) before the prop, the near
		half after it. */
	function drawDuct(g:Graphics, m:Int, front:Bool) {
		if (rimOuter > 0) {
			// The inside is visible behind the propeller. The nearer wall
			// and molded lip cover it in front. Keep the centre open.
			var r = front ? rimOuter : rimInner;
			var bevel = 0.00052;
			g.beginFill(front ? 0x405D9C : 0x536FB3);
			wall(g, m, r, rimTop, -rimDepth, 48, front);
			g.endFill();
			g.beginFill(front ? 0x6580C0 : 0x93A7CD);
			wall(g, m, r, rimTop, rimTop - bevel, 48, front);
			g.endFill();
			if (front) {
				g.beginFill(rimOuter < 0.02 ? 0x62B1A5 : 0xADB6D0);
				circle(g, m, rimOuter, rimTop, 48);
				circle(g, m, rimInner, rimTop, 48, true);
				g.endFill();
			}
			return;
		}
		g.beginFill(front ? 0x141417 : 0x26262B, 1.0);
		wall(g, m, pR * 1.12, pR * 0.2, -pR * 0.45, 36, front);
		g.endFill();
		g.beginFill(front ? 0x51575E : 0x353B43, 0.9);
		wall(g,m,pR*1.12,pR*0.2,pR*0.164,36,front);
		g.endFill();
	}

	// Root to tip: swept, tapered polycarbonate with a raised leading edge.
	static var station = [0.13, 0.23, 0.38, 0.56, 0.73, 0.86, 0.95, 0.99, 1.0];
	static var chord = [0.32, 0.31, 0.255, 0.198, 0.16, 0.128, 0.09, 0.052, 0.0];

	// Measured from Innerscene's CC0 5136 front-left blade, normalized by radius.
	static var sweep5136 = [-0.012,-0.044,-0.078,-0.095,-0.128,-0.165,-0.195,-0.207,-0.21];
	static var chord5136 = [0.224,0.275,0.233,0.170,0.120,0.087,0.065,0.040,0.0];
	static var rise5136 = [0.021,0.058,0.050,0.039,0.027,0.019,0.015,0.009,0.0];
	inline function five():Bool return !pDucted && pBlades == 3 && pR >= 0.060 && pR <= 0.0675;

	function bladeEdge(m:Int, phase:Float, i:Int, edge:Float) {
		var r = station[i], d = pDir[m];
		var a = phase + d * (edge * chord[i] - 0.11*r - 0.32*r*r*r);
		var lift = edge * chord[i] * r * (0.62 - 0.43*r);
		if (five()) {
			a = phase + d * (sweep5136[i] + edge * chord5136[i]);
			lift = edge * rise5136[i];
		}
		pt(pHub[m*3], pHub[m*3+1], pHub[m*3+2], pR*r*Math.cos(a), pR*r*Math.sin(a), pR*lift);
	}

	function blades(g:Graphics, m:Int, phase:Float, lo:Float, hi:Float, color:Int, opacity:Float) {
		if (opacity < 0.004) return;
		g.beginFill(color, opacity);
		for (b in 0...pBlades) {
			var a = phase + b*TWO_PI/pBlades;
			for (i in 0...station.length) bladeEdge(m, a, i, hi);
			for (i in 1...station.length) bladeEdge(m, a, station.length-1-i, lo);
			contour(g);
		}
		g.endFill();
	}

	function drawProp(g:Graphics, m:Int) {
		if (pBroken & (1 << m) != 0) return;
		var rpm = Math.abs(pRpm[m]);
		var blur = Math.max(0., Math.min(1., (rpm-BLADE_RPM)/(BLUR_RPM-BLADE_RPM)));
		blur = blur*blur*(3-2*blur);
		if (blur > 0) {
			// Shutter-integrated coverage falls with blade chord / circumference.
			for (k in 0...8) {
				var width = five() ? chord5136 : chord;
				var a = pBlades * (width[k] + width[k+1]) / TWO_PI;
				g.beginFill((five() ? 0xC94A0F : 0x151921), Math.min(0.64, a*0.89)*blur);
				circle(g, m, pR*station[k+1], 0, 36);
				circle(g, m, pR*station[k], 0, 36, true);
				g.endFill();
			}
			// Residual blade streaks follow the real motor phase. Wider exposure at high RPM.
			var arc = Math.min(0.95, rpm*TWO_PI/60/1600);
			var alpha = blur * (0.16 - 0.095*arc);
			for (i in 0...4) {
				var a = pPhase[m] - pDir[m]*arc*i/3;
				blades(g, m, a, -1, 1, (five() ? 0xE4560F : 0x161B23), alpha);
			}
			blades(g, m, pPhase[m], 0.58, 1, (five() ? 0xFFBD78 : 0xCAD7E1), 0.09*blur);
		}
		var sharp = 1-blur;
		blades(g, m, pPhase[m], -1, 1, (five() ? 0xCF3808 : 0x10151C), 0.90*sharp);
		blades(g, m, pPhase[m], -0.18, 0.92, (five() ? 0xFF801F : 0x526172), 0.38*sharp);
		blades(g, m, pPhase[m], 0.77, 1, (five() ? 0xFFCC85 : 0xCAD6DD), 0.55*sharp);
		blades(g, m, pPhase[m], -1, -0.89, (five() ? 0x842504 : 0x879397), 0.29*sharp);
		// Moulded hub, bevelled locknut and exposed spindle.
		g.beginFill((five() ? 0xDE500F : 0x161A21)); circle(g,m,pR*0.168,0,24); g.endFill();
		g.beginFill(0x464D55); wall(g,m,pR*0.094,pR*0.062,0,12,true); g.endFill();
		g.beginFill(0x9DA4A8); circle(g,m,pR*0.096,pR*0.062,6); g.endFill();
		g.beginFill(0x20242A); circle(g,m,pR*0.071,pR*0.064,6); g.endFill();
		g.beginFill(0x80848A); circle(g,m,pR*0.038,pR*0.07,12); g.endFill();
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
		v.beginGradientFill(GradientType.RADIAL, [0x000000, 0x000000, 0x000000], [0.0, 0.09, 0.43], [0, 170, 255], m);
		v.drawRect(side, 0, bw, h);
		v.endFill();
		v.beginFill(0x252D38, 0.085);
		v.drawRect(side, 0, bw, h);
		v.endFill();
		g.beginFill(0x100C18, 0.105);
		var y = 0.0;
		while (y < h) {
			g.drawRect(side, y, bw, lh * 0.9);
			y += lh * 2;
		}
		g.endFill();
	}

	// Strong-link DVR texture at video resolution, independent of RF loss.
	// Batch short horizontal luma runs, wide chroma patches and alternating field lines.
	function drawDvr(g:Graphics, side:Float, bw:Float) {
		var u = bw/720, v = h/480;
		fieldParity = 1-fieldParity;
		for (pass in 0...2) {
			g.beginFill(pass == 0 ? 0xFDFAED : 0x06101A, 0.105);
			for (i in 0...350) {
				var dx = 1 + Std.int(Math.random()*6);
				var x = Std.int(Math.random()*(720-dx));
				var y = 2*Std.int(Math.random()*240) + fieldParity;
				g.drawRect(side+x*u, y*v, dx*u, v);
			}
			g.endFill();
			// Correlated color noise occupies more samples than luma noise.
			g.beginFill(pass == 0 ? 0xCB426E : 0x19B2AC, 0.047);
			for (i in 0...72) {
				var dx = 6 + Std.int(Math.random()*31);
				var x = Std.int(Math.random()*(720-dx));
				var y = 2*Std.int(Math.random()*239);
				g.drawRect(side+x*u,y*v,dx*u,v*2);
			}
			g.endFill();
			g.beginFill(pass == 0 ? 0xFFFFE8 : 0x0B0522, 0.039);
			for (i in 0...33) {
				var y = 2*Std.int(Math.random()*240) + fieldParity;
				g.drawRect(side, y*v, bw, v);
			}
			g.endFill();
		}
		// Faint 8-line blocks suggest DVR quantization.
		g.beginFill(0x1C1227, 0.031);
		for (i in 0...54) {
			var x = Std.int(Math.random()*89)*8;
			var y = Std.int(Math.random()*60)*8;
			g.drawRect(side+x*u, y*v, u*16, v*8);
		}
		g.endFill();
	}

	/** Snow and torn lines, more as the signal gets worse; redrawn every frame. */
	function onFrame(_:Event) {
		if (propsOn) {
			try {
				drawProps();
			} catch (e:Dynamic) {
				propErr = Std.string(e);
			}
		}
		if (!videoOn || digital) return;
		var g = snow.graphics;
		g.clear();
		var bw = wide ? w : Math.min(w, h * 4 / 3);
		var side = (w - bw) / 2;
		drawDvr(g, side, bw);
		if (sigCount > 0 && sigPic > 0) {
			drawSignal(g, side, bw);
			return;
		}
		var lh = h / 480;
		if (noise <= 0) return;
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

	/** The props' geometry (Rust overlay.rs props_text): tan, radius, blades, ducted, broken
		bits, the drone's right, forward and up axes, the frame's centre, the four hubs. */
	public function fpv_props(on:Bool, geometry:String):String {
		// "rpm:a,b,c,d": only the props' rpm (the movie's root takes no more than its first
		// functions: a further one is refused with a ReferenceError)
		if (geometry.substr(0, 4) == "rpm:") {
			var r = geometry.substr(4).split(",");
			for (i in 0...4) pRpm[i] = i < r.length ? Std.parseFloat(r[i]) : 0.0;
			return propErr == "" ? "ok" : "draw error: " + propErr;
		}
		var v:Array<Float> = [];
		for (s in geometry.split(",")) v.push(Std.parseFloat(s));
		if (on && v.length >= 29) {
			pTan = v[0] > 0.01 ? v[0] : 1.0;
			pR = v[1];
			pBlades = Std.int(v[2]);
			pDucted = v[3] != 0;
			pBroken = Std.int(v[4]);
			for (i in 0...9) pAx[i] = v[5 + i];
			for (i in 0...3) pC[i] = v[14 + i];
			for (i in 0...12) pHub[i] = v[17 + i];
			rimOuter = 0.0;
			if (pDucted && v.length >= 33 && v[29] > v[30] && v[30] > pR && v[31] > 0 && v[32] > 0) {
				rimOuter = v[29];
				rimInner = v[30];
				rimTop = v[31];
				rimDepth = v[32];
			}
			if (!pPosed) {
				// at rest the props stand as mirror images left and right, like on a real quad
				pPosed = true;
				for (m in 0...4) {
					var right = pHub[m * 3] * pAx[0] + pHub[m * 3 + 1] * pAx[1] + pHub[m * 3 + 2] * pAx[2] > 0;
					pDir[m] = right ? -1 : 1;
					pPhase[m] = right ? 0.35 : Math.PI - 0.35;
				}
			}
		}
		propsOn = on && v.length >= 29;
		try {
			drawProps();
		} catch (e:Dynamic) {
			propErr = Std.string(e);
			return "draw error: " + propErr;
		}
		apply();
		return w + "x" + h + (diag != "" ? " registration: " + diag : "") + (propErr != "" ? " draw: " + propErr : "");
	}

	/** Each prop's rpm (+ turns from the drone's right toward its forward). */
	public function fpv_prop_rpm(a:Float, b:Float, c:Float, d:Float):String {
		pRpm[0] = a;
		pRpm[1] = b;
		pRpm[2] = c;
		pRpm[3] = d;
		return propErr == "" ? "ok" : "draw error: " + propErr;
	}
}

class Osd {
	static function failed(a:Bool, b:Bool):String {
		var root:Dynamic = flash.Lib.current;
		return root.fpv_error;
	}

	static function main() {
		var st = flash.Lib.current.stage;
		if (st != null) {
			st.scaleMode = StageScaleMode.NO_SCALE;
			st.align = StageAlign.TOP_LEFT;
		}
		var root:Dynamic = flash.Lib.current;
		var o:Overlay = null;
		try {
			o = new Overlay();
		} catch (e:Dynamic) {
			// the mod logs what fpv_style answers: this says why the overlay is missing
			root.fpv_error = "the overlay failed to start: " + Std.string(e);
			root.fpv_style = Osd.failed;
			return;
		}
		root.addChild(o);
		// each on its own, so one the player refuses can't take the others with it; what went
		// wrong is in fpv_diag, which fpv_props' answer carries to the mod's log
		var diag = "";
		var names = ["fpv_style", "fpv_grid", "fpv_osd", "fpv_menu", "fpv_video", "fpv_signal", "fpv_props", "fpv_notice"];
		var fns:Array<Dynamic> = [o.fpv_style, o.fpv_grid, o.fpv_osd, o.fpv_menu, o.fpv_video, o.fpv_signal, o.fpv_props, o.fpv_notice];
		for (i in 0...names.length) {
			try {
				Reflect.setField(root, names[i], fns[i]);
			} catch (e:Dynamic) {
				diag += names[i] + ": " + Std.string(e) + "; ";
			}
		}
		o.diag = diag;
		#if osd_preview
		// the Freestyler 5" at a 100 degree vertical field of view, the camera tilted up 25 degrees
		o.fpv_props(true, "1.1918,0.0648,3,0,0,1,0,0,0,-0.4226,0.9063,0,0.9063,0.4226,0,-0.0372,-0.0493,0.0795,-0.0282,0.0249,-0.0795,-0.0282,0.0249,0.0795,0.0390,-0.1192,-0.0795,0.0390,-0.1192");
		o.fpv_prop_rpm(0, 0, 0, 0);
		o.fpv_menu(true, "Drone\tFreestyler\nVideo\tAnalog\nOSD\tBetaflight", 1, "Help text here.");
		#end
	}
}
