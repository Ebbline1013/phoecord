# Discord's own bugs we work around

Each workaround is marked in the code with a `// DISCORD-BUG:` comment that says what Discord does wrong and when to remove it. When Discord fixes one, the workaround goes: delete the code, its comment and its row here.

| Workaround | Code | Discord's bug | How to see it is fixed |
|:---|:---|:---|:---|
| RichPresenceBridge | `crates/phoecord-plugins/src/rich_presence_bridge.rs`, `crates/phoecord-loader/src/rpc_endpoint.rs` | The native client serves the local RPC endpoint (`discord-ipc-N`) and accepts apps, but the activity an app sets with `SET_ACTIVITY` does not show on the profile | With the plugin off, a game or app with Rich Presence shows its activity on your profile |
