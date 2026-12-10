# Chrome setup

The one-time console work Addison does in Chrome, with the owner signed in: the analytics
property, Search Console, Bing Webmaster Tools, the Google Business Profile and Keyword Planner
counts. Each step says where to click, what waits for the owner's OK, what to write in the site
file, and the check to run afterwards. Do the steps in the order below; the table says what
each one needs first.

Contents: [Working in Chrome](#working-in-chrome) ·
[Order and checks](#order-and-checks-at-a-glance) · [1. Analytics](#1-analytics-ga4) ·
[2. Search Console](#2-search-console) · [3. Bing](#3-bing-webmaster-tools) ·
[4. Business Profile](#4-business-profile) ·
[5. Keyword Planner](#5-keyword-planner-search-counts) · [When it's done](#when-its-done)

Consoles move their buttons around. The labels here were read from Google's and Bing's help
pages in December 2026. When a page doesn't match, find the button by the words on it, and if
it's not there, stop and ask the owner rather than guessing. Fix this file once the new path is
known.

## Working in Chrome

- Load the `claude-in-chrome` tools in one ToolSearch call, call `tabs_context_mcp` first and
  work in a new tab of your own. Find buttons with `find` or `read_page` by their label, not by
  where they sat last time.
- The owner is already signed in to Google, Microsoft and the ads account. If a page asks for a
  password, a code, a phone, a card or a verification step, stop and hand it to the owner.
- **Ask first, every time**, before clicking any button that:
  - accepts terms (a new analytics account's Terms of Service and Data Processing Amendment),
  - creates an account or a listing (the analytics account, a Business Profile, an ads account),
  - gives someone access (adding the robot account as a user, Bing's "Allow" on the Google
    sign-in screen),
  - publishes, posts or submits anything public, or
  - pays or takes billing details.

  Say exactly what the click will do, then wait. An OK covers that one click.
- Never take a screenshot or read the page while a key is on screen (Bing's API key). The owner
  copies it and saves it with `pbpaste | midna secret save <NAME>` in the website repo's
  terminal.
- Commands below run in the website repo's own terminal, since midna only lends a project's
  secrets to that project. A command that `addison --help` doesn't list isn't built yet: say so
  and stop at that step, as SKILL.md says, rather than doing its work by hand. Only a check has
  a stand-in, which the step gives.

## Order and checks at a glance

| Step | Needs first | Fills in the site file | Check |
|---|---|---|---|
| [1. Analytics](#1-analytics-ga4) | The owner signed in to Google | `analytics` | `addison check`, then `addison audit` once the tag is live |
| [2. Search Console](#2-search-console) | A Cloudflare token for the domain; `addison dns` and `addison ping` built | `search_console` | `addison dns`, then `addison ping --skip-indexnow` |
| [3. Bing Webmaster Tools](#3-bing-webmaster-tools) | Step 2 verified | `bing.imported` | `addison check`, `addison ping --skip-google` |
| [4. Business Profile](#4-business-profile) | The listing pack; local-service sites only | `listing.profile` | `addison check`, `addison audit` |
| [5. Keyword Planner](#5-keyword-planner-search-counts) | Search phrases in beedle's page brief | Nothing: counts go in the page brief | None in the CLI |

## 1. Analytics (GA4)

At [analytics.google.com](https://analytics.google.com).

### Account, only if the owner has none for this business

1. **Admin** (the gear, bottom left), **Create**, **Account**.
2. Account name: the business's name. Leave every data-sharing box unticked unless the owner
   asks for one. **Next**.
3. The property steps below follow. At the end, Google shows its Terms of Service and Data
   Processing Amendment: **the owner's OK** before accepting them.

### Property

1. **Admin**, **Create**, **Property**, in the business's account.
2. Property name: the domain, such as `thealleyway.info`. Reporting time zone: where the business
   is (for The Alleyway, *United States, Phoenix time*). Currency: the one it charges in.
   **Next**.
3. Industry category and business size, as the owner would answer. **Next**.
4. Business objectives: *Generate leads* for a booking business, *Understand web and/or app
   traffic* for a product. **Create**.
5. Write the property id into the site file as `analytics.property`. It's under **Admin**,
   **Property details** (digits only).

### Web stream

1. Google offers **Web** right after the property is made; otherwise **Admin**, **Data
   streams**, **Add stream**, **Web**.
2. Website URL: the site's domain. Stream name: the domain. Leave **Enhanced measurement** on.
   **Create stream**.
3. Copy the **Measurement ID** (`G-…`) from **Stream details** into the site file as
   `analytics.measurement_id`, and into the place the website's tag reads it from. The site
   file's notes say where (for The Alleyway, `NEXT_PUBLIC_GA_MEASUREMENT_ID` in
   `apphosting.yaml`). That change goes through the website's normal review; Addison never
   deploys.

### Settings that keep the data useful and private

1. **Admin**, **Data collection and modification**, **Data retention**: event data retention
   **14 months**, **Save**. The default of 2 months cuts the year-on-year view.
2. **Admin**, **Data collection and modification**, **Data collection**: leave **Google signals
   data collection** off. Don't link an ads account. The tag already keeps ad storage and
   personalisation off.

### Key event

The key event is `generate_lead` for a booking request, `sign_up` for a product: the
`analytics.conversions` list in the site file.

1. **Admin**, **Data display**, **Key events**, **New key event**. Type the event name exactly,
   such as `generate_lead`. **Save**.
2. If there's no **New key event** button, wait until the site has sent the event once (a test
   booking request the owner makes), then **Admin**, **Data display**, **Events**, and turn on
   **Mark as key event** on its row.

### Channel groups for printed codes and AI assistants

Analytics' default channels miss both. The rules are in
[link-tags.md](link-tags.md#channels-in-the-report).

1. **Admin**, **Data display**, **Channel groups**, **Create new channel group**. Name it
   `Addison sources`, so the report finds it by name. It starts as a copy of the default
   channels.
2. **Add new channel**, name `Printed codes`. **Add condition group**: *Medium*, **exactly
   matches**, `qr`. **Save channel**.
3. **Add new channel**, name `AI assistants`. **Add condition group**: *Source*, **matches
   regex**:

   ```text
   (.*\.)?(chatgpt\.com|perplexity\.ai|claude\.ai|gemini\.google\.com|copilot\.microsoft\.com)
   ```

   **Save channel**. The pattern works whether the console matches the whole source or part of
   it. Add an assistant's site here and in link-tags.md together.
4. **Reorder**: drag both new channels to the top, since a visit goes to the first channel it
   matches and *Referral* would take the AI sites. **Apply**, then **Save group**.

A standard property has room for two custom groups. They apply to past data too.

### The robot account can read it

If the site file's `robot_account` is set (not `TODO`), the robot needs Viewer on the property for the weekly
report.

1. **Admin**, **Property access management**, **+**, **Add users**.
2. The robot's email, role **Viewer**, and untick *Notify new users by email* (the robot has no
   inbox). **The owner's OK**, then **Add**.
3. Take "Add the robot as Viewer on analytics" off `waiting_on_owner`.

If the email turns red with *This email doesn't match a Google Account*, the robot was created
after Google started refusing new robot accounts in the console (since about May 2026; see the
site file reference). Grant it through the Analytics Admin API instead, in Google's API Explorer:

1. Open the reference page for `properties.accessBindings.create` (Admin API, v1alpha) and its
   **Try it!** panel.
2. **parent**: `properties/<analytics.property>`. **Request body**:
   `{"user": "<robot_account>", "roles": ["predefinedRoles/viewer"]}`. The body editor adds
   closing brackets itself: check it reads as valid JSON before going on.
3. **The owner's OK**, then **Execute**. Google opens a separate sign-in window that Claude can't
   see: the owner picks their account and allows the Explorer to manage Analytics users.
4. A *200* with the new access binding means it worked. `addison report` then shows
   `analytics: ok`.

### Check

- `addison check --dir .` has no errors, and `analytics` isn't on the pending list.
- Once the website has deployed the tag: `addison audit --dir . --skip-speed` shows no
  *analytics* gap. That means every page it reads loads the tag with the site file's measurement
  id. In Chrome, open the site in another tab; **Reports**, **Realtime overview** should show the
  visit within a minute.
- When `addison --help` lists `report`: `midna secret exec GOOGLE_ADC -- addison report --dir .`
  reads the property as the robot without a permission error. Until then, the Realtime view is
  the stand-in.

## 2. Search Console

At [search.google.com/search-console](https://search.google.com/search-console). Use a domain
property: it covers `www.` and every page under the domain.

1. The property list (top left), **+ Add property**, **Domain**. Type the bare domain, such as
   `thealleyway.info`, with no `https://` or `www.`. **Continue**.
2. Google shows a TXT record starting `google-site-verification=`. Copy it; it isn't a secret
   (anyone can read DNS). Leave the dialog open.
3. In the terminal, show the owner what will change on the live domain:

   ```sh
   midna secret exec CLOUDFLARE_API_TOKEN -- addison dns --dir . --dry-run --token google-site-verification=…
   ```

   With **the owner's OK**, run it again without `--dry-run`. Rerunning it changes nothing once
   the record is there.
4. Back in Chrome, **Verify**. If it fails, the record hasn't spread yet: pick **Verify later**,
   wait a few minutes and try again from the property's **Settings**, **Ownership verification**.
5. Write `search_console: sc-domain:<domain>` into the site file.
6. If the site file's `robot_account` is set (not `TODO`): **Settings**, **Users and permissions**, **Add
   user**, the robot's email, permission **Full** (a Restricted user can't submit sitemaps).
   **The owner's OK**, then **Add**. Take it off `waiting_on_owner`.

   If it fails with *Failed to add user: email not found*, the console is refusing a new robot
   account (see the site file reference). Make the robot an owner from the terminal instead: it
   verifies the domain with a TXT record of its own. Turn on the **Site Verification API** in the
   site's Cloud project first (APIs & Services, Library). It adds a record on the live domain, so
   show the owner the dry run and wait for their OK:

   ```sh
   midna secret exec GOOGLE_ADC,CLOUDFLARE_API_TOKEN -- addison robot-owner --dir . --dry-run
   ```

   Then run it without `--dry-run`. If Google can't see the new record yet, it says so: run it
   again a few minutes later. The robot ends up an **owner** rather than a Full user, and keeps
   that only while its TXT record stays on the domain.
7. Submit the sitemap with the CLI rather than in the console, so later releases do the same:

   ```sh
   midna secret exec GOOGLE_ADC -- addison ping --dir . --skip-indexnow
   ```

### Check

- `addison dns` printed that the record is on the domain, and **Verify** turned the property
  green.
- `addison ping --skip-indexnow` printed
  `Search Console: submitted https://<domain>/sitemap.xml to sc-domain:<domain>`. A *403*
  means the robot isn't a Full user yet; a *404* means it can't see the property.
- Google reads the sitemap some time after it's submitted. **Indexing**, **Sitemaps** shows its
  status: *Success*, with a count of discovered pages, means it was accepted. When
  `addison report` is built, it reads that status too.

## 3. Bing Webmaster Tools

At [bing.com/webmasters](https://www.bing.com/webmasters). The import copies the verified site
from Search Console, so step 2 must be verified first. It brings the sitemaps across with it.

1. The owner signs in; a Google account works. On **My Sites** (or the first-run screen),
   **Import** next to *Import your sites from GSC*.
2. Google's sign-in screen asks to let Bing read Search Console. **The owner's OK** before
   **Allow**.
3. Bing lists the verified sites. Tick only this site. **Import**.
4. Set `bing.imported: true` in the site file.
5. Only if the site file names `bing_webmaster` under `secrets`: **Settings** (the gear), **API
   access**, **API Key**, **Generate**. Look away: no screenshot or page read while the key is
   showing. The owner copies it and runs `pbpaste | midna secret save BING_WEBMASTER_API_KEY` in
   the website repo's terminal.

### Check

- `addison check --dir .` no longer lists `bing.imported` as pending.
- `midna secret exec INDEXNOW_KEY -- addison ping --dir . --skip-google` sends the site's
  addresses to IndexNow, which Bing reads. Its first run sends every address; a later run sends
  only what changed. Commit the `docs/marketing/indexnow-sent.json` it writes.
- Bing's numbers take up to 48 hours. In Chrome, **Sitemaps** shows the imported sitemap with
  status *Success*.

## 4. Business Profile

Local-service sites only, and only with the listing pack written: every field comes from it, so
the profile says what every directory says. The owner creates the profile (with an OK), does the
verification and approves anything that publishes.

1. At [business.google.com](https://business.google.com), **Add business** (or *Manage now* on
   a first visit). Type the business name. If Google says the business may already exist, stop:
   the owner asks for access to that one instead of making a second.
2. Category: the pack's primary category.
3. When asked whether customers can visit a location, answer **No** for a service-area
   business, so the address stays hidden. Add the service areas from the pack (up to 20).
4. Phone: the business phone. Website: `https://<domain>/go/gbp`, the short link that tags
   visits from the profile.
5. Before the last **Continue** or **Finish** that creates the profile: **the owner's OK**.
6. Verification (video, phone, email or postcard, whichever Google offers) is the owner's.
   Put it on `waiting_on_owner` until it's done.
7. Once it's verified, fill in the rest from the pack: hours, services, description and photos.
   Each **Save** that publishes to the live profile waits for the owner's OK.
8. The profile's id: **Business Profile settings**, **Advanced settings**, **Business Profile
   ID**. Write it into the site file as `listing.profile`. Leave `listing.api_access: false`;
   asking for API access waits 60 days after verification.

### Check

- `addison check --dir .` has no errors and no pending `listing.profile`.
- `addison audit --dir . --skip-speed` shows no *short links* gap (so `/go/gbp` forwards to its
  tagged address) and no gap about LocalBusiness structured data, which Google matches the
  profile against. Until `audit` is built: open `https://<domain>/go/gbp` in a new tab and
  check it lands on the address with `utm_source=google`.
- The profile only shows in Search and Maps after verification; search for the business's name
  in a new tab to see it.

## 5. Keyword Planner search counts

Monthly search counts for the phrases in beedle's page brief. Keyword Planner lives in Google
Ads; no ad is made, and nothing here spends money.

1. At [ads.google.com](https://ads.google.com). Without an ads account, Google's setup pushes a
   first campaign. Look for **Switch to Expert Mode**, then *Create an account without a
   campaign*. Creating the account waits for **the owner's OK**.
2. If Google asks for billing details at any point, stop. That's the owner's decision; never
   enter a card, and never make or turn on a campaign.
3. **Tools**, **Planning**, **Keyword Planner**, **Get search volume and forecasts**.
4. Paste the brief's phrases, one per line. **Get started**.
5. Set the location to the site's area (the site file's `area`; the country for a product) and
   the language. Read **Avg. monthly searches** on the **Historical metrics** tab. Accounts that
   don't spend see ranges, such as *10–100*: record the range as it's shown.
6. Add each phrase to the *Search phrases* in `docs/marketing/page-brief.md` with its count,
   the area, "Google Keyword Planner" as the source, and the date.

### Check

There's no CLI check: the counts are read once and written down. Each row in the brief needs its
source and date, so beedle's rule that every claim cites a source holds.

## When it's done

Run `addison check --dir .` and report what's set up (with its ids), what's still pending, and
what waits on the owner, in the same order as `waiting_on_owner`.
