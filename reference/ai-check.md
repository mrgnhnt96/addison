# The monthly AI check

Once a month, ask the same questions a customer would in ChatGPT, Claude, Perplexity and Gemini,
and log which businesses each answer names and which pages it cites. Months compare only when the
questions stay the same, so the list is written once and kept.

The asking is done in Chrome with the owner signed in to each assistant. The `addison ai-check`
commands store and count the answers; they never reach the web.

## The files

Both live in the website repo, next to the site file, and are committed with it.

```text
docs/marketing/ai-check/
  questions.json   the business's names and the questions, written once
  2026-12.json     one month's answers, written by `addison ai-check log`
  2027-01.json
```

### questions.json

```json
{
  "names": ["The Alleyway"],
  "questions": [
    "Who rents photo booths in Phoenix?",
    "What's the best photo booth rental for a wedding in Scottsdale?",
    "How much does a photo booth rental cost in Phoenix?"
  ]
}
```

- **`names`**: every name the business goes by. An answer names the site when a business it names
  contains one of these, ignoring case, punctuation and a leading "The": "Alleyway Photo Booth"
  counts for "The Alleyway". Each name needs at least three letters or digits.
- **`questions`**: ten, in a customer's words, none naming the business. Up to 20 are accepted.
  Draw them from the *Search phrases* in beedle's page brief (`docs/marketing/page-brief.md`) and
  the site file's `area`, and cover the ways people ask:
  - the plain ask: "photo booth rental in Phoenix"
  - each occasion the site serves: wedding, birthday, corporate event, quinceañera
  - the towns in the area: Scottsdale, Tempe, Mesa, Chandler, Gilbert
  - price, and "best" or "recommend"
  - a comparison: "open-air or enclosed photo booth for a wedding?"
- Show the owner the list before the first check. After that, change it only when the business
  changes what it offers. A changed question starts a new line in the history: answers keep the
  question's text, so old months still read right.

### A month's file

Written and sorted by `addison ai-check log`; don't edit it by hand.

```json
{
  "month": "2026-12",
  "answers": [
    {
      "assistant": "perplexity",
      "question": "Who rents photo booths in Phoenix?",
      "asked": "2026-12-09",
      "named": ["Snap Booth AZ", "The Alleyway"],
      "cited": ["https://www.yelp.com/search?find_desc=photo+booth&find_loc=Phoenix", "https://thealleyway.info/"],
      "site_named": true,
      "site_cited": true,
      "note": "searched the web"
    }
  ]
}
```

`site_named` and `site_cited` are worked out by the command: named from `names`, cited when a
page is on the site's domain or one of its subdomains.

## Running the check

1. `addison ai-check status --dir <website-repo>` lists, for each assistant, the questions this
   month still needs. Run it first; a check that stopped halfway carries on from there. Without
   `questions.json` it says to write one: do that, and show the owner.
2. In Chrome (the `claude-in-chrome` tools), with the owner signed in, for each assistant and
   each question still missing:
   - Open a **new chat** each time, so an earlier question doesn't steer the answer. Use the
     assistant's default model and settings; if it offers a temporary chat that doesn't use the
     owner's memory or history, use that.
   - Paste the question exactly as written, send it, and wait for the whole answer.
   - Read every business the answer names, as written, and every page it cites or links (its
     sources list included), as full addresses.
   - Log it straight away:

     ```sh
     addison ai-check log --dir <website-repo> --assistant perplexity --question 1 \
       --named "Snap Booth AZ" --named "The Alleyway" \
       --cited https://thealleyway.info/ --note "searched the web"
     ```

     `--question` is the question's number in `questions.json`, from 1. An answer that names no
     business is logged with no `--named`. `--note` keeps what's worth knowing, such as an answer
     that didn't search the web or refused. A second answer to the same pair in a month is
     refused; `--replace` overwrites it.
3. Run `status` again until every assistant says `done`, then commit the month's file.
4. Tell the owner how many of the answers named or cited the site this month, against last
   month (`addison ai-check summary --dir <website-repo>`), and which businesses were named most.

Stop and hand over to the owner when an assistant asks them to sign in, solve a captcha or accept
new terms, or has run out of free questions. The owner signs in; Claude never types a password
or a code. Asking a question publishes nothing, so it needs no OK per question.

## What the report shows

`addison ai-check summary` prints JSON, newest month first (`--months`, 6 by default):

- `answers` of `expected` (the questions times the four assistants)
- `site_named` and `site_cited`: how many answers named the site, and how many cited one of its
  pages
- `by_assistant`: the same counts for each assistant
- `top_named` and `top_cited`: the ten businesses and pages that came up most, each counted once
  per answer

`addison report` adds the last two months of the same summary as its `ai_check` part, so the
weekly page can show whether the site has started to appear. It's `skipped` until
`questions.json` exists, and `failed`, with the run exiting 1, when a file in the folder is
malformed.
