//! The test-side argv decoder shared by `golden_argv.rs` and `golden_runner.rs` (moved verbatim out of `golden_argv.rs`
//! in 92-14): a recorded tail (the words after `--auth-config-path <auth.json>`) read back into a [`GogdlCommand`]
//! without looking at word order (positionals by place, flags by name and arity, `-b=` joined), so the order of the
//! words in the argv is the builder's alone. An unknown or leftover word fails naming the case and the index.

use gamelib_gog::command::{
    Dlcs, DownloadArgs, GogdlCommand, InfoArgs, RedistArgs, RepairArgs, SaveSyncArgs, SaveSyncFlag,
    Secret, UpdateArgs,
};
use std::collections::HashMap;

/// What a subcommand's words are: how many positionals, which flags take a value, which are bare switches.
struct Spec {
    positionals: usize,
    valued: &'static [&'static str],
    switches: &'static [&'static str],
    /// A word prefix that is a flag and its value in one word (`-b=1000`).
    joined: Option<&'static str>,
}

fn spec(subcommand: &str) -> Option<Spec> {
    const SWITCHES: &[&str] = &["--skip-dlcs", "--with-dlcs"];
    Some(match subcommand {
        "auth" => Spec {
            positionals: 0,
            valued: &["--code"],
            switches: &[],
            joined: None,
        },
        "info" => Spec {
            positionals: 1,
            valued: &["--os", "--branch", "--build", "--password"],
            switches: &[],
            joined: None,
        },
        "import" => Spec {
            positionals: 1,
            valued: &[],
            switches: &[],
            joined: None,
        },
        "download" => Spec {
            positionals: 1,
            valued: &[
                "--platform",
                "--path",
                "--support",
                "--dlcs",
                "--lang",
                "--build",
                "--branch",
                "--max-workers",
                "--password",
            ],
            switches: SWITCHES,
            joined: None,
        },
        "repair" => Spec {
            positionals: 1,
            valued: &[
                "--platform",
                "--path",
                "--support",
                "--lang",
                "--max-workers",
                "--password",
            ],
            switches: SWITCHES,
            joined: Some("-b="),
        },
        "update" => Spec {
            positionals: 1,
            valued: &[
                "--platform",
                "--path",
                "--support",
                "--lang",
                "--dlcs",
                "--max-workers",
                "--build",
                "--branch",
                "--password",
            ],
            switches: SWITCHES,
            joined: None,
        },
        "save-sync" => Spec {
            positionals: 2,
            valued: &["--os", "--ts", "--name"],
            switches: &[
                "--skip-upload",
                "--skip-download",
                "--force-upload",
                "--force-download",
            ],
            joined: None,
        },
        "redist" => Spec {
            positionals: 0,
            valued: &["--ids", "--path", "--max-workers"],
            switches: &[],
            joined: None,
        },
        _ => return None,
    })
}

/// A call read back without its order.
#[derive(Default)]
struct Decoded {
    positionals: Vec<String>,
    values: HashMap<String, String>,
    switches: Vec<String>,
    joined: Option<String>,
}

impl Decoded {
    fn value(&self, flag: &str) -> Result<String, String> {
        self.values
            .get(flag)
            .cloned()
            .ok_or_else(|| format!("no {flag}"))
    }

    fn optional(&self, flag: &str) -> Option<String> {
        self.values.get(flag).cloned()
    }

    fn secret(&self, flag: &str) -> Option<Secret> {
        self.values.get(flag).map(|v| Secret::new(v.clone()))
    }

    fn workers(&self) -> Result<Option<f64>, String> {
        self.values
            .get("--max-workers")
            .map(|n| n.parse::<f64>().map_err(|_| format!("--max-workers {n}")))
            .transpose()
    }

    fn has(&self, switch: &str) -> bool {
        self.switches.iter().any(|s| s == switch)
    }
}

/// Reads the words after the subcommand by the spec. Failing words name the case and the index in the whole tail.
fn read_words(name: &str, tail: &[String], spec: &Spec) -> Result<Decoded, String> {
    let mut decoded = Decoded::default();
    let mut at = 1;
    while at < tail.len() {
        let word = tail[at].as_str();
        let here = |what: &str| format!("{name}: word {at} {word:?}: {what}");
        if decoded.positionals.len() < spec.positionals && !word.starts_with('-') {
            decoded.positionals.push(word.to_string());
        } else if spec.valued.contains(&word) {
            let value = tail
                .get(at + 1)
                .ok_or_else(|| here("a flag with no value"))?;
            if decoded
                .values
                .insert(word.to_string(), value.clone())
                .is_some()
            {
                return Err(here("a flag given twice"));
            }
            at += 1;
        } else if spec.switches.contains(&word) {
            if decoded.has(word) {
                return Err(here("a switch given twice"));
            }
            decoded.switches.push(word.to_string());
        } else if let Some(rest) = spec.joined.and_then(|p| word.strip_prefix(p)) {
            if decoded.joined.replace(rest.to_string()).is_some() {
                return Err(here("a joined flag given twice"));
            }
        } else {
            return Err(here("an unknown word"));
        }
        at += 1;
    }
    if decoded.positionals.len() != spec.positionals {
        return Err(format!(
            "{name}: {} positionals of {}",
            decoded.positionals.len(),
            spec.positionals
        ));
    }
    Ok(decoded)
}

