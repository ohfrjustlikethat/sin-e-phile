# 0069 — Where else a title can be watched

- **Status:** Accepted 2026-12-27 (ADR-0040: decided and recorded, not waited on).
- **Date:** 2026-12-27
- **Phase:** between 26 and 27

## Context

A film released this month is in the catalogue within a day (`docs/specs/catalogue-freshness.md`: 20,919 titles and 2,953
episodes added by one refresh on 2026-12-27, in 126 seconds). Its page then said only that nothing set up could play it.
A service the person may already pay for often shows it, and nothing told them.

## Decision

1. A title's page has **Where to watch**: the services showing it in the country set in Windows, and on what terms. Each
   opens in the browser. It is never a stream, never ranked, never downloaded.
2. **TMDB says**, asked with the profile's own key (ADR-0027) when the page is opened. The list is JustWatch's and is shown
   as theirs. Without a key the section is not there.
3. **A person's own Stremio add-on may say too**: a stream with an `externalUrl` was left out (ADR-0047) and is now read as
   a page to open. Only `https` addresses: any other scheme could make Windows start a program. An answer is kept for an
   hour, so that an add-on is not asked twice for one page of the app.
4. The app names no service and no add-on anywhere (SPEC.md 2.1). Everything shown is what TMDB or an add-on answered.

## Options not taken

- **The add-on Stremio publishes for this**: its answers say they are for clients Stremio authorised in writing. We are
  not one, so it is neither built in nor recommended.
- **JustWatch directly**: no open interface, and its terms keep it for partners.

## Consequences

- TMDB gives one page for all of a title's services, so each line opens the same page, which leads to each service.
- Two more requests to TMDB when a page is opened, for a profile with a key.
