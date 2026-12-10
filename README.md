# addison

A Claude Code skill for promoting a live website and measuring where its visitors come from:
analytics and tagged links, Google Search Console, Bing and IndexNow, business listings, a weekly
visitor-source report, and a monthly check of what AI assistants say. Pages themselves are
[beedle](https://github.com/mrgnhnt96/beedle)'s job.

First site it serves: The Alleyway (thealleyway.info).

- [SKILL.md](SKILL.md): the six jobs, the guardrails and the split with beedle
- [INSTALL.md](INSTALL.md): putting the skill and the `addison` CLI in place
- [reference/site-file.md](reference/site-file.md): the per-site file, `docs/marketing/promotion.md`
- [reference/chrome-setup.md](reference/chrome-setup.md): the one-time console setup in Chrome, with a check after each step
- [reference/link-tags.md](reference/link-tags.md): how links are tagged, short links and saved sources
- [reference/listing-pack.md](reference/listing-pack.md): the one text-and-photo pack every business listing copies
- [reference/ai-check.md](reference/ai-check.md): the monthly check of which businesses AI assistants name
- [cli/](cli/): the `addison` CLI (`init`, `check`, `audit`, `dns`, `ping`, `report`, `ai-check`, `robot-owner`), for the work that repeats

```sh
cargo install --path cli
addison init --dir <website-repo> --site https://example.com --kind product
addison check --dir <website-repo>
addison audit --dir <website-repo>

# in the website repo's terminal, with its own midna secrets
midna secret exec CLOUDFLARE_API_TOKEN -- addison dns --dir . --token google-site-verification=…
midna secret exec GOOGLE_ADC,INDEXNOW_KEY -- addison ping --dir .
midna secret exec GOOGLE_ADC -- addison report --dir .
# only if Search Console refuses to add the robot account
midna secret exec GOOGLE_ADC,CLOUDFLARE_API_TOKEN -- addison robot-owner --dir .

# monthly, while asking the assistants in Chrome
addison ai-check status --dir <website-repo>
addison ai-check log --dir <website-repo> --assistant chatgpt --question 1 --named "…" --cited https://…
addison ai-check summary --dir <website-repo>
```