/// The command a recorded tail (the words after `--auth-config-path <auth.json>`) stands for.
pub fn decode(name: &str, tail: &[String]) -> Result<GogdlCommand, String> {
    let first = tail.first().ok_or_else(|| format!("{name}: no words"))?;
    if first == "--version" {
        return if tail.len() == 1 {
            Ok(GogdlCommand::Version)
        } else {
            Err(format!("{name}: word 1: a word after --version"))
        };
    }
    let spec =
        spec(first).ok_or_else(|| format!("{name}: word 0 {first:?}: no such subcommand"))?;
    let d = read_words(name, tail, &spec).map_err(|e| format!("{e} (in {first})"))?;
    let dlcs_of = |d: &Decoded| -> Vec<String> {
        d.optional("--dlcs")
            .map(|ids| ids.split(',').map(str::to_string).collect())
            .unwrap_or_default()
    };
    let one_switch = |d: &Decoded| -> Result<bool, String> {
        match (d.has("--with-dlcs"), d.has("--skip-dlcs")) {
            (true, false) => Ok(true),
            (false, true) => Ok(false),
            _ => Err(format!(
                "{name}: not exactly one of --with-dlcs and --skip-dlcs"
            )),
        }
    };
    Ok(match first.as_str() {
        "auth" => match d.optional("--code") {
            Some(code) => GogdlCommand::AuthCode {
                code: Secret::new(code),
            },
            None => GogdlCommand::Auth,
        },
        "info" => GogdlCommand::Info(InfoArgs {
            app: d.positionals[0].clone(),
            os: d.value("--os")?,
            branch: d.optional("--branch"),
            build: d.optional("--build"),
            password: d.secret("--password"),
        }),
        "import" => GogdlCommand::Import {
            folder: d.positionals[0].clone(),
        },
        "download" => {
            let with = one_switch(&d)?;
            let ids = dlcs_of(&d);
            if with != d.values.contains_key("--dlcs") {
                return Err(format!("{name}: --dlcs does not match the DLC switch"));
            }
            GogdlCommand::Download(DownloadArgs {
                app: d.positionals[0].clone(),
                platform: d.value("--platform")?,
                path: d.value("--path")?,
                support: d.value("--support")?,
                dlcs: if with { Dlcs::With(ids) } else { Dlcs::Skip },
                lang: d.value("--lang")?,
                build: d.optional("--build"),
                branch: d.optional("--branch"),
                max_workers: d.workers()?,
                password: d.secret("--password"),
            })
        }
        "repair" => GogdlCommand::Repair(RepairArgs {
            app: d.positionals[0].clone(),
            platform: d.value("--platform")?,
            path: d.value("--path")?,
            support: d.value("--support")?,
            with_dlcs: one_switch(&d)?,
            lang: d.value("--lang")?,
            build_id: d.joined.clone().ok_or_else(|| format!("{name}: no -b="))?,
            max_workers: d.workers()?,
            password: d.secret("--password"),
        }),
        "update" => GogdlCommand::Update(UpdateArgs {
            app: d.positionals[0].clone(),
            platform: d.value("--platform")?,
            path: d.value("--path")?,
            support: d.value("--support")?,
            with_dlcs: one_switch(&d)?,
            lang: d.value("--lang")?,
            dlcs: dlcs_of(&d),
            max_workers: d.workers()?,
            build: d.optional("--build"),
            branch: d.optional("--branch"),
            password: d.secret("--password"),
        }),
        "save-sync" => {
            let flag = match d.switches.as_slice() {
                [] => None,
                [one] => SaveSyncFlag::from_word(one),
                _ => return Err(format!("{name}: two direction words")),
            };
            GogdlCommand::SaveSync(SaveSyncArgs {
                location: d.positionals[0].clone(),
                app: d.positionals[1].clone(),
                os: d.value("--os")?,
                ts: d.value("--ts")?,
                name: d.value("--name")?,
                flag,
            })
        }
        "redist" => GogdlCommand::Redist(RedistArgs {
            ids: d.value("--ids")?.split(',').map(str::to_string).collect(),
            path: d.value("--path")?,
            max_workers: d.workers()?,
        }),
        other => return Err(format!("{name}: {other} has no decoder")),
    })
}
