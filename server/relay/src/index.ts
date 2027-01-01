// NeoFoot Multiplayer v2 Server (Cloudflare Workers + SQLite Durable Objects):
// 1. Private rooms relay (up to 20 human coaches / 48 peers, South America edge hint "sam").
// 2. Official Weekly League Hub (OfficialHub DO + optional D1/R2):
//    - Rotates featured big league every Monday 00:00 BRT
//    - Auto-spawns Daily League (6 rounds/day, 7-day season) & Lightning (3 min/round) rooms
//    - Lightweight Official Accounts (email/password PBKDF2 + Discord OAuth2)
//    - Enforces max 4 concurrent official rooms per account
//    - Expectation-weighted global leaderboard, trophy cabinet, and Discord webhook announcements

import { createOfficialRoomState, handleOfficialEvent, type KernelSummary, type OutFrame, type StandingRow } from "./official-wasm";

export interface Env {
  ROOMS: DurableObjectNamespace;
  LOBBY: DurableObjectNamespace;
  OFFICIAL: DurableObjectNamespace;
  DB?: D1Database;
  SAVES?: R2Bucket;
  DISCORD_CLIENT_ID?: string;
  DISCORD_CLIENT_SECRET?: string;
  DISCORD_REDIRECT_URI?: string;
  DISCORD_BOT_TOKEN?: string;
  DISCORD_GUILD_ID?: string;
  DISCORD_WEBHOOK_URL?: string;
  WEB_PLAY_URL?: string;
}

const CODE_LETTERS = "ABCDEFGHJKMNPQRSTUVWXYZ23456789";
const MAX_PEERS = 48; // 20 human coaches + spectators
const MAX_OFFICIAL_ROOMS_PER_ACCOUNT = 4;
const LISTING_TTL_MS = 10 * 60 * 1000;
const REFRESH_MS = 4 * 60 * 1000;

interface WeeklyLeagueSpec {
  slug: string;
  name: string;
  country: number;
  division: number;
}

// `country` is the game's country id (`COUNTRY_FIFA` in crates/datapack/src/codes.rs)
const WEEKLY_LEAGUES: WeeklyLeagueSpec[] = [
  { slug: "BRA", name: "Brasileirão Série A", country: 29, division: 1 },
  { slug: "ENG", name: "Premier League", country: 97, division: 1 },
  { slug: "ESP", name: "La Liga", country: 65, division: 1 },
  { slug: "ITA", name: "Serie A Italiana", country: 104, division: 1 },
  { slug: "GER", name: "Bundesliga", country: 3, division: 1 },
  { slug: "ARG", name: "Liga Profesional Argentina", country: 11, division: 1 },
  { slug: "POR", name: "Liga Portugal", country: 154, division: 1 },
  { slug: "FRA", name: "Ligue 1", country: 72, division: 1 },
];

function currentWeeklyLeague(nowMs = Date.now()) {
  const weekMs = 7 * 86400 * 1000;
  // Anchor Monday 03:00 UTC (00:00 BRT)
  const offset = 4 * 86400 * 1000 + 3 * 3600 * 1000;
  const weekIndex = Math.floor((nowMs - offset) / weekMs);
  const spec = WEEKLY_LEAGUES[((weekIndex % WEEKLY_LEAGUES.length) + WEEKLY_LEAGUES.length) % WEEKLY_LEAGUES.length];
  // ISO week, taken from the week's Thursday: the id only changes on Mondays, never at New Year
  const thursday = weekIndex * weekMs + offset + 3 * 86400 * 1000;
  const year = new Date(thursday).getUTCFullYear();
  const weekNum = Math.floor((thursday - Date.UTC(year, 0, 1)) / weekMs) + 1;
  const week_id = `${year}-W${String(weekNum).padStart(2, "0")}-${spec.slug}`;
  const ends_at_unix = Math.floor(((weekIndex + 1) * weekMs + offset) / 1000);
  return { week_id, ...spec, ends_at_unix };
}

/** What the kernel needs to fit the league's rounds in its week. */
function weekClock(settings: Settings) {
  return { now: Math.floor(Date.now() / 1000), end: settings.ends_at_unix ?? currentWeeklyLeague().ends_at_unix };
}

function randomCode(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(6));
  return Array.from(bytes, (b) => CODE_LETTERS[b % CODE_LETTERS.length]).join("");
}

function randomHex(byteLen: number): string {
  const bytes = crypto.getRandomValues(new Uint8Array(byteLen));
  return Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
}

async function sha256(text: string): Promise<string> {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text));
  return Array.from(new Uint8Array(digest), (b) => b.toString(16).padStart(2, "0")).join("");
}

async function hashPassword(password: string, salt: string): Promise<string> {
  const key = await crypto.subtle.importKey("raw", new TextEncoder().encode(password), "PBKDF2", false, ["deriveBits"]);
  const bits = await crypto.subtle.deriveBits(
    { name: "PBKDF2", salt: new TextEncoder().encode(salt), iterations: 60_000, hash: "SHA-256" },
    key,
    256,
  );
  return `${salt}:${Array.from(new Uint8Array(bits), (b) => b.toString(16).padStart(2, "0")).join("")}`;
}

async function verifyPassword(password: string, stored: string): Promise<boolean> {
  const [salt] = stored.split(":");
  if (!salt) return false;
  return (await hashPassword(password, salt)) === stored;
}

function json(value: unknown, status = 200): Response {
  return new Response(JSON.stringify(value), {
    status,
    headers: {
      "content-type": "application/json",
      "access-control-allow-origin": "*",
    },
  });
}

function clean(text: unknown, max: number): string {
  return String(text ?? "").replace(/[\u0000-\u001f]/g, "").slice(0, max);
}

const validCode = (code: string) => /^[A-Z0-9]{6}$/.test(code);

function roomStub(env: Env, code: string) {
  return env.ROOMS.get(env.ROOMS.idFromName(code), { locationHint: "sam" });
}

function officialStub(env: Env) {
  return env.OFFICIAL.get(env.OFFICIAL.idFromName("official-hub"), { locationHint: "sam" });
}

async function postDiscordWebhook(env: Env, title: string, description: string, color = 0xf5c542) {
  if (!env.DISCORD_WEBHOOK_URL) return;
  try {
    await fetch(env.DISCORD_WEBHOOK_URL, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({
        embeds: [{ title, description, color, timestamp: new Date().toISOString() }],
      }),
    });
  } catch {
    // Non-fatal webhook failure
  }
}

const NEOFOOT_DISCORD_INVITE = "https://discord.gg/Hf6BXCdGzK";
const DEFAULT_GUILD_ID = "1579016574839562360";

function escapeHtml(s: string): string {
  return s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c] || c);
}

