import streamDeck, { action, type KeyAction, type SendToPluginEvent } from "@elgato/streamdeck";
import type { JsonValue } from "@elgato/utils";
import { seam, type SeamState } from "../seam.js";
import { screenLabels } from "./apply-layout.js";
import { SeamAction } from "./seam-action.js";

/** `screen` is a Line Up number, or empty for the preview. */
type Settings = { screen?: string };

/** The Line Up number a key is set to, or undefined for the preview. */
function screenNumber(settings: Settings): number | undefined {
	const number = Number(settings.screen);
	return Number.isInteger(number) && number > 0 ? number : undefined;
}

/**
 * Opens Jump's preview of every screen, like the shortcut, or puts the pointer in the
 * middle of one screen straight away. Either way it gets a pointer out of a game that holds it.
 */
@action({ UUID: "co.f3nn3x.seam.jump" })
export class JumpToScreen extends SeamAction<Settings> {
	protected async render(): Promise<void> {}

	protected async press(_key: KeyAction<Settings>, settings: Settings, _state: SeamState): Promise<void> {
		const screen = screenNumber(settings);
		await seam.call("pointer.jump", screen === undefined ? {} : { screen });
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
