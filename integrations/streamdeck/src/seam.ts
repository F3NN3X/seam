import streamDeck from "@elgato/streamdeck";
import net from "node:net";
import os from "node:os";

/** What Seam reports about itself, trimmed to what the keys use. */
export type SeamState = {
	remap: "on" | "paused" | "off_no_borders";
	zones: "on" | "off";
	/** Spotlight is dimming everything but the focused window. */
	spotlight?: boolean;
	/** Seam is paused with `seam.pause`. */
	paused?: boolean;
	/** A game or other full-screen app is in front, so Seam waits. */
	stepped_aside?: boolean;
	desk: { sig: string; name: string };
	/** Line Up numbers run from 1. `layout` is the id of the layout the screen has. `name` is the
	 * monitor's own name, and `rect` where it sits on the desktop, in pixels. */
	screens?: {
		number: number;
		layout: string | null;
		name?: string;
		primary?: boolean;
		rect?: { x: number; y: number; w: number; h: number };
		/** The workspace in use on this screen: its own, else the desk-wide one. */
		workspace?: WorkspaceRef | null;
	}[];
	/** The workspace the tray and the API mean when no screen is named. */
	workspace: WorkspaceRef | null;
};

/** `drifted`: a window of it was moved or minimized since, so Snap back has work to do. */
export type WorkspaceRef = { id: string; name: string; drifted?: boolean };

export type Workspace = { id: string; name: string; active: boolean };

/** What `zones.layouts` answers: what a screen can be given, and the id of what it has. */
export type ScreenLayouts = {
	number: number;
	current: string | null;
	layouts: { id: string; name: string; kind: "template" | "custom" | "none" }[];
};

/** `offline` is no pipe, `blocked` is Seam answering that other apps are switched off. */
export type Status = "online" | "offline" | "blocked";

/** Seam's error codes (api.md), plus one of ours for a call that never left. */
export const NOT_FOUND = 1;
export const REFUSED = 3;
export const DISABLED = 5;
export const OFFLINE = -1;

export class SeamError extends Error {
	constructor(
		readonly code: number,
		message: string,
	) {
		super(message);
	}
}

const MIN_DELAY = 1_000;
const MAX_DELAY = 30_000;
/** How long a key press is good for: Seam drops one it hasn't started by then. */
const START_WITHIN = 10_000;
/** Seam answers within 60 s of starting on a request, so this only ends one it never answers. */
const CALL_TIMEOUT = 75_000;
const TOPICS = ["state", "workspace", "desk"];

type Pending = { resolve: (value: never) => void; reject: (error: SeamError) => void; timer: NodeJS.Timeout };

/** `\\.\pipe\seam-<username>`, derived the way the tray derives it. */
export function pipeName(): string {
	const user = process.env.USERNAME ?? os.userInfo().username;
	return `\\\\.\\pipe\\seam-${user.toLowerCase()}`;
}

/**
 * The one connection every key shares. It reconnects on its own, keeps the last
 * State it was given, and tells listeners whenever the status or the State changes.
 */
class SeamConnection {
	status: Status = "offline";
	state: SeamState | undefined;

	#socket: net.Socket | undefined;
	#buffer = "";
	#nextId = 1;
	#pending = new Map<number, Pending>();
	#delay = MIN_DELAY;
	#refused = false;
	#listeners = new Set<() => void>();

	start(): void {
		this.#connect();
	}

	/** Runs `listener` after every change of status or State. */
	onChange(listener: () => void): void {
		this.#listeners.add(listener);
	}

	/** Asks Seam to do something, and never later than a key press should. */
	call<T = unknown>(method: string, params: object = {}): Promise<T> {
		return this.#ask<T>(method, params, Date.now() + START_WITHIN);
	}

	workspaces(): Promise<Workspace[]> {
		return this.#ask<Workspace[]>("workspaces.list");
	}

	/** A screen's layouts, by Line Up number or the screen under the pointer. */
	layouts(number?: number): Promise<ScreenLayouts> {
		return this.#ask<ScreenLayouts>("zones.layouts", number === undefined ? {} : { number });
	}

