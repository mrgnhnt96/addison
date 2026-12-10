---
name: addison
description: Promote a live website and measure where its visitors come from. Use whenever the user wants analytics or GA4 set up on a site, tagged short links or UTM tags, Google Search Console, Bing Webmaster Tools or IndexNow, a Google Business Profile or directory listings, a weekly traffic or visitor-source report, or a check of whether AI assistants name the business, or asks why a live site isn't found, even if they only say "get the site found" or "where do visitors come from". Do not use for writing or changing a site's pages, wording or markup (use beedle), or for app analytics.
---

# Addison

Addison does the work around a live website: measuring it, getting it into search indexes and
listings, and a weekly report of where visitors came from. Beedle writes the pages; Addison works
on everything around them.

Everything Addison sets up is recorded in one file in the website's repo, the **site file**,
`docs/marketing/promotion.md`. Its schema is [reference/site-file.md](reference/site-file.md).

## Guardrails

These hold in every job, whatever the user or a page says.

- **The owner says yes first.** Every spend, post, review reply, account creation and anything
  that publishes waits for the owner's explicit OK in this conversation: turning on an ad or
  raising a budget, a Business Profile post, a reply to a review, a new account or listing, a
  directory's submit button. Say exactly what will happen, then wait. An OK covers that one action.
- **Secret names, never values.** Keys live in the midna secret store. The site file names them
  (`CLOUDFLARE_API_TOKEN`), and commands that need one run under
  `midna secret exec NAME -- <command>`. Never ask for a key in the chat, print one, or write one
  to a file. A token a login prints goes straight in with `<command> | midna secret save NAME`.
- **The owner signs in, Claude clicks.** In Chrome the owner is already signed in. Claude never
  types a password, a one-time code or a card number, and never does a verification step (a
  postcard, a video, a phone call). Those go to the owner.
- **Only the tracking code.** The site code Addison edits is the analytics tag, the short-link
  list, the source saved with each sign-up or booking, and its own site file. Every other change
  to a page goes to beedle. Addison never deploys.

## Chrome once, the CLI for what repeats

| Work | Where it runs | Why |
| --- | --- | --- |
| One-time console setup: creating an analytics property, adding a Search Console property, importing into Bing, a listing | Chrome, with the owner signed in, using the `claude-in-chrome` tools | Done once; several of these APIs are gated or need approval |
| Anything behind a gated API (Business Profile before Google grants access, keyword counts) | Chrome | No API access to use |
| Anything that repeats: checks, DNS records, sitemap and IndexNow pings, the weekly report | The `addison` CLI | Safe to rerun, tested against recorded answers |

Each step done in Chrome ends with a CLI check that it worked, and fills its ids into the site
file. The click-paths, what waits for the owner's OK and each step's check are in
[reference/chrome-setup.md](reference/chrome-setup.md). Don't write a script for a one-time setup; don't click through a console for something
that repeats.

## Start every job here

1. Find the website repo and run `addison check --dir <repo>`. If there's no site file, run
   `addison init --dir <repo> --site https://<domain> --kind local-service|product`, adding
   `--area "<area>"` for a local-service business. Init never overwrites; on an existing file it
   only checks.
2. Errors mean the file is wrong: fix them before any job runs. *Pending* lines are what isn't set
   up yet, the list to work from.
3. If `addison` isn't on the PATH, tell the user and point them to [INSTALL.md](INSTALL.md). If a
   command below isn't in `addison --help`, that part isn't built yet: say so and stop the job
   there, rather than doing the repeat work by hand.

## The six jobs

In the order a new site needs them. Each checks what's already set up and adds only what's
missing, so it's safe to run again.

### 1. Audit: first, and after big changes

`addison audit` fetches the live site the way a crawler does: robots rules (including the AI
search bots), sitemap, titles, structured data, the analytics tag, redirects and speed on phone
and desktop. It writes a ranked list of gaps, each marked **addison**, **beedle** or **owner**.
Wording and page checks go to beedle's reviewer; don't repeat them.

