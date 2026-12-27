-- Whoever publishes. Palm makes the key and keeps it on the user's PC; only its hash is here.
CREATE TABLE IF NOT EXISTS creators (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  key TEXT NOT NULL UNIQUE, -- SHA-256 of the creator's key
  name TEXT NOT NULL,
  low TEXT NOT NULL UNIQUE, -- the name without case and separators, so no two look the same
  at TEXT NOT NULL,
  blocked INTEGER NOT NULL DEFAULT 0
);

-- What the list shows. The mods are in the newest version.
CREATE TABLE IF NOT EXISTS packs (
  id TEXT PRIMARY KEY,
  creator INTEGER NOT NULL,
  name TEXT NOT NULL,
  low TEXT NOT NULL,
  about TEXT NOT NULL,
  kind TEXT NOT NULL, -- specific, custom or universal
  runner TEXT NOT NULL, -- the runner's name; empty for universal
  link TEXT NOT NULL, -- where to get a custom runner; empty otherwise
  intensity TEXT NOT NULL,
  version INTEGER NOT NULL,
  created TEXT NOT NULL,
  updated TEXT NOT NULL,
  mods INTEGER NOT NULL,
  programs INTEGER NOT NULL, -- mods in it that come with a program, as its creator's Palm found
  faces TEXT NOT NULL, -- the first mods' ids, for the picture
  UNIQUE (creator, low)
);
CREATE INDEX IF NOT EXISTS packs_updated ON packs (updated);

-- Every version ever published, so changes can be followed. The highest one is what gets installed.
CREATE TABLE IF NOT EXISTS versions (
  pack TEXT NOT NULL,
  version INTEGER NOT NULL,
  at TEXT NOT NULL,
  note TEXT NOT NULL,
  changes TEXT NOT NULL, -- JSON: added, removed, changed, info
  mods TEXT NOT NULL, -- JSON
  PRIMARY KEY (pack, version)
);

-- Who starred which modpack or mod.
CREATE TABLE IF NOT EXISTS stars (
  target TEXT NOT NULL, -- a modpack's id or a mod's uid
  who TEXT NOT NULL, -- SHA-256 of "star " and the key
  PRIMARY KEY (target, who)
) WITHOUT ROWID;

-- Which Palms are open. The number is made up anew at every start of Palm, and a row is gone minutes after its last sign.
CREATE TABLE IF NOT EXISTS here (
  who TEXT PRIMARY KEY,
  at INTEGER NOT NULL
) WITHOUT ROWID;

-- How many stars each has, so that a list need not count them.
CREATE TABLE IF NOT EXISTS counts (
  target TEXT PRIMARY KEY,
  n INTEGER NOT NULL
) WITHOUT ROWID;
