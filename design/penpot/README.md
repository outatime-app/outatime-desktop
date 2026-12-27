# Local Penpot for the redesign

Self-hosted Penpot 2.20.0 with its bundled MCP server, reachable only from this machine.

| What | URL |
| --- | --- |
| Penpot | http://localhost:9001 |
| MCP endpoint | http://localhost:9001/mcp/stream |
| Mailpit (outgoing mail) | http://localhost:8025 |

## Start and stop

Copy `.env.example` to `.env` and set `PENPOT_SECRET_KEY` (first time only), then from this folder:

```powershell
docker compose up -d
```

```powershell
docker compose down
```

Designs live in the Docker volumes `outatime-penpot_penpot_postgres_v15` and
`outatime-penpot_penpot_assets`. `down` keeps them; `down -v` deletes them.
Keep `.env` if you remove this worktree: the volumes outlive it.

## Connect Claude Code (once)

1. Register an account at http://localhost:9001.
2. Your account → Integrations → MCP Server: enable it and generate the key (shown once).
3. In your own terminal, so the key stays out of chats and the repository:

   ```powershell
   claude mcp add --scope user --transport http penpot "http://localhost:9001/mcp/stream?userToken=YOUR_KEY"
   ```

4. Start a new Claude Code session.
5. In Penpot, open a design file and choose MCP → Connect. Keep that tab open and active
   while Claude is working.

To check the link, ask Claude to list the pages of the open file. A "connected" MCP status
alone does not prove it: the server also accepts clients without a key. Note that
`claude mcp list` prints the server URL, key included.

OAuth sign-in is not used: Penpot requires HTTPS for it.
