// SQLite in DATA_DIR (/data in the container, .data/ when developing).
// node:sqlite is built into Node: no native module to compile.
import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";

const dataDir = process.env.DATA_DIR ?? ".data";
mkdirSync(dataDir, { recursive: true });

export const db = new DatabaseSync(join(dataDir, "app.db"));
db.exec("PRAGMA journal_mode = WAL");

// Schema changes: add a new statement; never edit or drop old ones once
// they've run against real data.
db.exec(`
  CREATE TABLE IF NOT EXISTS visits (
    id INTEGER PRIMARY KEY,
    at TEXT NOT NULL
  );
`);
