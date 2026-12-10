# The site file

One file in each website's repo records what Addison has set up for that site:
`docs/marketing/promotion.md`. Every job reads it first and fills in its part when it's done, so
a later session (or a different agent) knows what exists without logging in anywhere.

- `addison init --dir <repo> --site https://<domain> --kind local-service|product [--area "<area>"]`
  writes it if it's missing, then checks it. It never overwrites an existing file.
- `addison check --dir <repo>` checks it and writes nothing.

Both exit 0 when the file is valid (pending items are fine) and 1 when it has errors. Add
`--skip-store` to leave out the midna secret-store lookup.

## Shape

YAML front matter between two `---` lines, then free markdown notes:

```markdown
---
addison: 1
site: https://thealleyway.info
kind: local-service
area: "Phoenix metro, AZ"
google_cloud_project: alleyway-site
robot_account: addison@alleyway-site.iam.gserviceaccount.com
analytics:
  property: 412345678
  measurement_id: G-AB12CD34EF
  conversions: [generate_lead]
search_console: sc-domain:thealleyway.info
bing:
  imported: true
listing:
  profile: 12345678901234567890
  api_access: false
short_links: src/go-links.json
report_page: https://claude.ai/artifact/0b6f1c52-8d1e-4a7e-9c3d-2f4b6a8c0e1d
secrets:
  google: GOOGLE_ADC
  cloudflare: CLOUDFLARE_API_TOKEN
  indexnow: INDEXNOW_KEY
  bing_webmaster: BING_WEBMASTER_API_KEY
waiting_on_owner:
  - Verify the Business Profile by video
---

# Promotion notes for thealleyway.info

Anything worth knowing next time: decisions, what was tried, lessons from the owner.
```

The front matter is the machine part: `addison check` rejects any field it doesn't know, so a
typo can't hide. The notes are for people and agents and aren't checked, except for secret
values (below).

For a product site the same file drops `area` and `listing`, and its key event is usually
`sign_up`:

```yaml
addison: 1
site: https://picto.dev
kind: product
analytics:
  property: TODO
  measurement_id: TODO
  conversions: [sign_up]
search_console: sc-domain:picto.dev
```

## TODO, pending and missing

- **`TODO`** in any text field means "not known yet". `check` lists it as *pending*, not an
  error. `init` writes TODO for everything a later job fills in.
- **Pending** lines are the list of what's left. A `false` in `bing.imported` or
  `listing.api_access`, a `short_links` file that isn't in the repo yet, and a named secret that
  isn't in the midna store are pending too.
- **A missing optional block** means the site doesn't use it. Leave out `listing` for a site with
  no business listing; don't write it with TODOs.
- **Errors** mean the file is wrong, and no job runs on it until they're fixed.

## Fields

| Field | Required | Value | Checked |
|---|---|---|---|
| `addison` | yes | Schema version: `1` | Any other number is an error |
| `site` | yes | The site's https origin, such as `https://thealleyway.info` | https only, no path, query, fragment, port or user |
| `kind` | yes | `local-service` (a business that serves an area, with a Google Business Profile) or `product` | Only these two |
| `area` | for local-service | Where the business serves, in the words a customer uses: `"Phoenix metro, AZ"` | Missing on local-service, or empty, is an error |
| `google_cloud_project` | no | Id of the Google Cloud project the site's APIs are enabled in | 6–30 lowercase letters, digits and hyphens, starting with a letter |
| `robot_account` | no | Email of the service account the site's Google login borrows to read analytics and Search Console. It has no key | `<name>@<project>.iam.gserviceaccount.com`, in `google_cloud_project` when that's known |
| `analytics.property` | with `analytics` | GA4 property id, digits only | 6–12 digits |
| `analytics.measurement_id` | with `analytics` | GA4 web stream's measurement id | `G-` then 6–12 capitals or digits |
| `analytics.conversions` | with `analytics` | Key events: `generate_lead` for a booking request, `sign_up` for a product | At least one; GA4 event names (a letter, then up to 39 letters, digits or `_`); not starting `firebase_`, `google_` or `ga_` |
| `search_console` | no | `sc-domain:<domain>` for a domain property (preferred), or a URL prefix ending in `/` | Must cover the site's host; `sc-domain:example.com` covers `www.example.com` |
| `bing.imported` | with `bing` | `true` once the site is imported into Bing Webmaster Tools | `false` is pending |
| `listing.profile` | with `listing` | Google Business Profile location id | Only on a local-service site |
| `listing.api_access` | with `listing` | `true` once Google grants Business Profile API access | `false` is pending |
| `short_links` | no | Path, relative to the repo root, of the file that lists the `/go/` short links | Inside the repo; pending until the file exists |
| `report_page` | no | The weekly report's artifact page. The first report creates it; every later one refreshes it at the same address | An https address; `TODO` is pending |
| `secrets` | no | What each secret is for, mapped to its midna secret name (below) | Names only |
| `waiting_on_owner` | no | What's blocked on the owner, in the order it unblocks work | No empty items |

