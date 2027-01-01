# Changelog

## Unreleased

### Added

- **A plain-link backend** (ledger #4520): `urn:meeting:link:schedule` (id
  `meeting-link-schedule`, bound by `link_space()`) takes the teacher's own join link (`url`) for
  a meeting on any platform beside `topic`, `start`, `duration`, `timezone`, `attendees` and
  `agenda`, and answers the join link, the shareable graph or the JSON envelope. It makes no
  request, reads no secret, stores nothing and declares no capability. The link must be `https`
  with a host, no user name or password, at most 2,048 characters and no control character or
  space; each refusal names `url` and the rule and never repeats the link. `teacher` and the Zoom
  settings are refused by name. A local start needs `timezone`; the answer's start is UTC. The
  graph's event is named `urn:meeting:link:event:<hash of link and UTC start>`; the envelope has
  no `meeting` key. `urn:meeting:id:link-…` answers that a plain link is changed or removed where
  the session holds it.
- **The facade picks the provider**: `provider=zoom` (the default, unchanged for a caller that
  names none) or `provider=link`.

### Changed

- The facade `urn:meeting:schedule` declares `provider` and `url`, and no longer declares
  defaults for the Zoom settings (Zoom still applies them when it is the provider).
- Zoom, through the facade or `urn:meeting:zoom:schedule`, refuses a `url` by name instead of
  ignoring it.

## 0.10.0

- Moved to ikigai-core 0.5.7 (clean reuse on by default), ikigai-http 0.9.0,
  ikigai-conformance 0.16.0, and ikigai-vocab 0.5.7.

### Changed (BREAKING: needs a minor release, not a patch)

