// The relay of Brasfoot Next's online mode (docs/online.md).
//
// A room is a Durable Object named after its code. The host's game is the truth: the relay
// only passes binary frames between the host and the players, tells the host who came and
// who left, and keeps the room's small settings (owner, co-hosts, bans, password). The
// careers never pass through storage.
//
// Frames:
// - from the host: 4 bytes of target (0 = every player, else a peer number), then the payload;
// - to the host: 4 bytes with the sender's peer number, then the payload;
// - between the relay and a peer: text frames with JSON control messages ({"t": ...}).

export interface Env {
  ROOMS: DurableObjectNamespace;
  LOBBY: DurableObjectNamespace;
}

const CODE_LETTERS = "ABCDEFGHJKMNPQRSTUVWXYZ23456789";
const MAX_PEERS = 24;
const LISTING_TTL_MS = 10 * 60 * 1000;
const REFRESH_MS = 4 * 60 * 1000;

function randomCode(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(6));
  return Array.from(bytes, (b) => CODE_LETTERS[b % CODE_LETTERS.length]).join("");
}

async function sha256(text: string): Promise<string> {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text));
  return Array.from(new Uint8Array(digest), (b) => b.toString(16).padStart(2, "0")).join("");
}

function json(value: unknown, status = 200): Response {
  return new Response(JSON.stringify(value), {
    status,
    headers: { "content-type": "application/json", "access-control-allow-origin": "*" },
  });
}

function clean(text: unknown, max: number): string {
  return String(text ?? "").replace(/[\u0000-\u001f]/g, "").slice(0, max);
}

const validCode = (code: string) => /^[A-Z0-9]{6}$/.test(code);

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    const url = new URL(request.url);
    if (request.method === "OPTIONS") {
      return new Response(null, {
        headers: {
          "access-control-allow-origin": "*",
          "access-control-allow-methods": "GET, POST",
          "access-control-allow-headers": "content-type",
        },
      });
    }
    const parts = url.pathname.split("/").filter(Boolean);
    if (parts[0] !== "rooms") return json({ error: "not found" }, 404);
    // GET /rooms: the public rooms
    if (parts.length === 1 && request.method === "GET") {
      return env.LOBBY.get(env.LOBBY.idFromName("lobby")).fetch("https://lobby/list");
    }
    // POST /rooms: a room for a host, under the code he asks for when it is his
    if (parts.length === 1 && request.method === "POST") {
      const body = (await request.json().catch(() => ({}))) as Record<string, unknown>;
      const key = clean(body.key, 64);
      if (key.length < 16) return json({ error: "key" }, 400);
      const wanted = clean(body.code, 6).toUpperCase();
      const candidates = validCode(wanted) ? [wanted] : [];
      for (let i = 0; i < 8; i++) candidates.push(randomCode());
      for (const code of candidates) {
        const room = env.ROOMS.get(env.ROOMS.idFromName(code));
        const answer = await room.fetch("https://room/claim", { method: "POST", body: JSON.stringify({ ...body, key, code }) });
        if (answer.ok) return json({ code });
      }
      return json({ error: "busy" }, 503);
    }
    // GET /rooms/CODE/ws: a connection to the room
    if (parts.length === 3 && parts[2] === "ws") {
      const code = parts[1].toUpperCase();
      if (!validCode(code)) return json({ error: "code" }, 400);
      if (request.headers.get("upgrade") !== "websocket") return json({ error: "websocket" }, 426);
      return env.ROOMS.get(env.ROOMS.idFromName(code)).fetch(request);
    }
    return json({ error: "not found" }, 404);
  },
};

interface Settings {
  code: string;
  owner: string;
  cohosts: string[];
  banned: string[];
  password: string; // sha-256 of the password, or ""
  listed: boolean;
  title: string;
  version: string;
  coaches: number;
  claimedAt: number;
}

interface Attachment {
  peer: number;
  key: string;
  name: string;
  host: boolean;
}

export class Room {
  private settings: Settings | null = null;

  constructor(private state: DurableObjectState, private env: Env) {}

  private async load(): Promise<Settings | null> {
    if (!this.settings) this.settings = (await this.state.storage.get<Settings>("settings")) ?? null;
    return this.settings;
  }

  private async save(settings: Settings) {
    this.settings = settings;
    await this.state.storage.put("settings", settings);
  }

  private sockets(): { ws: WebSocket; a: Attachment }[] {
    return this.state
      .getWebSockets()
      .map((ws) => ({ ws, a: ws.deserializeAttachment() as Attachment }))
      .filter((s) => s.a);
  }

