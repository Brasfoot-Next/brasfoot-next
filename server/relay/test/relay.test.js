// End-to-end test of the relay against `wrangler dev` (RELAY=http://localhost:8787 npm test).
import { test } from "node:test";
import assert from "node:assert/strict";

const RELAY = process.env.RELAY ?? "http://localhost:8787";
const WS = RELAY.replace(/^http/, "ws");

function key(name) {
  return (name + "-0123456789abcdef0123456789").slice(0, 32);
}

function connect(code, k, name, extra = "") {
  const ws = new WebSocket(`${WS}/rooms/${code}/ws?key=${k}&name=${name}${extra}`);
  ws.binaryType = "arraybuffer";
  const inbox = [];
  const waiters = [];
  ws.onmessage = (e) => {
    const m = typeof e.data === "string" ? JSON.parse(e.data) : new Uint8Array(e.data);
    const w = waiters.findIndex((w) => w.match(m));
    if (w >= 0) waiters.splice(w, 1)[0].resolve(m);
    else inbox.push(m);
  };
  const next = (match = () => true) =>
    new Promise((resolve, reject) => {
      const i = inbox.findIndex(match);
      if (i >= 0) return resolve(inbox.splice(i, 1)[0]);
      waiters.push({ match, resolve });
      setTimeout(() => reject(new Error("timeout")), 5000);
    });
  const open = new Promise((resolve, reject) => {
    ws.onopen = resolve;
    ws.onerror = reject;
  });
  return { ws, next, open };
}

async function room(body) {
  const r = await fetch(`${RELAY}/rooms`, { method: "POST", body: JSON.stringify(body) });
  return r.json();
}

test("the host and a player talk through the room", async () => {
  const { code } = await room({ key: key("host"), title: "Liga dos amigos", listed: true, version: "0.2.35" });
  assert.match(code, /^[A-Z0-9]{6}$/);
  const host = connect(code, key("host"), "Ana", "&host=1");
  await host.open;
  assert.equal((await host.next()).t, "welcome");
  const player = connect(code, key("bia"), "Bia");
  await player.open;
  const welcome = await player.next();
  assert.equal(welcome.t, "welcome");
  const join = await host.next((m) => m.t === "join");
  assert.equal(join.name, "Bia");
  // the player to the host: the sender's number in front
  player.ws.send(new Uint8Array([7, 8, 9]));
  const got = await host.next((m) => m instanceof Uint8Array);
  assert.deepEqual([...got], [0, 0, 0, welcome.peer, 7, 8, 9]);
  // the host to the player, by number
  host.ws.send(new Uint8Array([0, 0, 0, welcome.peer, 1, 2]));
  assert.deepEqual([...(await player.next((m) => m instanceof Uint8Array))], [1, 2]);
  // the public list
  const list = await (await fetch(`${RELAY}/rooms`)).json();
  assert.ok(list.rooms.some((r) => r.code === code && r.title === "Liga dos amigos"));
  // a co-host takes over when the host leaves
  host.ws.send(JSON.stringify({ t: "meta", title: "Liga dos amigos", listed: true, cohosts: [key("bia")] }));
  await new Promise((r) => setTimeout(r, 200));
  host.ws.close();
  assert.equal((await player.next((m) => m.t === "host")).peer, 0);
  player.ws.send(JSON.stringify({ t: "claim" }));
  assert.equal((await player.next((m) => m.t === "host")).peer, welcome.peer);
  player.ws.close();
});

test("a room with a password turns the wrong one away", async () => {
  const { code } = await room({ key: key("carla"), title: "Fechada", password: "segredo" });
  const host = connect(code, key("carla"), "Carla", "&host=1");
  await host.open;
  const wrong = new WebSocket(`${WS}/rooms/${code}/ws?key=${key("dani")}&name=Dani&password=errada`);
  await assert.rejects(new Promise((resolve, reject) => { wrong.onopen = resolve; wrong.onerror = () => reject(new Error("refused")); }));
  const right = connect(code, key("dani"), "Dani", "&password=segredo");
  await right.open;
  right.ws.close();
  host.ws.close();
});

test("another host cannot take a room that is not his", async () => {
  const { code } = await room({ key: key("edu"), title: "Do Edu" });
  const again = await room({ key: key("fabi"), code });
  assert.notEqual(again.code, code);
  const mine = await room({ key: key("edu"), code });
  assert.equal(mine.code, code);
});
