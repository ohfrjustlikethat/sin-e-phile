# 0059 — Trakt through each person's own Trakt app; sync rules written before code

- **Status:** Accepted 2026-12-25 (ADR-0040: a default taken, reversible; listed in the next report).
- **Date:** 2026-12-25
- **Phase:** 20
- **Amends:** nothing in `SPEC.md`. Follows ADR-0013 and ADR-0027 (no key ever ships) and R-register's Trakt entry.

## Context

Phase 20 asks for two-way Trakt sync with live scrobbling. Trakt's developer guides, re-verified 2026-12-25 as
`docs/SETUP.md` asked (developer.trakt.tv: create-an-app, authentication-oauth, pkce, rate-limiting, status-codes,
user-account-limits):

- Every Trakt app starts as a **Development** app: its owner and up to 16 invited people can sign in; creating one needs
  a verified GitHub account. Anyone else needs **Production** access, which wants a privacy policy, a "not endorsed by
  Trakt" notice and `https://` redirect URIs on a domain the app controls; localhost and custom schemes are refused.
- Apps get **no client secret** by default; sign-in is PKCE or the device flow, with the client id alone.
- Access tokens last **7 days**; a refresh returns a new refresh token and **invalidates the old one at once**.
- Limits for standard apps: POST/PUT/DELETE **1 a second** per user; GET **500 per 5 minutes**. A 429 carries
  `Retry-After`; a 420 is an account limit (list or item counts, read from `GET /users/settings`), which a retry
  will not fix.

The project ships no server and no account the author must keep up (§2, ADR-0040 reserves accounts to the author).

## Decision

- **Each person uses their own Trakt app.** Settings, Sync shows the three steps (create a Development app on Trakt,
  paste its client id, approve a code), with the size of what syncs. No client id ships in the source or the build.
  The person is the app's owner, so a Development app is enough and nothing waits on Trakt's review.
- **Sign-in is the device flow** (`auth.trakt.tv/oauth/device/code`, then polling at Trakt's interval until
  `expires_in`): it needs no redirect URI, which a desktop app without a domain cannot have in Production, and it works
  by pad (the code is shown large; the person approves on their phone).
- **Tokens** are kept per profile beside the other per-profile keys, refreshed before their 7 days are up; the new
  refresh token is written in the same transaction that retires the old one, so a crash between the two cannot leave a
  profile holding a dead token. A refused refresh (`invalid_grant`) signs the profile out and says so.
- **Limits are obeyed, not guessed**: one write a second per profile, `Retry-After` honoured, exponential backoff with
  jitter when it is missing, a 420 shown as Trakt's account limit with the number from `/users/settings`.
- **Sync never blocks the app** (E5): it runs in the background, writes go through a queue kept in the database, and a
  failure leaves the queue for the next attempt with the reason in Settings, Sync.
- **The conflict rules are written first**, in `docs/specs/sync.md`, with a test per rule before the code that obeys
  it (E3): which side wins for ratings, watches, the watchlist and removals, and why nothing is ever lost silently.

## Consequences

- Setting Trakt up takes a person a few minutes on Trakt's site and a GitHub account. Kodi-style "sign in with one
  click" would need a Production app owned by the author, a privacy policy and a domain: an account outside the repo,
  so the author's call (ADR-0040). Offered in the report as an option for Phase 28; nothing in the code assumes either.
- The scrobble threshold is Trakt's to apply; the app sends start, pause and stop with the exact progress and records
  what Trakt answers (`action`: `scrobble` when it counted as watched, `pause` when it kept the place), never assuming.
- Tests use a fake Trakt on 127.0.0.1 (RFC 2606 names for anything else); the real account check is the author's,
  asked in Phase 20's batch.
