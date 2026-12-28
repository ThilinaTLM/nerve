# Codebase architecture

Nerve is a Rust server with native and browser clients. The server owns the home, the agent runtime and everything on disk; clients speak Protocol v1 to it. Node runs only what has no Rust form: the model library ([pi-ai](https://github.com/earendil-works/pi)) in a sidecar process, and the migrator of old homes.

```mermaid
flowchart TB
  subgraph Shared
    compat[nerve-compat] --> contracts[nerve-contracts]
    contracts --> protocol[nerve-protocol]
    storage[nerve-storage]
  end
  subgraph Backend
    system["files, git, media, net, process, sandbox"]
    core[nerve-core]
    config[nerve-config]
    pi[nerve-pi]
    tools[nerve-tools]
    extensions[nerve-extensions]
    workspace[nerve-workspace]
  end
  Shared --> Backend
  Backend --> server[nerve-server]
  protocol --> client[nerve-client]
  client --> app[nerve-app]
  ui[nerve-ui] --> app
  app --> desktop[nerve-desktop]
  app --> web[nerve-web]
  app --> android[nerve-android]
```

Arrows mean “is used by”. Backend crates reach each other mostly through traits that `nerve-server` implements in `src/adapters/`, so each can be built and tested alone. The exact allowed edges are in the [crate graph policy](../../crates/xtask/src/policies/crate_graph.rs), which `cargo xtask check policies` enforces.

| Crate                                                           | Responsibility                                                                                                         |
| --------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------- |
| `nerve-compat`                                                  | Behaviour that must match JavaScript, for stored data and text that is compared                                        |
| `nerve-contracts`, `-derive`                                    | Wire, domain and stored shapes, the source of truth for Protocol v1                                                    |
| `nerve-protocol`                                                | Codec, sessions, dispatch, subscriptions and ports, transport neutral                                                  |
| `nerve-storage`                                                 | The home: layout, locks, atomic files, secrets, database, SQL upgrades and the run of the migrator                     |
| `nerve-files`, `-git`, `-media`, `-net`, `-process`, `-sandbox` | Project files and search; Git; images, archives and speech; guarded network access; contained child processes; QuickJS |
| `nerve-core`                                                    | Conversations and the agent runtime                                                                                    |
| `nerve-config`                                                  | Scoped settings, profiles, trust, permissions, skills, system prompt                                                   |
| `nerve-pi`                                                      | The pi-ai sidecar, credentials and accounts                                                                            |
| `nerve-tools`                                                   | Tool catalog, permission policy, execution, result projection                                                          |
| `nerve-extensions`                                              | Extensions, MCP and `quick_script`                                                                                     |
| `nerve-workspace`                                               | The services behind the workbench panels                                                                               |
| `nerve-server`                                                  | The daemon: HTTP and WebSocket, access, lifecycle, composition                                                         |
| `nerve-log`                                                     | How every program logs: line format, filter, record shape                                                              |
| `nerve-client`                                                  | Protocol client and daemon discovery                                                                                   |
| `nerve-ui`, `nerve-app`                                         | Design system; client models, views and shell                                                                          |
| `nerve-desktop`, `nerve-web`, `nerve-web-serve`                 | Desktop program; browser build; the program that serves it                                                             |
| `nerve-android`                                                 | Android app, an APK on the GitHub release                                                                              |
| `nerve-lab`                                                     | UI mocks during development, never shipped                                                                             |
| `xtask`                                                         | Every repository command                                                                                               |

JavaScript lives beside the crate that uses it: `nerve-pi/sidecar`, `nerve-storage/migrator`, `nerve-extensions/js` and `nerve-tools/compat`. Outside `crates/`: `packages/` holds only what is published to npm (the `npx` launchers and what extension authors use); `tools/` holds the Python scripts that generate committed icons and fonts; `assets/` holds files compiled into or packed with the programs.
