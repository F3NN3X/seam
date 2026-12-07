import streamDeck, { action, type KeyAction, type SendToPluginEvent } from "@elgato/streamdeck";
import type { JsonValue } from "@elgato/utils";
import { seam, type SeamState } from "../seam.js";
import { screenLabels } from "./apply-layout.js";
import { SeamAction } from "./seam-action.js";

/** `screen` is a Line Up number. */
type Settings = { screen?: string };

/** The Line Up number a key is set to, or undefined while none is chosen. */
function screenNumber(settings: Settings): number | undefined {
	const number = Number(settings.screen);
	return Number.isInteger(number) && number > 0 ? number : undefined;
}

/**
 * Sends a screen to the other input of its pair, like the shortcut. The pair is set on Seam's
 * Monitor controls page. Seam says why when the screen has none, or isn't connected.
 */
@action({ UUID: "co.f3nn3x.seam.switch-input" })
export class SwitchInput extends SeamAction<Settings> {
	protected async render(): Promise<void> {}

	protected async press(_key: KeyAction<Settings>, settings: Settings, _state: SeamState): Promise<void> {
		const screen = screenNumber(settings);
		if (screen === undefined) {
			throw new Error("no screen chosen");
		}
		await seam.call("input.switch", { screen });
	}

	/** The property inspector asks for the screens, to pick one. */
	override async onSendToPlugin(ev: SendToPluginEvent<JsonValue, Settings>): Promise<void> {
		const payload = ev.payload as { event?: string } | null;
		if (payload?.event === "getScreens") {
			await streamDeck.ui.sendToPropertyInspector({
				event: "getScreens",
				screens: screenLabels(seam.state?.screens ?? []),
			});
		}
	}
}
