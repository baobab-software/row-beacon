# RowBeacon

RowBeacon is a desktop SQL client in development. It’s designed for developers who need to connect to a database, find the right tables, and inspect data without switching between tools.

## How it’s designed to work

1. **Connect.** Choose a database engine and test the connection from the desktop app.
2. **Explore.** Browse schemas, tables, views, and relationships. Preview rows to see what a table contains.
3. **Query.** Write or review SQL in the editor, run it when you’re ready, and inspect the results in a grid.

The interface runs inside a Tauri webview. A local Rust backend handles database connections and queries, so the app doesn’t need a separate API server.

## What works today

The project is a Tauri starter app with a React and TypeScript webview and a Rust backend. Database connections, schema browsing, query execution, conversion, and AI assistance are not implemented yet.

## Planned database support

MySQL, MariaDB, PostgreSQL, SQLite, and Microsoft SQL Server. None are connected in the starter app yet. MongoDB is out of scope.

## Roadmap

1. **Connect to databases.** Build the connection flow and add adapters for the planned SQL engines in stages. Save connection profiles and store credentials in the operating system’s credential store.
2. **Browse databases.** Explore schemas, tables, views, columns, and relationships. Preview rows without loading an entire table.
3. **Query data.** Write and run SQL in an editor and inspect the results in a grid. Start with a read-only database role, query timeouts, and bounded results.
4. **Add Assist.** Ask a question in plain English and get proposed SQL with an explanation of the tables and joins it uses. Review it in the editor before running it. The agent won’t execute queries itself.
5. **Add database conversion.** For explicitly supported source and destination pairs, preview schema and type mappings, flag unsupported objects, and validate the copied data before switching over. Keep the source unchanged. Cross-engine conversion is planned, not a one-click feature.

## Project layout

- `src/`: React and TypeScript interface, rendered in the Tauri webview.
- `src-tauri/`: Rust backend and desktop configuration. The UI calls Rust through Tauri commands; no separate API server is needed.

## Run the starter locally

Install Node.js, Rust, and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your operating system, then run:

```sh
npm install
npm run tauri dev
```
