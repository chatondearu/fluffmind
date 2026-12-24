---
title: "fix(server): close the minor review findings of the public link"
status: backlog
priority: P2
updated: 2026-12-24
---

## Goal

Close the three minor findings left from the review of PR #418 ([[html-pages-share]]).

1. **Guide.** `apps/docs/guide/public-links.md` says pointing a vault at another folder ends its
   links. They are only refused while the vault is elsewhere (`page_links.rs` compares the
   stored folder): pointed back, they work again.
2. **Public access: crash recovery.** A folder move finished at vault open by `recover_move`
   (`vault.rs`) does not revoke the links under the folder. Decision Q2 says an app move, rename
   or delete revokes them.
3. **Test.** `head_on_a_view_answers_as_get_does_without_the_page`
   (`crates/fluffmind-server/tests/page_links.rs`) would also pass without the fix it covers
   (HEAD does not read the page).

## Acceptance

- [ ] The guide and the behaviour agree on a vault pointed back at its former folder.
- [ ] After a folder move finished by crash recovery, no link under the old folder is left, and a
      test covers it.
- [ ] The HEAD test fails when HEAD on a view id reads the page.