function htmlPage(title: string, body: string, ok: boolean, playUrl: string, extraButton?: { label: string; href: string }): Response {
  const accent = ok ? "#4cc38a" : "#e5484d";
  const html = `<!doctype html>
<html lang="pt-BR">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<title>${escapeHtml(title)} | NeoFoot</title>
<style>
  body { margin: 0; min-height: 100vh; display: grid; place-items: center; background: #0b111c; color: #eef3fb; font-family: system-ui, -apple-system, sans-serif; padding: 24px; }
  .card { max-width: 460px; width: 100%; background: #141d2e; border: 1px solid #263552; border-radius: 14px; padding: 28px; box-shadow: 0 20px 50px rgba(0,0,0,0.45); }
  .badge { display: inline-block; padding: 4px 10px; border-radius: 999px; font-size: 12px; font-weight: 700; background: ${accent}22; color: ${accent}; margin-bottom: 12px; }
  h1 { margin: 0 0 10px; font-size: 22px; }
  p { margin: 0 0 20px; color: #9eb0cc; line-height: 1.5; font-size: 14px; }
  .actions { display: flex; gap: 10px; flex-wrap: wrap; }
  a.btn { display: inline-block; padding: 10px 16px; border-radius: 8px; text-decoration: none; font-weight: 700; font-size: 14px; }
  a.primary { background: #f5c542; color: #0b111c; }
  a.secondary { background: #1e2c45; color: #eef3fb; border: 1px solid #304569; }
</style>
</head>
<body>
  <div class="card">
    <div class="badge">${ok ? "NeoFoot Multiplayer" : "Atenção"}</div>
    <h1>${escapeHtml(title)}</h1>
    <p>${escapeHtml(body)}</p>
    <div class="actions">
      <a class="btn primary" href="${escapeHtml(playUrl)}">Voltar ao NeoFoot</a>
      ${extraButton ? `<a class="btn secondary" href="${escapeHtml(extraButton.href)}" target="_blank" rel="noopener">${escapeHtml(extraButton.label)}</a>` : ""}
    </div>
  </div>
</body>
</html>`;
  return new Response(html, { status: ok ? 200 : 400, headers: { "content-type": "text/html; charset=utf-8" } });
}

async function handleDiscordCallback(url: URL, env: Env): Promise<Response> {
  const playUrl = env.WEB_PLAY_URL || "https://play.neofoot.app";
  if (!env.DISCORD_CLIENT_ID || !env.DISCORD_CLIENT_SECRET || !env.DISCORD_REDIRECT_URI) {
    return htmlPage("Discord OAuth não configurado", "Faltam credenciais do Discord OAuth neste ambiente.", false, playUrl);
  }
  const code = url.searchParams.get("code")?.trim() || "";
  const state = clean(url.searchParams.get("state"), 64);
  if (!code || state.length < 8) {
    return htmlPage("Login cancelado", "Não recebemos a autorização do Discord. Tente clicar em Entrar com Discord novamente no jogo.", false, playUrl);
  }

  // 1. Exchange authorization code for access_token
  const tokenRes = await fetch("https://discord.com/api/v10/oauth2/token", {
    method: "POST",
    headers: { "content-type": "application/x-www-form-urlencoded" },
    body: new URLSearchParams({
      client_id: env.DISCORD_CLIENT_ID,
      client_secret: env.DISCORD_CLIENT_SECRET,
      grant_type: "authorization_code",
      code,
      redirect_uri: env.DISCORD_REDIRECT_URI,
    }).toString(),
  });
  if (!tokenRes.ok) {
    return htmlPage("Erro ao autenticar", "Não foi possível validar o código com o Discord. Tente novamente pelo jogo.", false, playUrl);
  }
  const tokenData = (await tokenRes.json()) as { access_token?: string };
  if (!tokenData.access_token) {
    return htmlPage("Erro ao autenticar", "Token de acesso ausente na resposta do Discord.", false, playUrl);
  }

  // 2. Fetch Discord user identity + avatar
  const meRes = await fetch("https://discord.com/api/v10/users/@me", {
    headers: { authorization: `Bearer ${tokenData.access_token}` },
  });
  if (!meRes.ok) {
    return htmlPage("Erro ao ler perfil", "Não conseguimos consultar seu usuário no Discord.", false, playUrl);
  }
  const user = (await meRes.json()) as { id?: string; username?: string; global_name?: string | null; avatar?: string | null };
  if (!user.id) {
    return htmlPage("Erro ao ler perfil", "Usuário do Discord inválido.", false, playUrl);
  }
  const handle = clean(user.global_name || user.username || "Técnico", 24) || "Técnico";
  const avatar_url = user.avatar
    ? `https://cdn.discordapp.com/avatars/${user.id}/${user.avatar}.png?size=128`
    : `https://cdn.discordapp.com/embed/avatars/${Number((BigInt(user.id) >> 22n) % 6n)}.png`;

  // 3. Automatically add the user to the official NeoFoot Discord server (or verify membership)
  const guildId = env.DISCORD_GUILD_ID || DEFAULT_GUILD_ID;
  let inGuild = false;
  let joinedNow = false;
  if (env.DISCORD_BOT_TOKEN) {
    const joinRes = await fetch(`https://discord.com/api/v10/guilds/${guildId}/members/${user.id}`, {
      method: "PUT",
      headers: {
        authorization: `Bot ${env.DISCORD_BOT_TOKEN}`,
        "content-type": "application/json",
      },
      body: JSON.stringify({ access_token: tokenData.access_token }),
    });
    if (joinRes.status === 201) {
      inGuild = true;
      joinedNow = true;
    } else if (joinRes.status === 204) {
      inGuild = true;
    } else {
      // Fallback check if user is already in the guild
      const checkRes = await fetch(`https://discord.com/api/v10/guilds/${guildId}/members/${user.id}`, {
        headers: { authorization: `Bot ${env.DISCORD_BOT_TOKEN}` },
      });
      if (checkRes.ok) inGuild = true;
    }
  }

  if (!inGuild) {
    return htmlPage(
      "Entre no servidor do Discord do NeoFoot",
      "Para jogar nas Salas Oficiais é obrigatório fazer parte do servidor oficial do NeoFoot no Discord. Entre pelo botão abaixo e depois clique em Entrar com Discord novamente no jogo.",
      false,
      playUrl,
      { label: "Entrar no Discord do NeoFoot", href: NEOFOOT_DISCORD_INVITE },
    );
  }

  // 4. Complete session in OfficialHub so the game picks up the login automatically via poll
  await officialStub(env).fetch("https://official/auth/discord/complete", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ state, discord_id: user.id, handle, avatar_url }),
  });

  const msg = joinedNow
    ? `Bem-vindo, ${handle}! Você entrou automaticamente no servidor oficial do NeoFoot no Discord e sua conta já foi conectada no jogo. Pode fechar esta aba.`
    : `Tudo certo, ${handle}! Sua conta do Discord já foi conectada no jogo. Pode fechar esta aba e voltar para o NeoFoot.`;

  return htmlPage("Conta conectada com sucesso!", msg, true, playUrl, {
    label: "Abrir Discord do NeoFoot",
    href: NEOFOOT_DISCORD_INVITE,
  });
}

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    const url = new URL(request.url);
    if (request.method === "OPTIONS") {
      return new Response(null, {
        headers: {
          "access-control-allow-origin": "*",
          "access-control-allow-methods": "GET, POST, OPTIONS",
          "access-control-allow-headers": "content-type, authorization",
        },
      });
    }
    const parts = url.pathname.split("/").filter(Boolean);

    // Official Accounts Auth (/auth/*) - Discord only with automatic server join (`identify guilds.join`)
    if (parts[0] === "auth") {
      if (parts[1] === "email" && request.method === "POST") {
        return json({ error: "O acesso às Salas Oficiais é exclusivo via Discord." }, 410);
      }
      if (parts[1] === "discord" && parts.length === 2 && request.method === "GET") {
        if (!env.DISCORD_CLIENT_ID || !env.DISCORD_CLIENT_SECRET || !env.DISCORD_REDIRECT_URI) {
          return htmlPage(
            "Discord OAuth pendente",
            "O login com Discord ainda está aguardando a configuração do Client Secret no servidor.",
            false,
            env.WEB_PLAY_URL || "https://play.neofoot.app",
          );
        }
        const state = clean(url.searchParams.get("key") || url.searchParams.get("state"), 64);
        if (state.length < 8) {
          return json({ error: "Chave de sessão inválida." }, 400);
        }
        const redirect = new URL("https://discord.com/api/oauth2/authorize");
        redirect.searchParams.set("client_id", env.DISCORD_CLIENT_ID);
        redirect.searchParams.set("redirect_uri", env.DISCORD_REDIRECT_URI);
        redirect.searchParams.set("response_type", "code");
        redirect.searchParams.set("scope", "identify guilds.join");
        redirect.searchParams.set("state", state);
        return Response.redirect(redirect.toString(), 302);
      }
      if (parts[1] === "discord" && parts[2] === "callback" && request.method === "GET") {
        return handleDiscordCallback(url, env);
      }
      if (parts[1] === "discord" && parts[2] === "poll" && request.method === "GET") {
        return officialStub(env).fetch(request);
      }
      return json({ error: "not found" }, 404);
    }

    // Official Weekly League Hub (/official/*)
    if (parts[0] === "official") {
      // only what the game and the bot use: the hub's other routes belong to the rooms
      const open =
        request.method === "GET"
          ? ["catalog", "me", "ranking", "room"].includes(parts[1])
          : request.method === "POST" && parts[1] === "join";
      return open ? officialStub(env).fetch(request) : json({ error: "not found" }, 404);
    }

    // Private & Official Room Relay (/rooms/*)
    if (parts[0] !== "rooms") return json({ error: "not found" }, 404);

    if (parts.length === 1 && request.method === "GET") {
      return env.LOBBY.get(env.LOBBY.idFromName("lobby"), { locationHint: "sam" }).fetch("https://lobby/list");
    }
    if (parts.length === 1 && request.method === "POST") {
      const body = (await request.json().catch(() => ({}))) as Record<string, unknown>;
      const key = clean(body.key, 64);
      if (key.length < 16) return json({ error: "key" }, 400);
      const wanted = clean(body.code, 6).toUpperCase();
      const candidates = validCode(wanted) ? [wanted] : [];
      for (let i = 0; i < 8; i++) candidates.push(randomCode());
      for (const code of candidates) {
        const answer = await roomStub(env, code).fetch("https://room/claim", {
          method: "POST",
          body: JSON.stringify({ ...body, key, code }),
        });
        if (answer.ok) return json({ code });
      }
      return json({ error: "busy" }, 503);
    }
    if (parts.length === 3 && parts[2] === "ws") {
      const code = parts[1].toUpperCase();
      if (!validCode(code)) return json({ error: "code" }, 400);
      if (request.headers.get("upgrade") !== "websocket") return json({ error: "websocket" }, 426);
      return roomStub(env, code).fetch(request);
    }
    return json({ error: "not found" }, 404);
  },

  async scheduled(_event: ScheduledEvent, env: Env): Promise<void> {
    const weekly = currentWeeklyLeague();
    await officialStub(env).fetch("https://official/rotate", { method: "POST" });
    const playUrl = env.WEB_PLAY_URL || "https://play.neofoot.app";
    await postDiscordWebhook(
      env,
      `Nova Liga Oficial da Semana: ${weekly.name}`,
      `A **${weekly.name}** (${weekly.week_id}) começou nas Salas Oficiais do NeoFoot!\n\n` +
        `- **Liga Semanal (segunda a domingo):** rodadas das 10h às 23h, com a agenda ajustada para a liga terminar no domingo\n` +
        `- **Salas Relâmpago (1 noite):** rodadas a cada 3 minutos\n` +
        `- Até 20 técnicos por sala e modo Criar Próprio Time disponível\n\n` +
        `Entre agora em ${playUrl}`,
    );
  },
};

