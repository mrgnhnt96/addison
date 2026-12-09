# The listing pack

A local-service business ends up with the same facts in many places: its Google Business Profile,
Yelp, Bing Places, Apple Business Connect, wedding directories. Search engines and AI assistants
compare those places, and a listing that disagrees with the others (another name, a different
price, a town missing) counts against all of them. So Addison writes the facts once, in one file,
and every listing is copied from it.

The pack lives in the website repo next to beedle's page brief: `docs/marketing/listing-pack.md`.
Only `kind: local-service` sites have one.

## Where each fact comes from

The pack never makes up a fact. Each one comes from a place that already states it, in this order:

1. The site's code where the page reads it (a facts file, the structured data).
2. Beedle's page brief, `docs/marketing/page-brief.md`, and its *Claims* table.
3. The site file, `docs/marketing/promotion.md`, and the short-link list it names.
4. The owner, asked in the conversation.

A fact nobody has given yet is written `TODO` with what's needed, and is listed under *Waiting on
the owner*. A listing isn't filled in while a field it needs says `TODO`. When the site and the
pack disagree, fix the site first (through beedle) and then the pack, so the site stays the source.

## Sections, in this order

| Section | What goes in it | Rules |
|---|---|---|
| **Name** | The business's name as customers see it on its sign, cards and site | Exactly the same everywhere. No town, service or keyword added: Google's rules forbid it and can suspend the profile |
| **Category** | One main category and a few extra ones, per directory | Pick from each directory's own list while filling it in; write here what was picked |
| **Short description** | One or two sentences, at most 250 characters | What it is, where, and the one thing that sets it apart. Google shows the first 250 characters of a description before "More" |
| **Long description** | At most 750 characters (Google's limit), plain text | No links, phone numbers or ALL CAPS, which Google's rules forbid, and no price, which changes. Same words on every directory that takes a long text |
| **Services** | One line each: the service and a one-sentence description | Only what the business really offers; each matches something on the site |
| **Towns served** | The towns with real customers, in the words a customer uses | No more than 20 (Google's limit), within about two hours' drive. Never a town nobody has booked from |
| **Price** | The price as the site states it, with what's extra | Copy the site's wording; where a directory asks for a range, use the same numbers |
| **Hours** | When customers can reach the business, and when it works | For a business that goes to the customer, say both: replies to messages, and the hours it serves events |
| **Contact** | Email and phone | The public ones only. Same on every listing |
| **Links** | The website link for each place, through a `/go/` short link where one exists | Rules below |
| **Photos** | What to photograph, at what size, and which listing each goes to | Rules below |
| **Where it's listed** | One row per directory: status, its public address, and the date | Each public address also goes into the site's structured data (`sameAs`), through beedle |
| **Waiting on the owner** | Every `TODO` in the pack, in the order it unblocks listings | Kept the same as the site file's `waiting_on_owner` for listing items |

## Links

The website button on each listing uses a short link, so the weekly report shows which listing a
visit came from and the target can change without editing the listing. Tags follow
[link-tags.md](link-tags.md).

- Google Business Profile: `/go/gbp` (`utm_source=google`, `utm_medium=organic`).
- Every other directory gets its own short link before its listing goes up, named after its
  source in the link-tag table: `/go/yelp` forwards with `utm_source=yelp`, `utm_medium=referral`,
  `utm_campaign=listing`. Adding it is a change to the site's short-link list.
- Social profiles that already exist (Instagram) are listed by their own address, and the profile's
  own bio link uses its short link (`/go/ig`).

## Photos

Listings with photos get more clicks, and the owner is the only one who can take them. The pack
lists exactly what's needed so the owner can shoot it in one go:

- Real photos of the real business: no stock photos, no drawings presented as photos.
- Anyone recognisable in a photo has agreed to it being used; for a guest at an event, that means
  the host's and the guest's OK.
- Google takes JPG or PNG, 10 KB to 5 MB, ideally at least 720 × 720 pixels; the logo is square and
  the cover photo is 16:9.
- File names say what the photo shows, such as `booth-setup-wedding.jpg`.

Each photo has a row: what it shows, the shape, which listings use it, and whether it's in hand.

## Filling in a listing

1. Read the pack, and check that no field the listing needs says `TODO`.
2. In Chrome, with the owner signed in, the owner creates the account (with an OK for that account)
   and Claude copies the pack in field by field. Where a directory has a shorter limit, cut the long
   description at a sentence end rather than rewriting it.
3. The owner verifies, pays and presses anything that publishes.
4. Add the listing's row to *Where it's listed* with its public address, hand the address to beedle
   for `sameAs`, and set `listing.profile` in the site file for the Google profile.

When a fact changes (a new price, a new town), change the site, then the pack, then every listing in
*Where it's listed*, and note the date in the pack.
