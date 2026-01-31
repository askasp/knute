# knute

A terminal-based personal knowledge base with event sourcing.

Knute (Norwegian for "knot") is a linked node system supporting notes, tasks, blog posts, projects, and comments - all linkable via `[[wiki-style]]` references.

## Features

- Event-sourced architecture with RocksDB
- Unified Node model with multiple types (Note, Task, BlogPost, Project, Comment)
- Wiki-style `[[uuid]]` linking between nodes
- Terminal dashboard (TUI) for browsing and managing nodes
- HTTP API with OpenAPI/Swagger documentation
- Unix socket for dashboard communication

## Running

```bash
# Start the server
cargo run

# In another terminal, start the dashboard
cargo run --bin dashboard
```

The HTTP API will be available at `http://localhost:5000` with Swagger UI at `/docs`.
