# Installing addison

addison is a Claude Code skill. It sets up measurement, search indexing and listings for a live
website, and reports weekly where its visitors came from. The repeat work runs through the
`addison` CLI in `cli/`.

## Steps for the agent

1. Put the repo in the user's Claude skills folder, so the path is exactly
   `~/.claude/skills/addison/SKILL.md`:
   ```
   mkdir -p ~/.claude/skills
   git clone https://github.com/mrgnhnt96/addison ~/.claude/skills/addison
   ```
   If the clone lives somewhere else, symlink it to that path instead:
   ```
   ln -s <path-to-clone> ~/.claude/skills/addison
   ```
   addison writes only into the website repo it's working on, never into its own files, so a
   symlink is safe.
2. Put the `addison` binary on the PATH. This needs `cargo`:
   ```
   cargo install --path ~/.claude/skills/addison/cli
   ```
   From the repo, that's `cargo install --path cli`. It puts `addison` in `~/.cargo/bin`, so add
   that folder to the PATH if `command -v addison` finds nothing. Run `addison --help` to see the
   commands this build has.
3. Start a new Claude Code session. Check that `addison` is in the skills list.

## What it needs

| Needs | Why |
|---|---|
| Claude Code | The skill runs in it |
| Rust (cargo) | Building the `addison` CLI in `cli/` |
| midna, with the website's keys saved as midna secrets | The site file names secrets and `addison check` asks midna which names exist. Commands that use a key run under `midna secret exec`. Without midna, `check` says the store wasn't checked |
| Chrome with the Claude in Chrome extension, the owner signed in | One-time console setup (analytics, Search Console, Bing, listings) and anything behind a gated API |
| The `gcloud` CLI | Once per website, the owner's Google login that borrows the site's keyless robot account is made with it and saved as the website's `GOOGLE_ADC` secret (see [the site file](reference/site-file.md#google-a-login-that-borrows-the-robot-account)). The Mac's own gcloud login isn't used |
| The beedle skill (recommended) | Page fixes the audit finds go to beedle and its reviewer |

## Updating

```
git -C ~/.claude/skills/addison pull
cargo install --path ~/.claude/skills/addison/cli
```
