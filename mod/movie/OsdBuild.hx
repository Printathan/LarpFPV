import haxe.macro.Context;
import haxe.macro.Expr;

/** Gives the movie's root (Haxe's boot clip) the fields the mod calls. Haxe's root class is sealed. */
class OsdBuild {
	public static macro function rootFields():Array<Field> {
		var fields = Context.getBuildFields();
		for (name in ["fpv_osd", "fpv_props", "fpv_grid", "fpv_menu", "fpv_style", "fpv_video", "fpv_signal", "fpv_notice"])
			fields.push({name: name, access: [APublic], kind: FVar(macro :Dynamic), pos: Context.currentPos()});
		return fields;
	}
}