interface Settings {
  code: string;
  owner: string;
  cohosts: string[];
  banned: string[];
  password: string;
  listed: boolean;
  title: string;
  version: string;
  coaches: number;
  max_coaches: number;
  format: string;
  official: boolean;
  create_own_club: boolean;
  rules_json: string;
  next_round_unix?: number;
  week_id?: string;
  /** End of the league's week: the season is over by then. */
  ends_at_unix?: number;
  league_name?: string;
  country?: number;
  division?: number;
  season?: number;
  phase?: string;
  claimedAt: number;
}

interface Attachment {
  peer: number;
  key: string;
  name: string;
  host: boolean;
  /** The official account whose token this connection showed. */
  account?: string;
}

const VIRTUAL_HOST_PEER = 1;

const OFFICIAL_STATE_VERSION = 6; // hours that fit the league in its week; seasons before it start over
const SQL_CHUNK_BYTES = 512 * 1024;

export class Room {
  private settings: Settings | null = null;
  private officialState: Uint8Array | null = null;

  constructor(private state: DurableObjectState, private env: Env) {}

  private loadOfficialStateFromSql(): Uint8Array | null {
    if (this.officialState) return this.officialState;
    this.state.storage.sql.exec(
      "CREATE TABLE IF NOT EXISTS official_state_chunks (ver INTEGER NOT NULL, idx INTEGER NOT NULL, data BLOB NOT NULL, PRIMARY KEY (ver, idx))",
    );
    const rows = [
      ...this.state.storage.sql.exec(
        "SELECT data FROM official_state_chunks WHERE ver = ? ORDER BY idx ASC",
        OFFICIAL_STATE_VERSION,
      ),
    ];
    if (!rows.length) return null;
    const parts = rows.map((r) => {
      const raw = r.data as ArrayBuffer | Uint8Array;
      return raw instanceof Uint8Array ? raw : new Uint8Array(raw);
    });
    const total = parts.reduce((sum, p) => sum + p.byteLength, 0);
    const merged = new Uint8Array(total);
    let off = 0;
    for (const p of parts) {
      merged.set(p, off);
      off += p.byteLength;
    }
    this.officialState = merged;
    return this.officialState;
  }