	async #ask<T>(method: string, params: object = {}, expires?: number): Promise<T> {
		if (this.status !== "online") {
			throw new SeamError(OFFLINE, "Seam isn't running");
		}
		return this.#send<T>(method, params, expires);
	}

	#changed(): void {
		for (const listener of this.#listeners) {
			listener();
		}
	}

	#connect(): void {
		const socket = net.connect(pipeName());
		socket.setEncoding("utf8");
		socket.once("connect", () => {
			this.#socket = socket;
			this.#buffer = "";
			void this.#handshake(socket);
		});
		socket.on("data", (chunk: string) => this.#receive(chunk));
		socket.on("error", (error) => streamDeck.logger.debug(`Seam pipe: ${error.message}`));
		socket.once("close", () => this.#lost(socket));
	}

	async #handshake(socket: net.Socket): Promise<void> {
		try {
			await this.#send("hello", { client: "streamdeck", version: streamDeck.info.plugin.version });
			await this.#send("events.subscribe", { topics: TOPICS });
			this.state = await this.#send<SeamState>("state.get");
			this.#delay = MIN_DELAY;
			this.status = "online";
			streamDeck.logger.info("Connected to Seam");
			this.#changed();
		} catch (error) {
			this.#refused = error instanceof SeamError && error.code === DISABLED;
			streamDeck.logger.warn(`Seam refused the connection: ${(error as Error).message}`);
			socket.destroy();
		}
	}

	#lost(socket: net.Socket): void {
		if (socket === this.#socket) {
			this.#socket = undefined;
		}
		for (const [id, call] of this.#pending) {
			clearTimeout(call.timer);
			call.reject(new SeamError(OFFLINE, "Seam isn't running"));
			this.#pending.delete(id);
		}
		const next: Status = this.#refused ? "blocked" : "offline";
		this.#refused = false;
		const changed = this.status !== next || this.state !== undefined;
		this.status = next;
		this.state = undefined;
		if (changed) {
			this.#changed();
		}
		const delay = this.#delay;
		this.#delay = Math.min(delay * 2, MAX_DELAY);
		setTimeout(() => this.#connect(), delay);
	}

	#send<T>(method: string, params: object = {}, expires?: number): Promise<T> {
		const socket = this.#socket;
		if (!socket) {
			return Promise.reject(new SeamError(OFFLINE, "Seam isn't running"));
		}
		const id = this.#nextId++;
		return new Promise<T>((resolve, reject) => {
			const timer = setTimeout(() => {
				this.#pending.delete(id);
				reject(new SeamError(OFFLINE, "Seam didn't answer in time"));
			}, CALL_TIMEOUT);
			this.#pending.set(id, { resolve: resolve as (value: never) => void, reject, timer });
			socket.write(`${JSON.stringify({ jsonrpc: "2.0", id, method, params, expires })}\n`);
		});
	}

	#receive(chunk: string): void {
		this.#buffer += chunk;
		let end: number;
		while ((end = this.#buffer.indexOf("\n")) >= 0) {
			const line = this.#buffer.slice(0, end).trim();
			this.#buffer = this.#buffer.slice(end + 1);
			if (line) {
				this.#handle(line);
			}
		}
	}

	#handle(line: string): void {
		let message: {
			id?: number;
			result?: never;
			error?: { code: number; message: string };
			method?: string;
			params?: { type: string; data: unknown };
		};
		try {
			message = JSON.parse(line);
		} catch {
			streamDeck.logger.warn("Seam sent a line that isn't JSON");
			return;
		}
		if (message.method === "event" && message.params) {
			this.#event(message.params.type, message.params.data);
			return;
		}
		const call = message.id === undefined ? undefined : this.#pending.get(message.id);
		if (!call || message.id === undefined) {
			return;
		}
		this.#pending.delete(message.id);
		clearTimeout(call.timer);
		if (message.error) {
			call.reject(new SeamError(message.error.code, message.error.message));
		} else {
			call.resolve(message.result as never);
		}
	}

	#event(type: string, data: unknown): void {
		if (this.status !== "online") {
			return;
		}
		if (type === "state.changed") {
			this.state = data as SeamState;
			this.#changed();
		} else if (type === "desk.changed" || type === "workspace.switched") {
			// The State follows, but asking costs nothing and keeps the keys honest.
			this.#send<SeamState>("state.get")
				.then((state) => {
					this.state = state;
					this.#changed();
				})
				.catch((error: Error) => streamDeck.logger.warn(`state.get failed: ${error.message}`));
		}
	}
}

export const seam = new SeamConnection();
