# Link tags

Every link Addison puts out carries tags saying where it was placed, so the weekly report can
show which places bring visits and booking requests. The tags are the standard ones analytics
reads from the address:

- `utm_source`: the site or thing the link sits on (`instagram`, `booth-sign`)
- `utm_medium`: the kind of placement (`social`, `qr`, `referral`)
- `utm_campaign`: which placement or push it is (`bio`, `2026-12-14-new-dates`)
- `utm_content` (optional): tells apart two links in the same campaign

## The scheme

| Where the link is | `utm_source` | `utm_medium` | `utm_campaign` | Short link |
|---|---|---|---|---|
| Instagram bio | `instagram` | `social` | `bio` | `/go/ig` |
| Instagram story link sticker | `instagram` | `social` | `story` | none; the full address, with a content tag such as `2026-12-14-new-dates` |
| Facebook page | `facebook` | `social` | `page` | `/go/fb` |
| Google Business Profile website button | `google` | `organic` | `business-profile` | `/go/gbp` |
| Booth sign QR code | `booth-sign` | `qr` | `events` | `/go/sign` |
| Business cards and flyers | `business-card` or `flyer` | `qr` | `print` | `/go/card` |
| Book-us link on guest photo pages | `guest-photos` | `referral` | `guest-photos` | none |
| Business emails | `email` | `email` | the kind of email, such as `booking-confirmation` | none |
| Directory listing website button (Yelp, Bing Places, Apple Maps, The Knot, WeddingWire) | the directory's name: `yelp`, `bing-places`, `apple-maps`, `the-knot`, `weddingwire` | `referral` | `listing` | `/go/<source>`, such as `/go/yelp` |
| Venues and planners | the partner's name, such as `desert-botanical-garden` | `referral` | `partners` | one per partner if printed |
| Paid Instagram and Facebook ads (a later goal) | `instagram` or `facebook` | `paid-social` | the ad's name | none |

A new placement gets a row here before its first link goes out, so the same thing is never
tagged two ways.

## Rules

- Lowercase only.
- Hyphens between words, no spaces or underscores.
- Dates as `2026-12-14`.
- Never a guest's or a couple's name, or anything else that identifies a person. Tags end up in
  analytics, where they're kept and shared.
- Don't tag links between the site's own pages: a new tag starts a new visit and hides where the
  visitor really came from.

## Short links

Anything printed, or anywhere the address can't be edited later, uses a short link on the
business's own domain, such as `thealleyway.info/go/sign`. It forwards to the full tagged
address. Because the forwarding lives on the domain (served through Cloudflare), the target can
change without reprinting a sign or a card.

The list of short links is a file in the website repo; the site file's `short_links` field says
where: a JSON object of short path to the full tagged address it forwards to, such as
`{"/go/sign": "https://example.com/?utm_source=booth-sign&utm_medium=qr&utm_campaign=events"}`.
`addison audit` checks that every short link answers with a redirect to the address in the list,
and that the address has `utm_source` and `utm_medium`.

## What's saved with each booking

The site keeps the visitor's **first** tags, the referring site and the date for 30 days, and
saves them with the booking request when it's sent. A booking that comes a week after someone
scanned the booth sign is still credited to the booth sign.

The booking request counts as the key event (`generate_lead`) once it's saved, not when the
form is opened.

## Channels in the report

Analytics groups sources into channels. Two are added by hand, because the defaults miss them:

- **Printed codes**: medium `qr`.
- **AI assistants**: referrals from the assistants' sites, matched by name: `chatgpt.com`,
  `perplexity.ai`, `claude.ai`, `gemini.google.com` and `copilot.microsoft.com`. Add a new
  assistant's site when the report shows it as a plain referral.

The ChatGPT app sends no referring site, so its visits look direct. The booking form's "How did
you hear about us?" question has *An AI assistant* as an answer to catch them.