  private saveOfficialStateToSql(bytes: Uint8Array) {
    this.officialState = bytes;
    this.state.storage.sql.exec(
      "CREATE TABLE IF NOT EXISTS official_state_chunks (ver INTEGER NOT NULL, idx INTEGER NOT NULL, data BLOB NOT NULL, PRIMARY KEY (ver, idx))",
    );
    this.state.storage.sql.exec("DELETE FROM official_state_chunks WHERE ver = ?", OFFICIAL_STATE_VERSION);
    let idx = 0;
    for (let off = 0; off < bytes.byteLength; off += SQL_CHUNK_BYTES) {
      const slice = bytes.subarray(off, Math.min(off + SQL_CHUNK_BYTES, bytes.byteLength));
      this.state.storage.sql.exec(
        "INSERT INTO official_state_chunks (ver, idx, data) VALUES (?, ?, ?)",
        OFFICIAL_STATE_VERSION,
        idx++,
        slice,
      );
    }
  }

  private async ensureOfficialState(settings: Settings): Promise<Uint8Array> {
    const existing = this.loadOfficialStateFromSql();
    if (existing) return existing;
    const weekly = currentWeeklyLeague();
    let nextRound = Math.floor(Date.now() / 1000) + 180;
    let created = createOfficialRoomState({
      code: settings.code,
      title: settings.title,
      week_id: settings.week_id || weekly.week_id,
      country: settings.country ?? weekly.country,
      division: settings.division ?? weekly.division,
      format: settings.format === "lightning" ? "lightning" : "daily",
      create_own_club: settings.create_own_club,
      year: 2027,
      next_round_unix: nextRound,
    });
    if (settings.format === "daily") {
      settings.ends_at_unix ??= weekly.ends_at_unix;
      const res = handleOfficialEvent(created, { kind: "Schedule", week: weekClock(settings) });
      created = res.state;
      nextRound = res.summary.next_round_unix ?? nextRound;
    }
    this.saveOfficialStateToSql(created);
    await this.state.storage.setAlarm(nextRound * 1000);
    settings.coaches = 0;
    settings.phase = "planning";
    settings.season = 1;
    settings.next_round_unix = nextRound;
    await this.save(settings);
    await this.list();
    return created;
  }

  private dispatchOfficialFrames(frames: OutFrame[]) {
    if (frames.length === 0) return;
    const sockets = this.sockets();
    for (const f of frames) {
      if (f.target === 0) {
        for (const s of sockets) {
          try {
            s.ws.send(f.bytes);
          } catch {}
        }
      } else {
        const dst = sockets.find((s) => s.a.peer === f.target);
        if (dst) {
          try {
            dst.ws.send(f.bytes);
          } catch {}
        }
      }
    }
  }

  private async syncOfficialSummary(settings: Settings, summary: KernelSummary) {
    // the podium is recorded once: the room can still be opened after it
    const justFinished = summary.finished && settings.phase !== "finished";
    settings.coaches = summary.coaches;
    settings.phase = summary.phase;
    settings.season = summary.season;
    await this.save(settings);
    await this.list();

    const hub = officialStub(this.env);
    await hub
      .fetch("https://official/official/sync-room", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({
          code: settings.code,
          coaches: summary.coaches,
          phase: summary.phase,
          season: summary.season,
          next_round_unix: settings.next_round_unix ?? null,
          members: summary.members.filter((m) => m.has_club).map((m) => ({
            account_id: m.account_id || m.key,
            handle: m.name,
            club_name: m.club_name || "",
            position: m.position ?? null,
            points: m.points ?? null,
          })),
          standings: summary.standings,
        }),
      })
      .catch(() => {});