  private host() {
    return this.sockets().find((s) => s.a.host);
  }

  async fetch(request: Request): Promise<Response> {
    const url = new URL(request.url);
    if (url.pathname === "/claim") return this.claim(request);
    return this.connect(request, url);
  }

  // A host asks for this room: it is his when nobody has it, or when he owns it and is not
  // in it already. A room nobody is in for a day is free again.
  private async claim(request: Request): Promise<Response> {
    const body = (await request.json()) as Record<string, unknown>;
    const key = String(body.key);
    const settings = await this.load();
    const empty = this.sockets().length === 0;
    const stale = settings !== null && empty && Date.now() - settings.claimedAt > 24 * 3600 * 1000;
    if (settings && settings.owner !== key && !stale) return json({ error: "taken" }, 409);
    if (settings && settings.owner === key && this.host()) return json({ error: "open" }, 409);
    const password = clean(body.password, 64);
    await this.save({
      code: String(body.code),
      owner: key,
      cohosts: settings && !stale ? settings.cohosts : [],
      banned: [],
      password: password ? await sha256(password) : "",
      listed: Boolean(body.listed),
      title: clean(body.title, 40),
      version: clean(body.version, 20),
      coaches: 0,
      claimedAt: Date.now(),
    });
    return json({ ok: true });
  }

  private async connect(request: Request, url: URL): Promise<Response> {
    const settings = await this.load();
    if (!settings) return json({ error: "no room" }, 404);
    const key = clean(url.searchParams.get("key"), 64);
    const name = clean(url.searchParams.get("name"), 24) || "?";
    const asHost = url.searchParams.get("host") === "1";
    if (key.length < 16) return json({ error: "key" }, 400);
    if (settings.banned.includes(key)) return json({ error: "banned" }, 403);
    const sockets = this.sockets();
    if (sockets.length >= MAX_PEERS) return json({ error: "full" }, 503);
    const host = sockets.find((s) => s.a.host);
    if (asHost) {
      const allowed = key === settings.owner || settings.cohosts.includes(key);
      if (!allowed) return json({ error: "not host" }, 403);
      if (host) return json({ error: "host present" }, 409);
    } else if (settings.password && key !== settings.owner && !settings.cohosts.includes(key)) {
      const given = clean(url.searchParams.get("password"), 64);
      if ((await sha256(given)) !== settings.password) return json({ error: "password" }, 401);
    }
    const next = ((await this.state.storage.get<number>("next")) ?? 0) + 1;
    await this.state.storage.put("next", next);
    const pair = new WebSocketPair();
    const [client, server] = Object.values(pair);
    this.state.acceptWebSocket(server);
    const me: Attachment = { peer: next, key, name, host: asHost };
    server.serializeAttachment(me);
    server.send(JSON.stringify({ t: "welcome", peer: next, host: asHost ? next : host?.a.peer ?? 0, code: settings.code }));
    if (asHost) {
      this.broadcast(JSON.stringify({ t: "host", peer: next }), server);
      // the players already in the room, for the new host
      for (const s of this.sockets()) {
        if (s.ws !== server) server.send(JSON.stringify({ t: "join", peer: s.a.peer, key: s.a.key, name: s.a.name }));
      }
    } else if (host) {
      host.ws.send(JSON.stringify({ t: "join", peer: next, key, name }));
    }
    await this.list();
    await this.state.storage.setAlarm(Date.now() + REFRESH_MS);
    return new Response(null, { status: 101, webSocket: client });
  }

  private broadcast(text: string, except?: WebSocket) {
    for (const s of this.sockets()) {
      if (s.ws !== except) {
        try {
          s.ws.send(text);
        } catch {}
      }
    }
  }

