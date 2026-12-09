use std::path::PathBuf;

use crate::check;
use crate::site_file::{self, Kind};

#[derive(clap::Args)]
pub struct Args {
    /// The website repo's root
    #[arg(long, default_value = ".")]
    pub dir: PathBuf,
    /// The live site's origin, such as https://example.com. Needed when there's no site file yet
    #[arg(long)]
    pub site: Option<String>,
    /// What the site is for. Needed when there's no site file yet
    #[arg(long, value_enum)]
    pub kind: Option<Kind>,
    /// The area a local-service business serves, such as "Phoenix metro, AZ". Left TODO if not given
    #[arg(long)]
    pub area: Option<String>,
    /// Don't ask midna which secret names exist
    #[arg(long)]
    pub skip_store: bool,
}

pub fn run(args: Args) -> u8 {
    let path = args.dir.join(site_file::PATH);
    if path.exists() {
        println!(
            "kept the existing {}; init never overwrites it",
            site_file::PATH
        );
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) => {
                eprintln!("addison: couldn't read {}: {e}", path.display());
                return 1;
            }
        };
        return check::report(&args.dir, &text, args.skip_store);
    }

    let (Some(site), Some(kind)) = (&args.site, args.kind) else {
        eprintln!("addison: there's no site file yet, so init needs --site and --kind");
        return 2;
    };
    let host = match site_file::site_host(site) {
        Ok(host) => host,
        Err(why) => {
            eprintln!("addison: --site {why}");
            return 2;
        }
    };
    if kind == Kind::Product && args.area.is_some() {
        eprintln!("addison: --area is for a local-service site");
        return 2;
    }

    let text = template(&host, kind, args.area.as_deref());
    if let Some(parent) = path.parent()
        && let Err(e) = std::fs::create_dir_all(parent)
    {
        eprintln!("addison: couldn't make {}: {e}", parent.display());
        return 1;
    }
    if let Err(e) = std::fs::write(&path, &text) {
        eprintln!("addison: couldn't write {}: {e}", path.display());
        return 1;
    }
    println!("wrote {}", site_file::PATH);
    check::report(&args.dir, &text, args.skip_store)
}

/// A new site file: everything the jobs will fill in is TODO.
pub fn template(host: &str, kind: Kind, area: Option<&str>) -> String {
    let domain = host.strip_prefix("www.").unwrap_or(host);
    let quote = |s: &str| serde_json::to_string(s).expect("a string always serializes");
    let (area_line, conversion, listing) = match kind {
        Kind::LocalService => (
            format!("area: {}\n", quote(area.unwrap_or(site_file::TODO))),
            "generate_lead",
            "listing:\n  profile: TODO\n  api_access: false\n",
        ),
        Kind::Product => (String::new(), "sign_up", ""),
    };
    format!(
        "---
# Addison's site file. Schema: reference/site-file.md in the addison skill.
# Secrets are named here, never written: each name is a midna secret.
addison: {version}
site: https://{host}
kind: {kind}
{area_line}google_cloud_project: TODO
robot_account: TODO
analytics:
  property: TODO
  measurement_id: TODO
  conversions: [{conversion}]
search_console: sc-domain:{domain}
bing:
  imported: false
{listing}short_links: TODO
secrets:
  google: GOOGLE_ADC
  cloudflare: CLOUDFLARE_API_TOKEN
  indexnow: INDEXNOW_KEY
  bing_webmaster: BING_WEBMASTER_API_KEY
waiting_on_owner: []
---

# Promotion notes for {host}

Written by `addison init`. Each Addison job fills in the fields above as it
sets something up, and `addison check` says what's still TODO. Notes for the
next session go below.
",
        version = site_file::VERSION,
    )
}