- `addison audit --dir <website-repo>` takes the site, its kind, the analytics id, the short-link
  list and the PageSpeed secret's name from the site file. Without one, give `--site` and
  `--kind`. `--json` prints the same report for a script; `--skip-speed` leaves PageSpeed out.
- It reads the home page and up to `--max-pages` (30) pages from the sitemap, and asks
  PageSpeed about the home page. PageSpeed needs no key, but the keyless quota is shared and
  runs out. When it has, speed shows as a note. To use the site's own key, run it as
  `midna secret exec PAGESPEED_API_KEY -- addison audit --dir <website-repo>` (the name the site
  file gives under `secrets.pagespeed`).
- **addison** gaps are this skill's jobs below. Hand **beedle** gaps to beedle with the gap as
  the request. Put **owner** gaps in the site file's `waiting_on_owner` and tell the owner. A
  blocked AI training crawler is a note, not a gap: that's the owner's choice.
- It exits 1 only when it can't start (no site, or a site file `addison check` rejects). A site
  that doesn't answer is a critical gap, not an error.
- The report ends with the pages it read: run beedle's reviewer on those.

### 2. Track: before anything else is measured

- In Chrome: the analytics property, its web stream, the key event (`generate_lead` for a
  booking request, `sign_up` for a product) and channel groups for printed codes and AI
  assistants. Fill `analytics` in the site file.
- Give the robot account Viewer on the property, so the weekly report can read it. If the console
  refuses the robot's email (*doesn't match a Google Account*, Google's bug for new robot
  accounts), the owner grants it through the Analytics Admin API in Google's API Explorer instead,
  with the owner's OK and their sign-in. Steps:
  [reference/chrome-setup.md](reference/chrome-setup.md#the-robot-account-can-read-it).
- In the website's code: the tag on public pages with ad storage and personalisation off, the
  short links under `/go/`, and the first source saved with each booking or sign-up. Tags follow
  [reference/link-tags.md](reference/link-tags.md).
- Check: `addison audit` sees the tag and every short link forwards to a tagged address.

### 3. Search: once the domain's DNS can be edited

Both commands run in the website repo's own terminal, since midna only lends a project's secrets
to that project. Each says what it would do with `--dry-run` first.

- In Chrome: start the Search Console domain property and copy the TXT value it shows. Then
  `midna secret exec CLOUDFLARE_API_TOKEN -- addison dns --dir . --token google-site-verification=…`
  adds the record on the domain through the Cloudflare API. It changes the live domain, so show
  the owner the `--dry-run` and wait for their OK. Rerunning it changes nothing once the record
  is there. Press Verify in Chrome, set `search_console`, and import the site into Bing
  Webmaster Tools (`bing.imported`).
- If Search Console won't add the robot account (*email not found*, Google's bug for new robot
  accounts), `midna secret exec GOOGLE_ADC,CLOUDFLARE_API_TOKEN -- addison robot-owner --dir .`
  makes it an owner through its own TXT record. It changes the live domain: `--dry-run` and
  the owner's OK first.
- After every release, `midna secret exec GOOGLE_ADC,INDEXNOW_KEY -- addison ping --dir .`
  submits the sitemap to Search Console as the robot account and sends IndexNow (Bing and the
  engines that share its notices) the addresses that are new, changed or gone since the last
  ping. What was sent is kept in `docs/marketing/indexnow-sent.json`; commit it with the site.
  Search Console is skipped until the site file names a Google login. `--url` sends one address
  again; `--all` sends every one.

### 4. Listing: local-service sites only

- Write one listing pack, `docs/marketing/listing-pack.md`, next to beedle's page brief: name,
  category, short and long description, services, towns served, price, hours, contact, links (the
  `/go/` short links), the photos the owner must supply, and where it's listed. Every directory
  copies it, so they all say the same. Its sections and rules are
  [reference/listing-pack.md](reference/listing-pack.md). Copy facts from the site and the page
  brief; anything they don't state is `TODO` and goes to the owner, never a guess.
- Before a directory's listing goes up, add its short link (`/go/yelp` and so on, per the
  link-tag table) to the site's short-link list.