    if (justFinished && summary.podium) {
      const weekly = currentWeeklyLeague();
      const accountByKey = new Map(summary.members.map((m) => [m.key, m.account_id || `coach:${m.name}`]));
      await hub
        .fetch("https://official/official/podium", {
          method: "POST",
          headers: { "content-type": "application/json" },
          body: JSON.stringify({
            room_code: settings.code,
            week_id: settings.week_id || weekly.week_id,
            league_name: settings.league_name || weekly.name,
            champion_club: summary.podium.champion_club,
            champion_coach: summary.podium.champion_coach ?? undefined,
            entries: summary.podium.rankings.map((r) => ({
              account_id: accountByKey.get(r.key) || `coach:${r.member_name}`,
              handle: r.member_name,
              club_name: r.club_name,
              position: r.position,
              expected_position: r.expected_position,
              score: r.official_score,
              is_champion: r.is_champion,
            })),
          }),
        })
        .catch(() => {});
    }
  }

  private async load(): Promise<Settings | null> {
    if (!this.settings) {
      const s = (await this.state.storage.get<Settings>("settings")) ?? null;
      if (s && s.official && s.format === "daily" && s.title.includes(" Diária")) {
        s.title = s.title.replace(" Diária", " Semanal");
        await this.state.storage.put("settings", s);
      }
      this.settings = s;
    }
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
    if (url.pathname === "/init-official") return this.initOfficial(request);
    return this.connect(request, url);
  }

  private async initOfficial(request: Request): Promise<Response> {
    const body = (await request.json()) as Record<string, unknown>;
    const weekly = currentWeeklyLeague();
    const format = clean(body.format, 16) || "daily";
    const settings: Settings = {
      code: clean(body.code, 6),
      owner: "official-server",
      cohosts: [],
      banned: [],
      password: "",
      listed: true,
      title: clean(body.title, 48),
      version: clean(body.version, 20) || "0.3.1",
      coaches: Number(body.coaches) || 0,
      max_coaches: Math.min(20, Math.max(2, Number(body.max_coaches) || 20)),
      format,
      official: true,
      create_own_club: Boolean(body.create_own_club),
      rules_json: clean(body.rules_json, 4096),
      week_id: clean(body.week_id, 32) || weekly.week_id,
      ends_at_unix: weekly.ends_at_unix,
      league_name: clean(body.league_name, 48) || weekly.name,
      country: Number(body.country) || weekly.country,
      division: Number(body.division) || weekly.division,
      season: 1,
      phase: "planning",
      claimedAt: Date.now(),
    };
    await this.save(settings);
    await this.ensureOfficialState(settings);
    await this.list();
    return json({ ok: true, next_round_unix: settings.next_round_unix });
  }

  private async claim(request: Request): Promise<Response> {
    const body = (await request.json()) as Record<string, unknown>;
    const key = String(body.key);
    const settings = await this.load();
    const empty = this.sockets().length === 0;
    const stale = settings !== null && !settings.official && empty && Date.now() - settings.claimedAt > 24 * 3600 * 1000;
    if (settings && settings.owner !== key && !stale) return json({ error: "taken" }, 409);
    if (settings && settings.owner === key && this.host()) return json({ error: "open" }, 409);
    const password = clean(body.password, 64);
    const maxCoaches = Math.min(20, Math.max(2, Number(body.max_coaches) || 20));
    let createOwn = false;
    const rulesJson = clean(body.rules_json, 4096);
    if (rulesJson) {
      try {
        const parsed = JSON.parse(rulesJson);
        createOwn = Boolean(parsed?.selection?.CreateOwnClub);
      } catch {}
    }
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
      max_coaches: maxCoaches,
      format: clean(body.format, 16) || "private",
      official: false,
      create_own_club: createOwn,
      rules_json: rulesJson,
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
    const prevNext = (await this.state.storage.get<number>("next")) ?? (settings.official ? VIRTUAL_HOST_PEER : 0);
    const next = Math.max(settings.official ? VIRTUAL_HOST_PEER + 1 : 1, prevNext + 1);
    await this.state.storage.put("next", next);
    if (settings.official) {
      await this.ensureOfficialState(settings);
    }
    const pair = new WebSocketPair();
    const [client, server] = Object.values(pair);
    this.state.acceptWebSocket(server);
    const me: Attachment = { peer: next, key, name, host: !settings.official && asHost };
    server.serializeAttachment(me);
    const hostPeer = settings.official ? VIRTUAL_HOST_PEER : asHost ? next : host?.a.peer ?? 0;
    server.send(JSON.stringify({ t: "welcome", peer: next, host: hostPeer, code: settings.code }));
    if (!settings.official) {
      if (asHost) {
        this.broadcast(JSON.stringify({ t: "host", peer: next }), server);
        for (const s of this.sockets()) {
          if (s.ws !== server) server.send(JSON.stringify({ t: "join", peer: s.a.peer, key: s.a.key, name: s.a.name }));
        }
      } else if (host) {
        host.ws.send(JSON.stringify({ t: "join", peer: next, key, name }));
      }
    }
    await this.list();
    if (!settings.official) {
      await this.state.storage.setAlarm(Date.now() + REFRESH_MS);
    }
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
      const settings = await this.load();
      const bytes = new Uint8Array(message);
      if (settings?.official) {
        try {
          const state = await this.ensureOfficialState(settings);
          // only the rooms without fixed hours play on a message
          const nextDeadline = settings.format === "daily" ? null : Math.floor(Date.now() / 1000) + 180;
          const res = handleOfficialEvent(
            state,
            { kind: "PeerMessage", peer: me.peer, next_deadline_unix: nextDeadline, account: me.account ?? null },
            bytes,
          );
          this.saveOfficialStateToSql(res.state);
          this.dispatchOfficialFrames(res.outFrames);
          await this.syncOfficialSummary(settings, res.summary);
        } catch (err) {
          console.error(`[official room ${settings.code}] wasm message error:`, err);
        }
        return;
      }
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
    if (control.t === "auth") {
      if (!settings.official) return;
      // the hello comes right behind: it waits for the account
      await this.state.blockConcurrencyWhile(async () => {
        try {
          const res = await officialStub(this.env).fetch("https://official/internal/account", {
            headers: { authorization: `Bearer ${clean(control.token, 128)}` },
          });
          me.account = res.ok ? ((await res.json()) as { id: string }).id : undefined;
        } catch {
          me.account = undefined;
        }
        ws.serializeAttachment(me);
      });
      return;
    }
    if (control.t === "claim" && !me.host && !this.host()) {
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
      if (Array.isArray(control.cohosts)) settings.cohosts = control.cohosts.map((k) => clean(k, 64)).slice(0, 20);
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
    const settings = await this.load();
    if (settings?.official) {
      const state = this.loadOfficialStateFromSql();
      if (state) {
        try {
          const res = handleOfficialEvent(state, { kind: "PeerLeave", peer: me.peer });
          this.saveOfficialStateToSql(res.state);
          this.dispatchOfficialFrames(res.outFrames);
          await this.syncOfficialSummary(settings, res.summary);
        } catch (err) {
          console.error(`[official room ${settings.code}] wasm leave error:`, err);
        }
      }
      await this.list(ws);
      return;
    }
    if (me.host) {
      this.broadcast(JSON.stringify({ t: "host", peer: 0 }), ws);
    } else {
      const host = this.host();
      if (host && host.ws !== ws) host.ws.send(JSON.stringify({ t: "leave", peer: me.peer }));
    }
    await this.list(ws);
  }

  async alarm() {
    const settings = await this.load();
    if (settings?.official) {
      const daily = settings.format === "daily";
      if (daily) settings.ends_at_unix ??= currentWeeklyLeague().ends_at_unix;
      let nextRound = Math.floor(Date.now() / 1000) + (daily ? 600 : 180);
      try {
        const state = await this.ensureOfficialState(settings);
        const res = handleOfficialEvent(state, {
          kind: "RoundAlarm",
          next_deadline_unix: nextRound,
          week: daily ? weekClock(settings) : null,
        });
        nextRound = res.summary.next_round_unix ?? nextRound;
        settings.next_round_unix = nextRound;
        this.saveOfficialStateToSql(res.state);
        this.dispatchOfficialFrames(res.outFrames);
        await this.syncOfficialSummary(settings, res.summary);
        if (!res.summary.finished) {
          await this.state.storage.setAlarm(nextRound * 1000);
        }
      } catch (err) {
        console.error(`[official room ${settings.code}] wasm alarm error:`, err);
        await this.state.storage.setAlarm(nextRound * 1000);
      }
      return;
    }
    if (this.sockets().length > 0) {
      await this.list();
      await this.state.storage.setAlarm(Date.now() + REFRESH_MS);
    } else {
      await this.list();
    }
  }

  private async list(closing?: WebSocket) {
    const settings = await this.load();
    if (!settings) return;
    const sockets = this.sockets().filter((s) => s.ws !== closing);
    const host = sockets.find((s) => s.a.host);
    const lobby = this.env.LOBBY.get(this.env.LOBBY.idFromName("lobby"), { locationHint: "sam" });
    const entry =
      settings.listed && (host || settings.official)
        ? {
            code: settings.code,
            title: settings.title,
            host: host?.a.name ?? "Servidor Oficial",
            players: sockets.length,
            coaches: settings.coaches,
            max_coaches: settings.max_coaches || 20,
            password: settings.password !== "",
            version: settings.version,
            format: settings.format || "private",
            official: settings.official,
            create_own_club: settings.create_own_club,
            next_round_unix: settings.next_round_unix ?? null,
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
  max_coaches: number;
  password: boolean;
  version: string;
  format: string;
  official: boolean;
  create_own_club: boolean;
  next_round_unix: number | null;
  at: number;
}

export class Lobby {
  constructor(private state: DurableObjectState, private env: Env) {}

  async fetch(request: Request): Promise<Response> {
    const url = new URL(request.url);
    const rooms = (await this.state.storage.get<Record<string, Listing>>("rooms")) ?? {};
    const now = Date.now();
    for (const [code, r] of Object.entries(rooms)) if (now - r.at > LISTING_TTL_MS && !r.official) delete rooms[code];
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

interface AccountRecord {
  id: string;
  email: string;
  password_hash: string;
  handle: string;
  avatar_url?: string;
  provider: "email" | "discord";
  created_at: number;
}

interface OfficialRoomMemberDetail {
  handle: string;
  club_name?: string;
  position?: number | null;
  points?: number | null;
}

interface OfficialRoomRecord {
  code: string;
  week_id: string;
  league_name: string;
  country: number;
  division: number;
  format: "daily" | "lightning";
  create_own_club: boolean;
  max_coaches: number;
  members: string[]; // account_ids
  member_details?: Record<string, OfficialRoomMemberDetail>;
  phase: "lobby" | "planning" | "finished";
  season: number;
  next_round_unix: number;
  title: string;
  version: string;
}

interface TrophyRecord {
  room_code: string;
  week_id: string;
  league_name: string;
  account_id: string;
  handle: string;
  club_name: string;
  position: number;
  expected_position: number;
  score: number;
  is_champion: boolean;
  finished_at_unix: number;
}

export class OfficialHub {
  constructor(private state: DurableObjectState, private env: Env) {}

  private async accounts(): Promise<Record<string, AccountRecord>> {
    return (await this.state.storage.get<Record<string, AccountRecord>>("accounts")) ?? {};
  }

  private async sessions(): Promise<Record<string, string>> {
    return (await this.state.storage.get<Record<string, string>>("sessions")) ?? {};
  }

  private async officialRooms(): Promise<OfficialRoomRecord[]> {
    return (await this.state.storage.get<OfficialRoomRecord[]>("official_rooms")) ?? [];
  }

  private async trophies(): Promise<TrophyRecord[]> {
    return (await this.state.storage.get<TrophyRecord[]>("trophies")) ?? [];
  }

  private async authAccount(request: Request): Promise<AccountRecord | null> {
    const auth = request.headers.get("authorization") ?? "";
    const token = auth.startsWith("Bearer ") ? auth.slice(7).trim() : "";
    if (!token) return null;
    const sessions = await this.sessions();
    const accId = sessions[token];
    if (!accId) return null;
    const accounts = await this.accounts();
    return accounts[accId] ?? null;
  }

  private async ensureWeeklyRooms(): Promise<{ weekly: ReturnType<typeof currentWeeklyLeague>; rooms: OfficialRoomRecord[] }> {
    const weekly = currentWeeklyLeague();
    const rooms = await this.officialRooms();
    let changed = false;

    const ensureFormat = async (format: "daily" | "lightning", create_own_club: boolean) => {
      const open = rooms.find(
        (r) =>
          r.week_id === weekly.week_id &&
          r.format === format &&
          r.create_own_club === create_own_club &&
          r.phase !== "finished" &&
          r.members.length < r.max_coaches,
      );
      if (open) return;
      const count = rooms.filter((r) => r.week_id === weekly.week_id && r.format === format && r.create_own_club === create_own_club).length + 1;
      const code = randomCode();
      const label = format === "daily" ? "Semanal" : "Relâmpago";
      const suffix = create_own_club ? " · Criar Time" : "";
      const title = `${weekly.name} ${label}${suffix} #${count}`;
      const next_round_unix = Math.floor(Date.now() / 1000) + 180;
      const rec: OfficialRoomRecord = {
        code,
        week_id: weekly.week_id,
        league_name: weekly.name,
        country: weekly.country,
        division: weekly.division,
        format,
        create_own_club,
        max_coaches: 20,
        members: [],
        phase: "lobby",
        season: 1,
        next_round_unix,
        title,
        version: "0.3.1",
      };
      rooms.push(rec);
      changed = true;
      const opened = await roomStub(this.env, code).fetch("https://room/init-official", {
        method: "POST",
        body: JSON.stringify({
          code,
          title,
          format,
          create_own_club,
          max_coaches: 20,
          version: rec.version,
          week_id: weekly.week_id,
          league_name: weekly.name,
          country: weekly.country,
          division: weekly.division,
        }),
      });
      rec.next_round_unix = ((await opened.json()) as { next_round_unix?: number }).next_round_unix ?? rec.next_round_unix;
    };

    await ensureFormat("daily", false);
    await ensureFormat("lightning", false);
    if (changed) {
      await this.state.storage.put("official_rooms", rooms);
    }
    return { weekly, rooms };
  }

  private toListing(r: OfficialRoomRecord) {
    return {
      code: r.code,
      title: r.title,
      host: "Servidor Oficial",
      players: r.members.length,
      coaches: r.members.length,
      max_coaches: r.max_coaches,
      password: false,
      version: r.version,
      format: r.format,
      official: true,
      phase: r.phase,
      season: r.season,
      next_round_unix: r.next_round_unix,
      country: r.country,
      division: r.division,
      create_own_club: r.create_own_club,
    };
  }

  async fetch(request: Request): Promise<Response> {
    const url = new URL(request.url);
    const path = url.pathname;

    // POST /auth/email (register or login)
    if (path === "/auth/email" && request.method === "POST") {
      const body = (await request.json().catch(() => ({}))) as Record<string, unknown>;
      const email = clean(body.email, 80).trim().toLowerCase();
      const password = String(body.password ?? "");
      const handle = clean(body.handle, 24).trim();
      const register = Boolean(body.register);
      if (!email.includes("@") || password.length < 6) {
        return json({ error: "E-mail inválido ou senha muito curta (mínimo 6 caracteres)." }, 400);
      }
      const accounts = await this.accounts();
      const existing = Object.values(accounts).find((a) => a.email === email);
      let account: AccountRecord;
      if (register) {
        if (existing) return json({ error: "Este e-mail já está cadastrado." }, 409);
        const id = `email:${randomHex(8)}`;
        const salt = randomHex(8);
        account = {
          id,
          email,
          password_hash: await hashPassword(password, salt),
          handle: handle || email.split("@")[0].slice(0, 24),
          provider: "email",
          created_at: Math.floor(Date.now() / 1000),
        };
        accounts[id] = account;
        await this.state.storage.put("accounts", accounts);
      } else {
        if (!existing || !(await verifyPassword(password, existing.password_hash))) {
          return json({ error: "E-mail ou senha incorretos." }, 401);
        }
        account = existing;
      }
      const token = randomHex(24);
      const sessions = await this.sessions();
      sessions[token] = account.id;
      await this.state.storage.put("sessions", sessions);
      return json({ account_id: account.id, handle: account.handle, provider: account.provider, token });
    }

    // POST /auth/discord/complete (internal: called after Discord OAuth2 + guilds.join)
    if (path === "/auth/discord/complete" && request.method === "POST") {
      const body = (await request.json().catch(() => ({}))) as { state?: string; discord_id?: string; handle?: string; avatar_url?: string };
      const state = clean(body.state, 64);
      const discordId = clean(body.discord_id, 32);
      const handle = clean(body.handle, 24) || "Técnico";
      const avatar_url = clean(body.avatar_url, 256);
      if (!state || !discordId) return json({ error: "invalid" }, 400);

      const accounts = await this.accounts();
      const id = `discord:${discordId}`;
      accounts[id] = {
        id,
        email: "",
        password_hash: "",
        handle,
        avatar_url: avatar_url || accounts[id]?.avatar_url || "",
        provider: "discord",
        created_at: accounts[id]?.created_at ?? Math.floor(Date.now() / 1000),
      };
      await this.state.storage.put("accounts", accounts);

      const token = randomHex(24);
      const sessions = await this.sessions();
      sessions[token] = id;
      await this.state.storage.put("sessions", sessions);

      const pending = (await this.state.storage.get<Record<string, { account_id: string; handle: string; avatar_url: string; provider: string; token: string; at: number }>>("oauth_pending")) ?? {};
      const now = Date.now();
      for (const [k, v] of Object.entries(pending)) {
        if (now - v.at > 5 * 60_000) delete pending[k];
      }
      pending[state] = { account_id: id, handle, avatar_url: accounts[id].avatar_url || "", provider: "discord", token, at: now };
      await this.state.storage.put("oauth_pending", pending);
      return json({ ok: true });
    }

    // GET /auth/discord/poll?key=<state> (polled by desktop/web client after opening browser OAuth)
    if (path === "/auth/discord/poll" && request.method === "GET") {
      const state = clean(url.searchParams.get("key") || url.searchParams.get("state"), 64);
      if (!state) return json({ pending: true });
      const pending = (await this.state.storage.get<Record<string, { account_id: string; handle: string; avatar_url?: string; provider: string; token: string; at: number }>>("oauth_pending")) ?? {};
      const hit = pending[state];
      if (!hit || Date.now() - hit.at > 5 * 60_000) {
        return json({ pending: true });
      }
      delete pending[state];
      await this.state.storage.put("oauth_pending", pending);
      return json({
        pending: false,
        account_id: hit.account_id,
        handle: hit.handle,
        avatar_url: hit.avatar_url || "",
        provider: hit.provider,
        token: hit.token,
      });
    }

    // GET /official/catalog
    if (path === "/official/catalog" && request.method === "GET") {
      const { weekly, rooms } = await this.ensureWeeklyRooms();
      let renamed = false;
      for (const r of rooms) {
        if (r.format === "daily" && r.title.includes(" Diária")) {
          r.title = r.title.replace(" Diária", " Semanal");
          renamed = true;
        }
      }
      if (renamed) await this.state.storage.put("official_rooms", rooms);
      const weekRooms = rooms.filter((r) => r.week_id === weekly.week_id && r.phase !== "finished");
      return json({
        week_id: weekly.week_id,
        league_name: weekly.name,
        country: weekly.country,
        division: weekly.division,
        ends_at_unix: weekly.ends_at_unix,
        max_concurrent_rooms: MAX_OFFICIAL_ROOMS_PER_ACCOUNT,
        daily_rooms: weekRooms.filter((r) => r.format === "daily").map((r) => this.toListing(r)),
        lightning_rooms: weekRooms.filter((r) => r.format === "lightning").map((r) => this.toListing(r)),
      });
    }

    // POST /official/join
    if (path === "/official/join" && request.method === "POST") {
      const acc = await this.authAccount(request);
      if (!acc) return json({ error: "Faça login com sua conta oficial para entrar." }, 401);
      const body = (await request.json().catch(() => ({}))) as Record<string, unknown>;
      const format = body.format === "lightning" ? "lightning" : "daily";
      const createOwn = Boolean(body.create_own_club);
      const { weekly, rooms } = await this.ensureWeeklyRooms();

      // Enforce max 4 concurrent active official rooms per account
      const activeForUser = rooms.filter((r) => r.phase !== "finished" && r.members.includes(acc.id));
      if (activeForUser.length >= MAX_OFFICIAL_ROOMS_PER_ACCOUNT) {
        return json({ error: `Limite atingido: máximo de ${MAX_OFFICIAL_ROOMS_PER_ACCOUNT} Salas Oficiais simultâneas por conta.` }, 409);
      }

      // Find open room of requested format & mode that user is not already in
      let target = rooms.find(
        (r) =>
          r.week_id === weekly.week_id &&
          r.format === format &&
          r.create_own_club === createOwn &&
          r.phase !== "finished" &&
          r.members.length < r.max_coaches &&
          !r.members.includes(acc.id),
      );
      if (!target) {
        const count = rooms.filter((r) => r.week_id === weekly.week_id && r.format === format && r.create_own_club === createOwn).length + 1;
        const code = randomCode();
        const label = format === "daily" ? "Semanal" : "Relâmpago";
        const suffix = createOwn ? " · Criar Time" : "";
        const title = `${weekly.name} ${label}${suffix} #${count}`;
        const next_round_unix = Math.floor(Date.now() / 1000) + 180;
        target = {
          code,
          week_id: weekly.week_id,
          league_name: weekly.name,
          country: weekly.country,
          division: weekly.division,
          format,
          create_own_club: createOwn,
          max_coaches: 20,
          members: [],
          phase: "lobby",
          season: 1,
          next_round_unix,
          title,
          version: "0.3.1",
        };
        rooms.push(target);
        const opened = await roomStub(this.env, code).fetch("https://room/init-official", {
          method: "POST",
          body: JSON.stringify({
            code,
            title,
            format,
            create_own_club: createOwn,
            max_coaches: 20,
            version: target.version,
            week_id: weekly.week_id,
            league_name: weekly.name,
            country: weekly.country,
            division: weekly.division,
          }),
        });
      target.next_round_unix = ((await opened.json()) as { next_round_unix?: number }).next_round_unix ?? target.next_round_unix;
      }
      target.members.push(acc.id);
      await this.state.storage.put("official_rooms", rooms);
      return json({ code: target.code });
    }

    // GET /internal/account (a room asks whose token this is; not reachable from outside)
    if (path === "/internal/account") {
      const acc = await this.authAccount(request);
      return acc ? json({ id: acc.id }) : json({ error: "unauthorized" }, 401);
    }

    // GET /official/me
    if (path === "/official/me" && request.method === "GET") {
      const acc = await this.authAccount(request);
      if (!acc) return json({ error: "Não autenticado." }, 401);
      let avatarUrl = acc.avatar_url || "";
      if (!avatarUrl && acc.id.startsWith("discord:") && this.env.DISCORD_BOT_TOKEN) {
        const discordId = acc.id.slice("discord:".length);
        try {
          const uRes = await fetch(`https://discord.com/api/v10/users/${discordId}`, {
            headers: { authorization: `Bot ${this.env.DISCORD_BOT_TOKEN}` },
          });
          if (uRes.ok) {
            const u = (await uRes.json()) as { id?: string; avatar?: string | null };
            if (u.id) {
              avatarUrl = u.avatar
                ? `https://cdn.discordapp.com/avatars/${u.id}/${u.avatar}.png?size=128`
                : `https://cdn.discordapp.com/embed/avatars/${Number((BigInt(u.id) >> 22n) % 6n)}.png`;
              const accounts = await this.accounts();
              if (accounts[acc.id]) {
                accounts[acc.id].avatar_url = avatarUrl;
                await this.state.storage.put("accounts", accounts);
              }
            }
          }
        } catch {}
      }
      const rooms = await this.officialRooms();
      const trophies = (await this.trophies()).filter((t) => t.account_id === acc.id);
      const active_rooms = rooms.filter((r) => r.phase !== "finished" && r.members.includes(acc.id)).map((r) => this.toListing(r));
      const score = trophies.reduce((s, t) => s + t.score, 0);
      const titles = trophies.filter((t) => t.is_champion).length;
      return json({
        account_id: acc.id,
        handle: acc.handle,
        avatar_url: avatarUrl,
        score,
        titles,
        rooms_played: trophies.length,
        active_rooms,
        trophies: trophies.slice(-20).reverse(),
      });
    }

    // GET /official/room/:code
    if (path.startsWith("/official/room/") && request.method === "GET") {
      const code = path.slice("/official/room/".length).trim().toUpperCase();
      if (!validCode(code)) return json({ error: "code" }, 400);
      const [rooms, accounts, trophies] = await Promise.all([
        this.officialRooms(),
        this.accounts(),
        this.trophies(),
      ]);
      const room = rooms.find((r) => r.code === code);
      if (!room) return json({ error: "not found" }, 404);
      const details = room.member_details ?? {};
      const members = room.members
        .map((accId) => {
          const d = details[accId];
          return {
            account_id: accId,
            handle: d?.handle || accounts[accId]?.handle || "Técnico",
            club_name: d?.club_name || "",
            position: d?.position ?? null,
            points: d?.points ?? null,
          };
        })
        .sort((a, b) => (a.position ?? 999) - (b.position ?? 999));
      const podium = trophies
        .filter((t) => t.room_code === code)
        .sort((a, b) => a.position - b.position)
        .map((t) => ({
          position: t.position,
          handle: t.handle,
          club_name: t.club_name,
          score: t.score,
          expected_position: t.expected_position,
          is_champion: t.is_champion,
        }));
      return json({
        room: this.toListing(room),
        week_id: room.week_id,
        league_name: room.league_name,
        members,
        podium,
        standings: (await this.state.storage.get<StandingRow[][]>(`standings:${code}`)) ?? [],
      });
    }

    // GET /official/ranking
    if (path === "/official/ranking" && request.method === "GET") {
      const trophies = await this.trophies();
      const byAcc = new Map<string, { account_id: string; handle: string; score: number; titles: number; rooms_played: number; best_club: string; best_score: number }>();
      for (const tr of trophies) {
        const cur = byAcc.get(tr.account_id) ?? {
          account_id: tr.account_id,
          handle: tr.handle,
          score: 0,
          titles: 0,
          rooms_played: 0,
          best_club: tr.club_name,
          best_score: -1,
        };
        cur.score += tr.score;
        cur.rooms_played += 1;
        if (tr.is_champion) cur.titles += 1;
        if (tr.score > cur.best_score) {
          cur.best_score = tr.score;
          cur.best_club = tr.club_name;
        }
        byAcc.set(tr.account_id, cur);
      }
      const rankings = [...byAcc.values()]
        .sort((a, b) => b.score - a.score || b.titles - a.titles)
        .slice(0, 100)
        .map((r, i) => ({ rank: i + 1, account_id: r.account_id, handle: r.handle, score: r.score, titles: r.titles, rooms_played: r.rooms_played, best_club: r.best_club }));
      return json({ rankings });
    }

    // POST /official/sync-room (called by Room DO whenever coaches/phase/season updates)
    if (path === "/official/sync-room" && request.method === "POST") {
      const body = (await request.json().catch(() => ({}))) as {
        code?: string;
        coaches?: number;
        phase?: "lobby" | "planning" | "finished";
        season?: number;
        next_round_unix?: number | null;
        members?: Array<{ account_id: string; handle: string; club_name?: string; position?: number | null; points?: number | null }>;
        standings?: StandingRow[][];
      };
      const code = clean(body.code, 6).toUpperCase();
      const rooms = await this.officialRooms();
      const room = rooms.find((r) => r.code === code);
      if (room) {
        if (body.phase) room.phase = body.phase;
        if (typeof body.season === "number") room.season = body.season;
        if (typeof body.next_round_unix === "number") room.next_round_unix = body.next_round_unix;
        if (Array.isArray(body.members)) {
          const accounts = await this.accounts();
          let accChanged = false;
          room.members = body.members.map((m) => m.account_id);
          const detailMap: Record<string, OfficialRoomMemberDetail> = {};
          for (const m of body.members) {
            detailMap[m.account_id] = {
              handle: clean(m.handle, 24) || accounts[m.account_id]?.handle || "Técnico",
              club_name: clean(m.club_name, 40) || "",
              position: typeof m.position === "number" ? m.position : null,
              points: typeof m.points === "number" ? m.points : null,
            };
            if (!accounts[m.account_id]) {
              accounts[m.account_id] = {
                id: m.account_id,
                email: "",
                password_hash: "",
                handle: clean(m.handle, 24) || "Técnico",
                provider: "email",
                created_at: Math.floor(Date.now() / 1000),
              };
              accChanged = true;
            }
          }
          room.member_details = detailMap;
          if (accChanged) await this.state.storage.put("accounts", accounts);
        }
        await this.state.storage.put("official_rooms", rooms);
        // apart from the rooms, whose record is read and written on every change of any of them
        if (Array.isArray(body.standings)) await this.state.storage.put(`standings:${code}`, body.standings);
      }
      return json({ ok: true });
    }

    // POST /official/podium (record completed room podium + announce on Discord)
    if (path === "/official/podium" && request.method === "POST") {
      const body = (await request.json().catch(() => ({}))) as {
        room_code: string;
        week_id: string;
        league_name: string;
        champion_club: string;
        champion_coach?: string;
        entries: Array<{ account_id: string; handle: string; club_name: string; position: number; expected_position: number; score: number; is_champion: boolean }>;
      };
      const rooms = await this.officialRooms();
      const room = rooms.find((r) => r.code === body.room_code);
      if (room) {
        room.phase = "finished";
        await this.state.storage.put("official_rooms", rooms);
      }
      const trophies = await this.trophies();
      const nowSec = Math.floor(Date.now() / 1000);
      for (const e of body.entries ?? []) {
        trophies.push({
          room_code: body.room_code,
          week_id: body.week_id,
          league_name: body.league_name,
          account_id: e.account_id,
          handle: e.handle,
          club_name: e.club_name,
          position: e.position,
          expected_position: e.expected_position,
          score: e.score,
          is_champion: e.is_champion,
          finished_at_unix: nowSec,
        });
      }
      await this.state.storage.put("trophies", trophies);
      await postDiscordWebhook(
        this.env,
        `Campeão Oficial: ${body.champion_club} (${body.league_name})`,
        `Sala \`${body.room_code}\` encerrada!\nCampeão: **${body.champion_club}**` +
          (body.champion_coach ? ` (Técnico: **${body.champion_coach}**)` : ""),
        0x4cc38a,
      );
      return json({ ok: true });
    }

    // POST /rotate (called by weekly cron)
    if (path === "/rotate" && request.method === "POST") {
      await this.ensureWeeklyRooms();
      return json({ ok: true });
    }

    return json({ error: "not found" }, 404);
  }
}