- **A meeting is a resource** (ledger #4519): `urn:meeting:id:{m}` (id `meeting-id`), where `{m}`
  is `zoom-<Zoom meeting id>`. Source reads the meeting from Zoom, Sink sends only the changes
  given and answers the meeting Zoom then holds, and Delete cancels it. An unknown or canceled
  meeting is `NotFound`; a malformed `{m}` is an `InvalidArgument` naming `m`. Reads are never
  cached.
- **Meeting settings are arguments**: `waiting_room` (default `true`), `join_before_host`
  (default `false`), `authenticated_join` (default `false`, Zoom's `meeting_authentication`) and
  `auto_recording` (`none`, `local` or `cloud`; default `none`). Before, every meeting was
  created with `join_before_host: true` and `waiting_room: false`, and no argument could change
  that. There is no `captions` argument: Zoom has no per-meeting captions setting.
- **Per-teacher accounts**: `teacher=<t>` acts in teacher `t`'s account, from the keystore
  record `zoom-teacher-<t>`: a Zoom `user_id` the shared Server-to-Server app acts for, or the
  teacher's own user-level OAuth app (client id, client secret, refresh token). The rotated
  refresh token is stored back through the new `SecretReader::store`, whose default refuses.
  `ZoomConfig` gains `teacher_secret_prefix`, so a struct literal without `..Default::default()`
  no longer compiles.
- **Only a meeting's host's account reaches it**: an update, a cancel or a read with
  `teacher=<t>` first reads the account's Zoom user and the meeting, and is `Denied` unless the
  user is the meeting's `host_id`. Two refreshes of one teacher's own-app token are serialized,
  so the second starts from the refresh token the first stored.
- **The host link is sealed to the presenter**: the JSON face carries `start_url` only for a
  caller holding `urn:cap:meeting:host:id:{m}` or, with `teacher=<t>`, `urn:cap:meeting:host:teacher:{t}`
  (root holds both). Before, every caller of the JSON face got it.
- **The graph's subject is the meeting's resource name**: `<urn:meeting:id:zoom-<id>>` in place
  of `<urn:meeting:zoom:<id>>`, and the JSON face gains `meeting`, the same name.
- Every schedule is one scheduled meeting (`type: 2`), never a recurring series.

- Include the provider-returned duration in the shareable calendar graph.

- Validate calendar dates, UTC offsets, and IANA timezones before scheduling. Convert explicit
  instants and unambiguous local times in named zones to UTC, preserving fractional seconds;
  refuse daylight saving gaps and overlaps without an explicit offset.
- Enforce Zoom's duration range of 1–1440 whole minutes; retain the 30-minute default.
- Refuse invalid present arguments instead of treating them as missing or defaulted. An empty
  named agenda wins over piped content.
- Build answers from Zoom's returned topic, duration, and start time; report malformed required
  response fields. Report an absent passcode as JSON null and preserve returned string codes.
- Add hermetic regressions for scheduling contracts and confirm schedule answers are never cached.

## 0.8.0

### Changed (BREAKING: a minor release, not a patch)

- **ikigai-core 0.2 → 0.3.0, ikigai-http 0.5 → 0.6.0** (the scoped content store, ledger #2965).
  Held content is now scoped to whoever delivered it, a principal-less hold is root's, and
  `ContentStore::put`/`put_replay` are root-only. This crate calls neither, so its behavior does
  not change. Core's types and `ikigai_http::HttpTransport` are in `space()`'s signature, so a
  host hands this crate a transport from the ikigai-http 0.6 line on core 0.3; a host still on
  core 0.2 / http 0.5 stays on meeting 0.7. That is the breaking change, and why this is a minor.
- **ikigai-vocab 0.2 → 0.3.0, ikigai-conformance 0.12 → 0.14.0** (dev-dependencies), so the test
  build links one core. The suite is clean on 0.14 with no test changed.

## 0.7.0

### Changed (BREAKING: a minor release, not a patch)

- Replace the shared description id and catalog label `meeting` with `meeting-schedule` for
  `urn:meeting:schedule` and `meeting-zoom-schedule` for `urn:meeting:zoom:schedule`. Each id now
  identifies exactly one endpoint in an arrangement dump. Consumers matching ids, arrangement
  doors, or MCP tool names must adopt the new names. Bound IRIs and scheduling behavior are
  unchanged; both doors continue sharing their configuration and token cache.

## 0.5.0

### Changed (BREAKING: a minor release, not a patch)

- **ikigai-core 0.1.108 → 0.2.0, ikigai-http 0.3.0 → 0.4.0** (the core 0.2.0 sweep, ledger
  #2261). Core 0.2.0 is the streams release; the old `"0.1.108"` pin meant `<0.2.0` under 0.x
  rules. Core's types and `ikigai_http::HttpTransport` are in `space()`'s signature, so a host
  hands this crate a transport from the ikigai-http 0.4 line on core 0.2; a host still on core
  0.1 / http 0.3 cannot. That is the breaking change, and why this is a minor.
- **A Zoom answer's body is read within 1 MiB.** ikigai-http 0.4 makes `HttpResponse::body` an
  owned `HttpBody` the host may stream (`HttpBody::from_reader`) instead of a `Vec<u8>`, so this
  crate now collects it under a bound: a success body past 1 MiB is `Error::OverBudget` (class
  `over-budget`, already declared by the Sink) instead of being buffered whole; a body that fails
  mid-read is ikigai-http's `Timeout`/`Unavailable`. An error answer whose body cannot be read
  keeps its status-table row and says `(body unreadable)` in place of the server's `message`.
- **ikigai-vocab 0.1.108 → 0.2.0, ikigai-conformance 0.10.0 → 0.11.0** (dev-dependencies).
  Conformance 0.11 runs DATATYPES and FAILURES by default; both are clean here with nothing
  waived (`ik:passcode` is an `xsd:string`, `ical:dtstart` is tagged `xsd:dateTime`).

## 0.4.0

### Changed (BREAKING: a minor release, not a patch)

- **ikigai-http 0.2.1 → 0.3.0, ikigai-core 0.1.86 → 0.1.108** (ledger #1546, #1917).
  `ikigai_http::HttpTransport` is in `space()`'s signature, so a host hands this crate a transport
  from the ikigai-http 0.3 line, the same line it serves `urn:http:*` from; a host still on 0.2
  cannot pass its transport to this release. That is the breaking change, and why this is a minor.
- **Zoom's error answers are typed by ikigai-http's one status table** (`ikigai_http::status`)
  instead of this crate's own `>= 400 → Endpoint` rule. What a caller sees, before → after:
  - a `401`/`403` from the token endpoint or the create-meeting call: `Error::Endpoint` →
    **`Error::Refused`** (class `refused`; display `refused: zoom oauth returned 401: …`). It
    was never `Error::Denied` here: `Denied` stays the capability floor's word, for a caller whose
    grant lacks a Zoom host or a credential name.
  - a `429`: `Error::Endpoint` → **`Error::RetryAfter`**, carrying the `Retry-After` delay when the
    header parses (delay-seconds, or an HTTP-date measured on the kernel's clock), so an HTTP edge
    answers 429 with `Retry-After` and a budget-holding overlay can wait.
  - a `502`, and a `503` without a usable `Retry-After`: `Error::Endpoint` →
    **`Error::Unavailable`**; a `408`/`504`: → **`Error::Timeout`**. Both transient, so
    ikigai-throttle's Retry, CircuitBreaker and Failover now engage in front of this module.
  - a `503` with `Retry-After`: → **`Error::RetryAfter`**; a `413`/`414`/`431`: →
    **`Error::OverBudget`**; a `404`/`410`: → **`Error::NotFound`**; a `409`/`412`: →
    **`Error::Conflict`**; a `501`: → **`Error::Unsupported { verb: None, .. }`**.
  - a `500`, every other 5xx and every other 4xx: `Error::Endpoint`, unchanged (class `unknown`:
    an origin's 500 is no promise that a repeat helps).
  - a transport that got no answer: `Error::Endpoint` → **`Error::Timeout`** when its words say it
    timed out, **`Error::Unavailable`** otherwise (ikigai-http reads the words with the URL removed,
    so a host named `timeout.example` cannot type its own refusals).
  The detail text is unchanged in substance: this module's words, the body's `message` kept and
  its echo dropped, every credential scrubbed. A `401` for a CACHED token still drops it and
  tries once more with a fresh one; the second `401` is the `Refused` above, terminal.
- **The Sink declares its failure classes** (`Description::fails`, core 0.1.108): `transient`,
  `retry-after`, `over-budget`, `refused` and `unknown`, with `permanent` and (beside the two
  `requires`) `denied` implied. The action's contract IRI changes with the declaration.
- **ikigai-conformance 0.8.0 → 0.10.0** (dev-dependency): the walk opts into FAILURES
  (`Suite::check_failures`) and two `fails_under` probes hold the Sink to `retry-after` under a
  stub answering `429` and `refused` under one answering `401`.
- **The conformance test's private base64 encoder is gone**: the Basic header it checks for is
  built by `ikigai_http::auth::basic`, the shared RFC 7617 builder (ledger #1857).

## 0.3.1

### Changed

- **The Zoom OAuth call builds its `Authorization: Basic` header with ikigai-http's shared
  builder, `ikigai_http::auth::basic`** (ledger #1857), instead of a hand-rolled base64 encoder.
  The private `base64_encode` and its RFC 4648 test are gone: the shared vectors in ikigai-http
  (which the Python and Deno faces pin too) cover the encoding now. The header bytes for a valid
  client id and secret are unchanged.
- **A `client_id` containing `:` is now refused** (RFC 7617 §2: the first colon separates the user
  id from the password, so such an id cannot be encoded). So is a control character in the client
  id or secret. The refusal happens before any request is sent, and its text names the rule and
  its stable code (`basic-user-id-colon`, `basic-user-id-control`, `basic-password-control`),
  never the id or the secret. Before, such an id was encoded as given, and Zoom would have read
  the wrong id.
- **ikigai-http floor 0.2.0 → 0.2.1**, the release that carries `ikigai_http::auth`. Still the
  0.2 line, so a host's transport passes through unchanged and this is a patch release.

## 0.3.0

### Changed (BREAKING: a minor release, not a patch)

- **ikigai-http 0.1.7 → 0.2.0** (the kebab-case rename, ledger #11). `ikigai_http::HttpTransport`
  is in this crate's public API: `space()` takes an `Arc<dyn HttpTransport>`. A host builds ONE
  transport and hands it both to ikigai-http's `space()` (for `urn:http:get` and its siblings) and
  to this one, so it must name the same ikigai-http line for both. A host on ikigai-http 0.2 cannot
  pass its transport to a meeting built on 0.1, and a host still on 0.1 cannot pass its transport
  to this one. That is a breaking change for consumers, so the release is a minor bump
  (0.2.0 → 0.3.0), not a patch.
- **ikigai-core floor 0.1.47 → 0.1.86.** This crate's own code still compiles against 0.1.47, but
  ikigai-http 0.2.0 pins `ikigai-core = "0.1.86"`, so no graph holding it resolves lower. The new
  floor is checked by a fresh resolve at `=0.1.86` beside `ikigai-http = "=0.2.0"`.
- No old http names were in use here: this crate calls Zoom through the transport and never
  resolves `urn:httpGet`-style IRIs or matches on the renamed ids.

## 0.2.0

### Renamed (BREAKING for anyone matching on ids or MCP tool names)

The endpoint's description id is now a short kebab-case noun, per ikigai-core's naming
conventions (ledger #11). The id is not an IRI, so nothing resolves by it, but it is what the MCP
projection turns into an agent's tool name and what selection, catalog labels and conformance
fixtures key on.

| what | old | new |
| --- | --- | --- |
| `Description::id` | `urn:meeting:zoom:schedule` | `meeting` |
| catalog label (`Endpoint::name`) | `meeting` | `meeting` (unchanged; it now equals the id) |
| bound IRIs | `urn:meeting:schedule`, `urn:meeting:zoom:schedule` | unchanged |

`ikigai-conformance`'s `NAMES` check now runs over this module and is clean.

### Added

- `attendees`: who the meeting is for, sent to Zoom as the meeting's invitees and stated as
  `ical:attendee <mailto:…>` in the Turtle face.
- The Server-to-Server token is cached in-process until a minute before its `expires_in`.

## 0.1.2

- The Zoom account id is sent in the token request's form body, not its URL query.
- ikigai-core floor back to the library's true minimum.

## 0.1.1

- Adopt ikigai-conformance: typed inputs, declared capabilities gated first, `content`, scrubbed
  errors.

## 0.1.0

- First release: `urn:meeting:schedule` (facade) and `urn:meeting:zoom:schedule` (Zoom backend).
