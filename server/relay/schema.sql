-- Cloudflare D1 schema for NeoFoot Multiplayer v2 Official Server
-- Apply with: wrangler d1 execute neofoot-official --file=schema.sql

CREATE TABLE IF NOT EXISTS accounts (
  id TEXT PRIMARY KEY,
  email TEXT UNIQUE,
  password_hash TEXT,
  discord_id TEXT UNIQUE,
  handle TEXT NOT NULL,
  created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS sessions (
  token TEXT PRIMARY KEY,
  account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  expires_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS official_rooms (
  code TEXT PRIMARY KEY,
  week_id TEXT NOT NULL,
  league_name TEXT NOT NULL,
  country INTEGER NOT NULL,
  division INTEGER NOT NULL,
  format TEXT NOT NULL, -- 'daily' | 'lightning'
  create_own_club INTEGER NOT NULL DEFAULT 0,
  max_coaches INTEGER NOT NULL DEFAULT 20,
  coaches INTEGER NOT NULL DEFAULT 0,
  phase TEXT NOT NULL DEFAULT 'lobby',
  round_number INTEGER NOT NULL DEFAULT 0,
  next_round_unix INTEGER,
  created_at INTEGER NOT NULL,
  finished_at INTEGER
);

CREATE TABLE IF NOT EXISTS official_members (
  room_code TEXT NOT NULL REFERENCES official_rooms(code) ON DELETE CASCADE,
  account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  club_id INTEGER,
  club_name TEXT,
  active INTEGER NOT NULL DEFAULT 1,
  joined_at INTEGER NOT NULL,
  PRIMARY KEY (room_code, account_id)
);

CREATE TABLE IF NOT EXISTS podium_history (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  room_code TEXT NOT NULL,
  week_id TEXT NOT NULL,
  league_name TEXT NOT NULL,
  account_id TEXT NOT NULL,
  handle TEXT NOT NULL,
  club_name TEXT NOT NULL,
  position INTEGER NOT NULL,
  expected_position INTEGER NOT NULL,
  official_score INTEGER NOT NULL,
  is_champion INTEGER NOT NULL DEFAULT 0,
  finished_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_official_members_account ON official_members(account_id, active);
CREATE INDEX IF NOT EXISTS idx_podium_account ON podium_history(account_id);
CREATE INDEX IF NOT EXISTS idx_podium_score ON podium_history(official_score DESC);