Ids may be written bare (`property: 412345678`) or quoted.

## Secrets

The site file holds **names of midna secrets, never their values**. A command that needs a key
runs under `midna secret exec NAME -- <command>`, which sets `$NAME` for that command only.

| Purpose | Default name | What it's for |
|---|---|---|
| `google` | `GOOGLE_ADC` | The site's Google login (an application-default credentials file) that borrows `robot_account`. Addison asks for read-only analytics and Search Console scopes with it, and for Search Console's read-write scope only to submit the sitemap (`addison ping`) |
| `cloudflare` | `CLOUDFLARE_API_TOKEN` | DNS records (site verification) and the short-link worker. Token scoped to the one zone: DNS Edit, Workers Scripts and Routes Edit |
| `indexnow` | `INDEXNOW_KEY` | The IndexNow key. The site also serves it at `/<key>.txt`, which is public by design; the store holds it so commands can read it. `addison ping` checks that file before it sends anything |
| `bing_webmaster` | `BING_WEBMASTER_API_KEY` | Bing Webmaster Tools API: sitemap submission and stats |
| `pagespeed` | `PAGESPEED_API_KEY` | PageSpeed Insights API, for audits past the keyless quota |
| `business_profile` | `BUSINESS_PROFILE_TOKEN` | Business Profile API, once access is granted |

### Google: a login that borrows the robot account

Analytics and Search Console are read by the site's robot account, a service account in
`google_cloud_project` that has no key. The owner's login borrows it, and that login is saved
per website as `GOOGLE_ADC`, never as the Mac's own gcloud login. Each website gets its own, so
one site's login can't reach another site's data.

Google blocks the analytics scope for gcloud's built-in login client, so the login asks only for
the right to borrow the robot account; the robot's tokens carry the read-only scopes. Setting
it up, once per website:

1. In the website's Cloud project, turn on the Analytics Data, Analytics Admin, Search Console
   and IAM Credentials APIs, create the robot account, and give the owner's Google account the
   Service Account Token Creator role on it (an OK from the owner first).
2. In a terminal in the website's project, the owner signs in with a throwaway gcloud folder,
   so the Mac's gcloud login is untouched, and the file goes straight into the store:

   ```sh
   d=$(mktemp -d)
   CLOUDSDK_CONFIG="$d" gcloud auth application-default login \
     --impersonate-service-account=<robot_account>
   midna secret save GOOGLE_ADC < "$d/application_default_credentials.json"
   rm -rf "$d"
   ```

3. The owner adds the robot's email as a Viewer on the analytics property and as a Full user in
   Search Console (a Restricted user can read reports but can't submit the sitemap). Until
   then, both are in `waiting_on_owner`.

Since about May 2026 Google's consoles refuse robot accounts created after a cutoff: Search
Console says *email not found*, and Analytics says the email *doesn't match a Google Account*.
Robots made before the cutoff still work. For Search Console, `addison robot-owner` gets round it.
It borrows the robot with the Site Verification scope, asks Google for the robot's own
`google-site-verification` TXT value, adds that record through Cloudflare the way `addison dns`
does, verifies the domain, and adds the `sc-domain:` property to the robot's Search Console list.
It needs the Site Verification API on in `google_cloud_project`, a domain property, and both
`GOOGLE_ADC` and `CLOUDFLARE_API_TOKEN`. The robot becomes an owner, so removing its TXT record
takes its access away. For Analytics, the owner grants the robot
Viewer through the Analytics Admin API's `accessBindings.create` in Google's API Explorer, signed in
as themselves (steps in [chrome-setup.md](chrome-setup.md#the-robot-account-can-read-it)).

The owner has to pick the Google account that has the Token Creator role; any other account gets
`iam.serviceAccounts.getAccessToken` denied when the robot's token is asked for.

midna secrets belong to a project (the folder they were saved in) unless saved with `--global`.
`check` runs `midna secret list` in the website repo and lists every named secret it doesn't find
there as pending. It never reads a value.

### Values are refused

`check` scans the whole file, notes included, for anything that looks like a secret's value:
a masked `[secret:NAME]`, private keys and service-account key files, Google API keys and
tokens, `sk-` keys, Stripe, GitHub and Slack tokens, and any run of 32 or more characters that
mixes capitals, small letters and digits. Each is an error naming the line and the kind of
value; the value itself is never printed, and messages that would quote it show `‹hidden›`
instead. A secret name must be UPPER_SNAKE_CASE, so a value pasted into `secrets` is an error
too.

If a value was ever written to the file, removing it isn't enough: it's in git history. Treat it
as leaked, have the owner revoke it, and save the new one with `<command> | midna secret save NAME`.

## Growing the schema

A job that needs a new field adds it to `cli/src/site_file.rs`, to the table above, and to
`addison init`'s template when every new site needs it. Adding an optional field keeps
`addison: 1`; renaming or removing one, or changing what a value means, raises the version.
