# Gateway fixtures (historical)

**Kept as history; nothing reads these files any more.** They are decoded Discord
Gateway events, scrubbed so none of them carry real data, recorded on 2026-11-26 and
2026-12-01 (task 2.1.10) for the tests of the proxy and the plugin engine. Both were
removed with the plugin system: PhoeCord no longer sits in the client's traffic, has
no gateway codec and no recorder (`phoecord dev record-fixtures` is gone), so no test
or script in this tree loads a fixture here. They stay only as a record of what the
Gateway events of that time looked like, in the shape the scrubber left them.

| Folder | Events | Recorded |
|:---|:---|:---|
| `phoenix/` | `HELLO`, `READY`, `MESSAGE_CREATE`, `GUILD_CREATE`, `MESSAGE_UPDATE`, `MESSAGE_DELETE`, `PRESENCE_UPDATE` | 2026-11-26 and 2026-12-01, Phoenix `0.1.0.2208`, `encoding=json`, `zstd-stream` |
| `electron/etf/` | the seven events above | 2026-12-01, Discord Stable `1.0.9270`, `encoding=etf`, `zstd-stream` |

Each file is one decoded event as JSON (`{"op": 0, "t": "MESSAGE_CREATE", "s": ...,
"d": {...}}`), named `<EVENT_NAME>.json`. The `etf` fixtures are decoded JSON: ids are
integers there and strings in `json`. Both `MESSAGE_UPDATE` samples have no edit time.
The raw recordings were deleted after scrubbing; `scripts/scrub_fixture.py` is the
scrubber that produced these files and is kept with them.

Do not add new fixtures here: there is no recorder left to make them with, and no
consumer for them. A captured session carries the account token; see `SECURITY.md`
and `docs/TERMS.md` before recording anything by other means.
