import { action, type KeyAction } from "@elgato/streamdeck";
import type { JsonObject } from "@elgato/utils";
import { seam, type SeamState } from "../seam.js";
import { SeamAction, TitledAction } from "./seam-action.js";

/** Actions that carry no settings and have nothing of their own to draw. */
abstract class Plain extends SeamAction {
	protected async render(): Promise<void> {}
}

@action({ UUID: "co.f3nn3x.seam.lineup" })
export class LineUp extends Plain {
	protected async press(): Promise<void> {
		await seam.call("lineup.start");
	}
}

@action({ UUID: "co.f3nn3x.seam.zone-next" })
export class NextZone extends Plain {
	protected async press(): Promise<void> {
		await seam.call("zone.move", { dir: "next" });
	}
}

@action({ UUID: "co.f3nn3x.seam.zone-prev" })
export class PreviousZone extends Plain {
	protected async press(): Promise<void> {
		await seam.call("zone.move", { dir: "prev" });
	}
}

/** Puts the next window of the focused window's stack on top. */
@action({ UUID: "co.f3nn3x.seam.stack-cycle" })
export class CycleStack extends Plain {
	protected async press(): Promise<void> {
		await seam.call("window.stack_cycle", { dir: "next" });
	}
}

/** Moves every snapped window on the screen under the pointer to the next zone. */
@action({ UUID: "co.f3nn3x.seam.rotate" })
export class RotateWindows extends Plain {
	protected async press(): Promise<void> {
		await seam.call("screen.rotate");
	}
}

/** Pins the focused window on top, or unpins it. State doesn't say which window is pinned, so the key has one look. */
@action({ UUID: "co.f3nn3x.seam.pin-top" })
export class PinOnTop extends Plain {
	protected async press(): Promise<void> {
		await seam.call("window.pin", { kind: "top" });
	}
}

/** Switches to the workspace in use again, so windows that were moved or minimized go back. */
@action({ UUID: "co.f3nn3x.seam.snap-back" })
export class SnapBack extends Plain {
	protected async press(): Promise<void> {
		await seam.call("workspace.snap_back");
	}
}

/** Switches to the workspace that was in use before this one. Pressing it again goes back. */
@action({ UUID: "co.f3nn3x.seam.switch-back" })
export class SwitchBack extends Plain {
	protected async press(): Promise<void> {
		await seam.call("workspace.switch_back");
	}
}

/** Saves the windows into the workspace in use, the way "Update from screen" does, or into a new one. */
@action({ UUID: "co.f3nn3x.seam.quick-save" })
export class SaveWindows extends Plain {
	protected async press(): Promise<void> {
		await seam.call("workspace.quick_save");
	}
}

/** Puts the loose windows on the screen under the pointer into its zones. */
@action({ UUID: "co.f3nn3x.seam.tile-screen" })
export class TileScreen extends Plain {
	protected async press(): Promise<void> {
		await seam.call("screen.tile");
	}
}

/** Shows the locator where the pointer is, like the shortcut does. */
@action({ UUID: "co.f3nn3x.seam.locate" })
export class FindPointer extends Plain {
	protected async press(): Promise<void> {
		await seam.call("pointer.locate");
	}
}

/** Opens the overlay for picking the layout of the screen under the pointer. */
@action({ UUID: "co.f3nn3x.seam.quick-layout" })
export class QuickLayout extends Plain {
	protected async press(): Promise<void> {
		await seam.call("zones.quick");
	}
}

@action({ UUID: "co.f3nn3x.seam.release" })
export class ReleasePinned extends Plain {
	protected async press(): Promise<void> {
		await seam.call("wm.release");
	}
}

/** Lit while the pointer remap is running. With no lined-up borders it counts as not running. */
@action({ UUID: "co.f3nn3x.seam.remap" })
export class Remap extends SeamAction {
	protected async render(key: KeyAction<JsonObject>, _settings: JsonObject, state: SeamState): Promise<void> {
		await key.setState(state.remap === "on" ? 1 : 0);
	}

	protected async press(_key: KeyAction<JsonObject>, _settings: JsonObject, state: SeamState): Promise<void> {
		await seam.call("remap.set", { on: state.remap !== "on" });
	}
}

@action({ UUID: "co.f3nn3x.seam.zones" })
export class Zones extends SeamAction {
	protected async render(key: KeyAction<JsonObject>, _settings: JsonObject, state: SeamState): Promise<void> {
		await key.setState(state.zones === "on" ? 1 : 0);
	}

	protected async press(_key: KeyAction<JsonObject>, _settings: JsonObject, state: SeamState): Promise<void> {
		await seam.call("zones.set", { on: state.zones !== "on" });
	}
}

/** Minimizes the other windows on the focused window's screen. Pressing it again brings them back. */
@action({ UUID: "co.f3nn3x.seam.focus-only" })
export class FocusOnThisWindow extends Plain {
	protected async press(): Promise<void> {
		await seam.call("window.focus_only");
	}
}

/** Lit while Spotlight dims everything but the focused window. */
@action({ UUID: "co.f3nn3x.seam.spotlight" })
export class Spotlight extends SeamAction {
	protected async render(key: KeyAction<JsonObject>, _settings: JsonObject, state: SeamState): Promise<void> {
		await key.setState(state.spotlight ? 1 : 0);
	}

	protected async press(_key: KeyAction<JsonObject>, _settings: JsonObject, state: SeamState): Promise<void> {
		await seam.call("window.spotlight", { on: !state.spotlight });
	}
}

/** Lit while Seam is paused. While a full-screen app has Seam standing by, the title says so. */
@action({ UUID: "co.f3nn3x.seam.pause-seam" })
export class PauseSeam extends TitledAction {
	constructor() {
		super(["Pause Seam", "Paused"]);
	}

	protected async render(key: KeyAction<JsonObject>, _settings: JsonObject, state: SeamState): Promise<void> {
		await key.setState(state.paused ? 1 : 0);
		await this.titleKey(key, state.stepped_aside ? "Full screen" : undefined);
	}

	protected async press(_key: KeyAction<JsonObject>, _settings: JsonObject, state: SeamState): Promise<void> {
		await seam.call("seam.pause", { on: !state.paused });
	}
}

/** Turns Windows' Night light on or off, like the shortcut. Seam's state doesn't say which way it is, so the key has one look. */
@action({ UUID: "co.f3nn3x.seam.night-light" })
export class NightLight extends Plain {
	protected async press(): Promise<void> {
		await seam.call("night.toggle");
	}
}

/** Shows the active desk's name. Pressing it opens the Displays page. */
@action({ UUID: "co.f3nn3x.seam.desk" })
export class Desk extends SeamAction {
	protected async render(key: KeyAction<JsonObject>, _settings: JsonObject, state: SeamState): Promise<void> {
		await key.setTitle(state.desk.name || undefined);
	}

	protected async press(): Promise<void> {
		await seam.call("panel.open", { page: "displays" });
	}
}
