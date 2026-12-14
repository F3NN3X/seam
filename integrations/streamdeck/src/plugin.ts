import streamDeck from "@elgato/streamdeck";
import { seam } from "./seam.js";
import {
	CycleStack,
	LineUp,
	NextZone,
	PauseSeam,
	PreviousZone,
	PinOnTop,
	QuickLayout,
	ReleasePinned,
	RotateWindows,
	Remap,
	Desk,
	FindPointer,
	FocusOnThisWindow,
	NightLight,
	SaveWindows,
	SnapBack,
	Spotlight,
	SwitchBack,
	TileScreen,
	Zones,
} from "./actions/simple.js";
import { ApplyLayout } from "./actions/apply-layout.js";
import { SwitchInput } from "./actions/input.js";
import { JumpToScreen } from "./actions/jump.js";
import { FocusWindow, MoveWindow } from "./actions/window.js";
import { SwitchWorkspace } from "./actions/workspace.js";

streamDeck.logger.setLevel("info");

streamDeck.actions.registerAction(new SwitchWorkspace());
streamDeck.actions.registerAction(new SnapBack());
streamDeck.actions.registerAction(new SwitchBack());
streamDeck.actions.registerAction(new SaveWindows());
streamDeck.actions.registerAction(new TileScreen());
streamDeck.actions.registerAction(new QuickLayout());
streamDeck.actions.registerAction(new ApplyLayout());
streamDeck.actions.registerAction(new PauseSeam());
streamDeck.actions.registerAction(new LineUp());
streamDeck.actions.registerAction(new Remap());
streamDeck.actions.registerAction(new Zones());
streamDeck.actions.registerAction(new NextZone());
streamDeck.actions.registerAction(new PreviousZone());
streamDeck.actions.registerAction(new MoveWindow());
streamDeck.actions.registerAction(new FocusWindow());
streamDeck.actions.registerAction(new CycleStack());
streamDeck.actions.registerAction(new RotateWindows());
streamDeck.actions.registerAction(new PinOnTop());
streamDeck.actions.registerAction(new ReleasePinned());
streamDeck.actions.registerAction(new FocusOnThisWindow());
streamDeck.actions.registerAction(new Spotlight());
streamDeck.actions.registerAction(new Desk());
streamDeck.actions.registerAction(new SwitchInput());
streamDeck.actions.registerAction(new NightLight());
streamDeck.actions.registerAction(new JumpToScreen());
streamDeck.actions.registerAction(new FindPointer());

// An error nobody caught must not take the plugin, and so every key, down with it.
process.on("uncaughtException", (error) => streamDeck.logger.error(`Uncaught: ${error.message}`));
process.on("unhandledRejection", (reason) => streamDeck.logger.error(`Unhandled: ${String(reason)}`));

seam.start();
await streamDeck.connect();