  async webSocketMessage(ws: WebSocket, message: string | ArrayBuffer) {
    const me = ws.deserializeAttachment() as Attachment;
    if (typeof message !== "string") {
      const bytes = new Uint8Array(message);
      if (me.host) {
        if (bytes.length < 4) return;
        const target = new DataView(message).getUint32(0);
        const payload = bytes.subarray(4);
        for (const s of this.sockets()) {
          if (s.ws === ws) continue;
          if (target === 0 || s.a.peer === target) {
            try {
              s.ws.send(payload);
            } catch {}
          }
        }
      } else {
        const host = this.host();
        if (!host) return;
        const framed = new Uint8Array(bytes.length + 4);
        new DataView(framed.buffer).setUint32(0, me.peer);
        framed.set(bytes, 4);
        host.ws.send(framed);
      }
      return;
    }
    let control: Record<string, unknown>;
    try {
      control = JSON.parse(message);
    } catch {
      return;
    }
    const settings = await this.load();
    if (!settings) return;
    if (control.t === "ping") {
      ws.send(JSON.stringify({ t: "pong" }));
      return;
    }
    if (control.t === "claim" && !me.host && !this.host()) {
      // a co-host takes the room over while the host is away
      if (me.key !== settings.owner && !settings.cohosts.includes(me.key)) return;
      me.host = true;
      ws.serializeAttachment(me);
      this.broadcast(JSON.stringify({ t: "host", peer: me.peer }));
      for (const s of this.sockets()) {
        if (s.ws !== ws) ws.send(JSON.stringify({ t: "join", peer: s.a.peer, key: s.a.key, name: s.a.name }));
      }
      await this.list();
      return;
    }
    if (!me.host) return;
    if (control.t === "meta") {
      settings.title = clean(control.title, 40) || settings.title;
      settings.listed = Boolean(control.listed);
      settings.coaches = Number(control.coaches) || 0;
      if (Array.isArray(control.cohosts)) settings.cohosts = control.cohosts.map((k) => clean(k, 64)).slice(0, 16);
      await this.save(settings);
      await this.list();
    } else if (control.t === "kick") {
      const peer = Number(control.peer);
      const target = this.sockets().find((s) => s.a.peer === peer);
      if (!target || target.ws === ws) return;
      if (control.ban && !settings.banned.includes(target.a.key)) {
        settings.banned.push(target.a.key);
        await this.save(settings);
      }
      target.ws.send(JSON.stringify({ t: "kicked", ban: Boolean(control.ban) }));
      target.ws.close(4000, "kicked");
    }
  }

  async webSocketClose(ws: WebSocket) {
    await this.gone(ws);
  }

  async webSocketError(ws: WebSocket) {
    await this.gone(ws);
  }

  private async gone(ws: WebSocket) {
    const me = ws.deserializeAttachment() as Attachment;
    if (!me) return;
    if (me.host) {
      this.broadcast(JSON.stringify({ t: "host", peer: 0 }), ws);
    } else {
      const host = this.host();
      if (host && host.ws !== ws) host.ws.send(JSON.stringify({ t: "leave", peer: me.peer }));
    }
    await this.list(ws);
  }

  async alarm() {
    if (this.sockets().length > 0) {
      await this.list();
      await this.state.storage.setAlarm(Date.now() + REFRESH_MS);
    } else {
      await this.list();
    }
  }

  // The room's entry in the public list, or its removal.
  private async list(closing?: WebSocket) {
    const settings = await this.load();
    if (!settings) return;
    const sockets = this.sockets().filter((s) => s.ws !== closing);
    const host = sockets.find((s) => s.a.host);
    const lobby = this.env.LOBBY.get(this.env.LOBBY.idFromName("lobby"));
    const entry = settings.listed && host
      ? {
          code: settings.code,
          title: settings.title,
          host: host.a.name,
          players: sockets.length,
          coaches: settings.coaches,
          password: settings.password !== "",
          version: settings.version,
        }
      : null;
    await lobby.fetch("https://lobby/put", { method: "POST", body: JSON.stringify({ code: settings.code, entry }) });
  }
}

interface Listing {
  code: string;
  title: string;
  host: string;
  players: number;
  coaches: number;
  password: boolean;
  version: string;
  at: number;
}

export class Lobby {
  constructor(private state: DurableObjectState, private env: Env) {}

  async fetch(request: Request): Promise<Response> {
    const url = new URL(request.url);
    const rooms = (await this.state.storage.get<Record<string, Listing>>("rooms")) ?? {};
    const now = Date.now();
    for (const [code, r] of Object.entries(rooms)) if (now - r.at > LISTING_TTL_MS) delete rooms[code];
    if (url.pathname === "/put") {
      const { code, entry } = (await request.json()) as { code: string; entry: Omit<Listing, "at"> | null };
      if (entry) rooms[code] = { ...entry, at: now };
      else delete rooms[code];
      await this.state.storage.put("rooms", rooms);
      return json({ ok: true });
    }
    const list = Object.values(rooms)
      .sort((a, b) => b.at - a.at)
      .slice(0, 100)
      .map(({ at, ...r }) => r);
    return json({ rooms: list });
  }
}
