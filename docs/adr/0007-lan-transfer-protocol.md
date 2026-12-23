# ADR 0007: LAN Transfer Protocol

- Status: Accepted. Framing, port and resume rule: owner, 2026-12-22, `QUESTIONS.md` Q-019. The **Stream** paragraph is an autonomous decision (2026-12-23, `AUTONOMOUS_MODE.md` §3): Q-019 speaks of a package's one size and hash, a package is a folder, and one stream keeps the approved messages as they are. Framing and one-stream transfer implemented 2026-12-23 in `src/infrastructure/networking/transfer.rs`.
- Date: 2026-12-23

## Context

`SPEC.md` names LAN, Wi-Fi and Direct PC-to-PC transfer with pause and resume, and `SECURITY.md` requires protocol messages to be validated, but no document specifies a protocol. The pinned, mutual TLS 1.3 channel and pairing exist.

## Decision

**Channel.** The pinned TLS 1.3 channel (`secure_channel`). Only a paired device connects. The sender is the TLS client.

**Frame.** A 4-byte big-endian body length, a 1-byte type, the body. The length does not count the type byte and is checked before the body is read.

| Type | Frame | From | Body |
|---|---|---|---|
| 1 | offer | sender | `{"version":1,"name":…,"size":…,"sha256":…}` |
| 2 | accept | receiver | `{"offset":…}` |
| 3 | refuse | receiver | `{"reason":"version"\|"name"\|"too_large"\|"busy"}` |
| 4 | data | sender | 1 byte to 1 MiB of the stream |
| 5 | done | sender | `{}` |
| 6 | result | receiver | `{"ok":true\|false}` |

Control bodies are JSON of at most 4 KiB with no unknown fields. An unknown type, an oversized or empty data frame, or a frame out of order ends the session.

**Version.** The receiver reads `version` first and refuses another one, whatever else the offer holds.

**Order.** offer → accept or refuse → data… → done → result. The sender sends no data before `accept`: a TLS 1.3 client finishes its handshake before the server has checked its certificate. Only `result` with `ok` true means the transfer happened; a closed connection does not.

**Stream.** The protocol moves one byte stream with one size and one SHA-256. A package is a folder, so it travels as one stream: a size-capped table of its files (path and size) followed by their contents in that order. The receiver unpacks into a staging folder in the package store, validates it, and renames it to a new `<name>.mxpkg`, never over an existing one. When a `<name>.mxpkg` (numbered or not) already holds every one of those files byte for byte, that folder is the result and nothing is added (autonomous decision, 2026-12-23). Built 2026-12-23 in `src/migration/packages/store/stream.rs`: the table is a 4-byte big-endian length and `[path, size]` pairs in JSON; the files are the manifest, its checksum, the salt file when there is one, then the entries. Unpacking takes every path from the verified manifest and only compares the table with it. Only what the manifest names travels. Encrypted entries are authenticated when opened with the passphrase, not on arrival.

**Resume.** The receiver writes to `<sha256>.part`, named from the validated digest and never from the peer's name. On a repeated offer it answers with the length it holds; the whole file, those bytes included, is hashed once it is complete. A stream whose hash does not match is deleted, so a retry starts clean. It flushes to disk and renames to `<sha256>.stream` before answering `ok`. An offer of a stream already held whole, as after a lost `result`, is checked and answered without sending it again.

**Time limits.** One deadline for the handshake and the offer; after that, an idle limit per read and write, since a large package takes as long as it takes. The sender's wait for the result grows with the size, because the receiver reads the whole file back first.

**Listener** (`transfer/listener.rs`, built 2026-12-23; nothing starts it yet). The destination listens on port 47823 only while the user has chosen to receive, accepts paired fingerprints only, one transfer at a time. A received package is never restored without the usual approval.

**What the listener must do.**

- `ok` means the stream arrived, not that it was unpacked. The source does not report a migration complete because of it, and the destination reports an unpack failure itself.
- Built 2026-12-23: the listener runs the caller's step on each received stream while it still holds `busy`, and `use_cases::unpack_received` unpacks it and then removes the stream. Whoever starts the listener joins the two and shows the failure.
- Dropping the listener waits for the caller's step, which the cancel flag does not reach: whoever starts it must not drop it on the UI thread.
- A refused stream is kept, so a retry need not move it again; one that is malformed or over the limits fails every time and stays, readable. Decide that with the abandoned files.
- Encrypted entries are not checked on arrival: list such a package as Unverified, never Valid.
- Delete `.stream` only after unpacking succeeds (done), and decide when abandoned `.part`, `.stream` and `.incoming` items are removed: all can hold unencrypted entries.
- `room` covers the stream and the unpacked folder together.
- Done in the listener: one at a time; stop and a new trusted list cut open sessions. The receiving socket is polled for this, because Windows leaves a blocked read waiting through a `shutdown` from another thread.
- Call `set_config` after every removal. It cuts every open session, so a pairing made during a transfer must add the device without cutting, which the listener cannot do yet.
- Read the free space for each offer (done: the listener asks with `busy` held, and takes a transfer only when the rest of the stream and its whole unpacked copy fit).
- A lost `result` makes no second package (done, 2026-12-23): once unpacked, `.stream` is gone, so the sender sends everything again and the unpacked copy is recognized by its bytes, not by a remembered digest or the manifest, which lists an encrypted entry by its plaintext. Moving it all again remains, and the resend must pass the room check, about twice the stream's size beside the copy already there: on a nearly full disk the receiver answers `too_large` for a package that did arrive. Whoever words that refusal says it may already be there.
- A pause no longer counts once all data is sent (done): the sender stops watching the flag before `done`, so it may still wait as long as the result takes. Whoever wires this must not make the UI or the app's exit wait for it.
- Hold `busy` until unpacking ends and `.stream` is deleted (done): an offer of the same package would rename the file being read.
- Timed 2026-12-23, 1 GiB over loopback in a release build (`a_large_loopback_transfer`): the polled socket's pauses held it to 32 MiB/s; yielding for 1 ms before the first pause gives about 220 MiB/s, both ends' hashing included. Not yet timed between two computers. While data moves, each side may use close to a whole CPU core, even on a slow link: measure that too, and if it is too much, wait on the socket instead of polling.
- Pause on the sending side (done): `send` takes a cancel flag and returns `Paused`; sending again resumes. After the last data it is ignored.
- The receiving side words its own refusals: the messages of `TransferError` speak of the other PC.

## Consequences

- No new crate.
- Only the sensitive entries of a package are encrypted (`SECURITY.md` §6.1). TLS protects the rest on the wire; on disk the received stream holds it as readably as the package folder on the source already does.
- Not built yet: the listener's control (Q-025), bandwidth limit.