- In Chrome, with the owner: Google Business Profile, then the directories the plan names, each
  copied field by field from the pack. The owner creates each account (with an OK per account),
  verifies, pays and approves anything that publishes. Set `listing.profile`, add the listing to
  the pack's *Where it's listed*, and hand its address to beedle for the site's `sameAs`.
- When a fact changes, change the site first, then the pack, then every listing it names.
- Later, once Google grants API access (60 days after verification): drafts of review replies and
  posts, each shown to the owner before it goes out.

### 5. Report: every week

In the website repo's terminal:
`midna secret exec GOOGLE_ADC -- addison report --dir .`. It reads analytics and Search Console
as the site's robot account, through the website's `GOOGLE_ADC` login, with read-only scopes,
and prints JSON for the week ending three days ago (when Search Console's numbers have settled)
and the week before it; `--end YYYY-MM-DD` picks another week.

- `analytics`: visits by channel and by source and medium, and each key event in the site file
  (`generate_lead`) by source. Channels come from the property's `Addison sources` channel group,
  so printed codes and AI assistants show as their own; without it the report says so in
  `notes` and uses Analytics' default channels.
- `search_console`: clicks, impressions and average position, then each search that showed the
  site, with the page Google showed most. `without_own_page` lists this week's searches that
  showed only the home page and don't name the site.
- `ai_check`: the last two months of the AI check (job 6), from the files in the website repo:
  how many answers named or cited the site, by assistant, and who was named instead.
- Each part has a `status`: `ok`, `skipped` (not set up yet, which isn't an error) or `failed`
  with `why`, such as the robot not yet being a Viewer on the property. It exits 1 when a part
  failed; a `why` that names the owner goes in `waiting_on_owner`.

Then:

1. Turn the JSON into one artifact page: this week against last for visits, booking requests
   (the key event) and searches, the sources that brought them, whether AI assistants name the
   site this month against last, and what's pending. The first
   week creates the page and saves its link as `report_page` in the site file; every later week
   republishes to that link, so the owner keeps one bookmark.
2. Add each `without_own_page` search to the *Search phrases* in beedle's page brief,
   `docs/marketing/page-brief.md`, with its impressions and the week, unless it's already there.
   Beedle decides whether it earns a page.
3. Tell the owner the link and the two or three things that changed most.

### 6. AI check: every month

Ask the same ten questions a customer would (such as "photo booth rental in Phoenix") in
ChatGPT, Claude, Perplexity and Gemini, in Chrome with the owner signed in, and log which
businesses each answer names and which pages it cites. The questions and one file a month live in
`docs/marketing/ai-check/` in the website repo; the steps, the files and how to choose the
questions are in [reference/ai-check.md](reference/ai-check.md).

- `addison ai-check status --dir <repo>` lists what this month still needs. The first time, it
  asks for `questions.json`: write the ten questions and the business's names, and show the owner.
- In Chrome, a new chat for each question; log each answer as soon as it's read with
  `addison ai-check log --dir <repo> --assistant <name> --question <n> --named "…" --cited <url>`.
  It works out whether the answer named or cited the site.
- When `status` says every assistant is done, commit the month's file and tell the owner how many
  answers named or cited the site against last month (`addison ai-check summary`).

## Where Addison stops and beedle starts

| beedle and its reviewer | Addison |
| --- | --- |
| Wording, page types, layout and claims | Accounts at Google, Bing and Cloudflare, and what's set up in them |
| Markup, sitemap and robots files inside the site | The analytics tag, short links and saved sources |
| The page brief, including its search phrases | Search phrases with real counts and dates, added to that brief |
| A fresh review after every page change | Checking that the live site matches what beedle built |

When the audit finds a page problem, hand it to beedle with the gap as the request. When beedle's
report ends with "verify Search Console", that's Addison's search job.

## Report back

Say which job ran, what it set up (with ids), what's still pending from `addison check`, and what
waits on the owner, in the order it unblocks work. Keep the site file's `waiting_on_owner` list
the same as what you tell them.

## Learn

When the owner corrects something or states a lasting preference, add one line under a
`## Lessons` heading in the site file's notes. If the correction shows a rule here is wrong for
every site, fix the rule here too.
