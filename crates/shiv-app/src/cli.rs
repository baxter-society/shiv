//! Command-line flag and subcommand parsing for `shiv`.

use std::path::PathBuf;

use crate::link_target::is_manager_uri;

/// Headless CLI subcommands executed before opening the GUI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliCommand {
    /// Sync mounts (optionally switching profile first), repair if needed, and launch Deadlock.
    Launch {
        profile: Option<String>,
        vanilla: bool,
        no_fix: bool,
    },
    /// Print game path, active profile, mount health, and conflict counts.
    Status,
    /// List installed mods (and optionally file conflict pairs).
    List { conflicts: bool },
    /// Enable an installed mod by id or name.
    Enable { target: String },
    /// Disable an installed mod by id or name.
    Disable { target: String },
    /// Uninstall an installed mod by id or name.
    Remove { target: String },
    /// Install a local mod archive/VPK or remote URL/1-click link.
    Install {
        source: String,
        file: Option<String>,
    },
    /// Scan (and optionally apply) mod repairs for the current Deadlock build.
    Repair { apply: bool },
    /// Update installed catalog mods and CompLock packs/config.
    Update,
    /// Check for and apply a new Shiv release.
    SelfUpdate { check: bool },
    /// Print CompLock pack status and config state.
    ComplockStatus,
    /// Refresh CompLock pack metadata and update installed CompLock packs/config.
    ComplockUpdate,
    /// List available profiles.
    ProfilesList,
    /// Switch to a profile by id or exact name.
    ProfilesSwitch { target: String },
    /// Export a profile as a portable `mp1:` share code.
    ProfileExportCode {
        target: String,
        include_gameinfo: bool,
        include_crosshair: bool,
    },
    /// Export a profile as a `.modprofile.json` file.
    ProfileExportFile {
        target: String,
        path: PathBuf,
        include_gameinfo: bool,
        include_crosshair: bool,
    },
    /// Import a profile from an `mp1:` share code or `.modprofile(.json)` file.
    ProfileImport {
        source: String,
        name: Option<String>,
    },
    /// Run Discord Rich Presence headlessly until Deadlock closes.
    Rpc,
    /// Launch Steam's `%command%` with `-condebug` and run Discord Rich Presence headlessly.
    LaunchWithCommand(Vec<String>),
}

/// What the command line asks for.
#[derive(Debug, PartialEq, Eq)]
pub enum Cli {
    /// Open the window, optionally forwarding a 1-click URI.
    Run { uri: Option<String> },
    /// Run a headless subcommand and exit.
    Command(CliCommand),
    /// Print this to stdout and exit 0.
    Print(String),
    /// Print this to stderr and exit 2.
    Fail(String),
}

const USAGE: &str = "\
Shiv — minimal mod manager for Deadlock

USAGE:
    shiv [OPTIONS]
    shiv <URI>
    shiv <SUBCOMMAND>

OPTIONS:
    -h, --help       Print help
    -V, --version    Print version

SUBCOMMANDS:
    launch [--profile <name|id>] [--vanilla] [--no-fix]
        Sync shard mounts, auto-repair if enabled, launch Deadlock, and exit
    status
        Print game root, active profile, health, and installed mod counts
    list [--conflicts]
        List installed mods and optionally show conflicting VPK file pairs
    enable <mod>
        Enable an installed mod by id or name
    disable <mod>
        Disable an installed mod by id or name
    remove <mod>
        Uninstall an installed mod by id or name
    install <path|url> [--file <name|index>]
        Install a local .vpk/.zip/.7z/.rar or a GameBanana / 1-click / direct URL
    repair [--apply]
        Scan installed mods for Valve-patch breakages (apply fixes with --apply)
    update
        Update installed catalog mods and CompLock packs/config
    complock status | update
        Inspect or update installed CompLock packs and gameinfo.gi config
    self-update [--check]
        Check for and install the latest Shiv release
    profiles list
        List local mod profiles
    profiles switch <name|id>
        Activate another local mod profile
    profile export-code <name|id> [--include-gameinfo] [--include-crosshair]
        Print a portable mp1: share code for a profile
    profile export-file <name|id> <path> [--include-gameinfo] [--include-crosshair]
        Write a portable .modprofile.json file for a profile
    profile import <code-or-path> [--name <name>]
        Import a profile from an mp1: share code or .modprofile(.json) file
    rpc | --rpc
        Run Discord Rich Presence headlessly until Deadlock closes
    --launch-with-command -- <cmd...>
        Launch Steam's %command% with -condebug and run headless Discord RPC";

/// Parse `args` (argv\[1..\]) into [`Cli`].
#[must_use]
pub fn parse<I, S>(args: I, version: &str) -> Cli
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let items: Vec<String> = args.into_iter().map(|s| s.as_ref().to_owned()).collect();
    if items.is_empty() || (items.len() == 1 && items[0].starts_with("-psn_")) {
        return Cli::Run { uri: None };
    }

    let first = items[0].as_str();
    match first {
        "-h" | "--help" => {
            if items.len() == 1 {
                Cli::Print(USAGE.to_owned())
            } else {
                Cli::Fail(format!("unexpected argument: {}", items[1]))
            }
        }
        "-V" | "--version" => {
            if items.len() == 1 {
                Cli::Print(format!("shiv {version}"))
            } else {
                Cli::Fail(format!("unexpected argument: {}", items[1]))
            }
        }
        "launch" => parse_launch(&items[1..]),
        "status" => {
            if items.len() == 1 {
                Cli::Command(CliCommand::Status)
            } else {
                Cli::Fail(format!("unexpected argument to `status`: {}", items[1]))
            }
        }
        "list" => parse_list(&items[1..]),
        "enable" => parse_mod_target("enable", &items[1..], |target| CliCommand::Enable {
            target,
        }),
        "disable" => parse_mod_target("disable", &items[1..], |target| CliCommand::Disable {
            target,
        }),
        "remove" | "uninstall" => parse_mod_target("remove", &items[1..], |target| {
            CliCommand::Remove { target }
        }),
        "install" => parse_install(&items[1..]),
        "repair" => parse_repair(&items[1..]),
        "update" => {
            if items.len() == 1 {
                Cli::Command(CliCommand::Update)
            } else {
                Cli::Fail(format!("unexpected argument to `update`: {}", items[1]))
            }
        }
        "self-update" => parse_self_update(&items[1..]),
        "complock" => parse_complock(&items[1..]),
        "profile" | "profiles" => parse_profiles(&items[1..]),
        "rpc" | "--rpc" => {
            if items.len() == 1 {
                Cli::Command(CliCommand::Rpc)
            } else {
                Cli::Fail(format!("unexpected argument to `rpc`: {}", items[1]))
            }
        }
        "--launch-with-command" => parse_launch_with_command(&items[1..]),
        other if items.len() == 1 && is_manager_uri(other) => Cli::Run {
            uri: Some(other.to_owned()),
        },
        other => Cli::Fail(format!("unknown argument: {other}\n\n{USAGE}")),
    }
}

fn parse_launch(args: &[String]) -> Cli {
    let mut profile = None;
    let mut vanilla = false;
    let mut no_fix = false;
    let mut idx = 0;
    while idx < args.len() {
        match args[idx].as_str() {
            "--vanilla" => vanilla = true,
            "--no-fix" => no_fix = true,
            "--profile" => {
                idx += 1;
                let Some(val) = args.get(idx) else {
                    return Cli::Fail("--profile requires a value".to_owned());
                };
                profile = Some(val.clone());
            }
            arg if arg.starts_with("--profile=") => {
                let val = &arg["--profile=".len()..];
                if val.is_empty() {
                    return Cli::Fail("--profile requires a non-empty value".to_owned());
                }
                profile = Some(val.to_owned());
            }
            "-h" | "--help" => return Cli::Print(USAGE.to_owned()),
            other => return Cli::Fail(format!("unknown option for `launch`: {other}")),
        }
        idx += 1;
    }
    Cli::Command(CliCommand::Launch {
        profile,
        vanilla,
        no_fix,
    })
}

fn parse_repair(args: &[String]) -> Cli {
    let mut apply = false;
    for arg in args {
        match arg.as_str() {
            "--apply" => apply = true,
            "-h" | "--help" => return Cli::Print(USAGE.to_owned()),
            other => return Cli::Fail(format!("unknown option for `repair`: {other}")),
        }
    }
    Cli::Command(CliCommand::Repair { apply })
}

fn parse_list(args: &[String]) -> Cli {
    let mut conflicts = false;
    for arg in args {
        match arg.as_str() {
            "--conflicts" => conflicts = true,
            "-h" | "--help" => return Cli::Print(USAGE.to_owned()),
            other => return Cli::Fail(format!("unknown option for `list`: {other}")),
        }
    }
    Cli::Command(CliCommand::List { conflicts })
}

fn parse_mod_target<F>(verb: &str, args: &[String], build: F) -> Cli
where
    F: FnOnce(String) -> CliCommand,
{
    match args {
        [flag] if flag == "-h" || flag == "--help" => Cli::Print(USAGE.to_owned()),
        [target] if !target.trim().is_empty() && !target.starts_with('-') => {
            Cli::Command(build(target.clone()))
        }
        [] => Cli::Fail(format!("`{verb}` requires a mod name or id")),
        [other] => Cli::Fail(format!("invalid argument for `{verb}`: {other}")),
        _ => Cli::Fail(format!("too many arguments for `{verb}`")),
    }
}

fn parse_install(args: &[String]) -> Cli {
    let mut source: Option<String> = None;
    let mut file: Option<String> = None;
    let mut idx = 0;
    while idx < args.len() {
        match args[idx].as_str() {
            "--file" => {
                idx += 1;
                let Some(val) = args.get(idx) else {
                    return Cli::Fail("--file requires a value".to_owned());
                };
                if val.trim().is_empty() {
                    return Cli::Fail("--file requires a non-empty value".to_owned());
                }
                file = Some(val.clone());
            }
            arg if arg.starts_with("--file=") => {
                let val = &arg["--file=".len()..];
                if val.trim().is_empty() {
                    return Cli::Fail("--file requires a non-empty value".to_owned());
                }
                file = Some(val.to_owned());
            }
            "-h" | "--help" => return Cli::Print(USAGE.to_owned()),
            other if other.starts_with('-') => {
                return Cli::Fail(format!("unknown option for `install`: {other}"));
            }
            other if !other.trim().is_empty() && source.is_none() => {
                source = Some(other.to_owned());
            }
            other => {
                return Cli::Fail(format!("unexpected argument to `install`: {other}"));
            }
        }
        idx += 1;
    }
    let Some(source) = source else {
        return Cli::Fail("`install` requires a local path or URL".to_owned());
    };
    Cli::Command(CliCommand::Install { source, file })
}

fn parse_self_update(args: &[String]) -> Cli {
    let mut check = false;
    for arg in args {
        match arg.as_str() {
            "--check" => check = true,
            "-h" | "--help" => return Cli::Print(USAGE.to_owned()),
            other => return Cli::Fail(format!("unknown option for `self-update`: {other}")),
        }
    }
    Cli::Command(CliCommand::SelfUpdate { check })
}

fn parse_complock(args: &[String]) -> Cli {
    match args {
        [sub] if sub == "status" => Cli::Command(CliCommand::ComplockStatus),
        [sub] if sub == "update" => Cli::Command(CliCommand::ComplockUpdate),
        [flag] if flag == "-h" || flag == "--help" => Cli::Print(USAGE.to_owned()),
        _ => Cli::Fail(format!(
            "`complock` requires `status` or `update`\n\n{USAGE}"
        )),
    }
}

fn parse_profiles(args: &[String]) -> Cli {
    let Some((sub, rest)) = args.split_first() else {
        return Cli::Fail(format!("invalid arguments for `profiles`\n\n{USAGE}"));
    };
    match sub.as_str() {
        "list" if rest.is_empty() => Cli::Command(CliCommand::ProfilesList),
        "switch" => match rest {
            [target] if !target.trim().is_empty() => Cli::Command(CliCommand::ProfilesSwitch {
                target: target.clone(),
            }),
            _ => Cli::Fail(format!(
                "invalid arguments for `profiles switch`\n\n{USAGE}"
            )),
        },
        "export-code" => parse_profile_export_code(rest),
        "export-file" => parse_profile_export_file(rest),
        "import" => parse_profile_import(rest),
        "-h" | "--help" if rest.is_empty() => Cli::Print(USAGE.to_owned()),
        _ => Cli::Fail(format!("invalid arguments for `profiles`\n\n{USAGE}")),
    }
}

fn parse_profile_export_code(args: &[String]) -> Cli {
    let mut target: Option<String> = None;
    let mut include_gameinfo = false;
    let mut include_crosshair = false;
    for arg in args {
        match arg.as_str() {
            "--include-gameinfo" => include_gameinfo = true,
            "--include-crosshair" => include_crosshair = true,
            "-h" | "--help" => return Cli::Print(USAGE.to_owned()),
            other if other.starts_with('-') => {
                return Cli::Fail(format!("unknown option for `profile export-code`: {other}"));
            }
            other if !other.trim().is_empty() && target.is_none() => {
                target = Some(other.to_owned());
            }
            other => {
                return Cli::Fail(format!(
                    "unexpected argument to `profile export-code`: {other}"
                ));
            }
        }
    }
    let Some(target) = target else {
        return Cli::Fail("`profile export-code` requires a profile name or id".to_owned());
    };
    Cli::Command(CliCommand::ProfileExportCode {
        target,
        include_gameinfo,
        include_crosshair,
    })
}

fn parse_profile_export_file(args: &[String]) -> Cli {
    let mut target: Option<String> = None;
    let mut path: Option<PathBuf> = None;
    let mut include_gameinfo = false;
    let mut include_crosshair = false;
    for arg in args {
        match arg.as_str() {
            "--include-gameinfo" => include_gameinfo = true,
            "--include-crosshair" => include_crosshair = true,
            "-h" | "--help" => return Cli::Print(USAGE.to_owned()),
            other if other.starts_with('-') => {
                return Cli::Fail(format!("unknown option for `profile export-file`: {other}"));
            }
            other if !other.trim().is_empty() && target.is_none() => {
                target = Some(other.to_owned());
            }
            other if !other.trim().is_empty() && path.is_none() => {
                path = Some(PathBuf::from(other));
            }
            other => {
                return Cli::Fail(format!(
                    "unexpected argument to `profile export-file`: {other}"
                ));
            }
        }
    }
    let (Some(target), Some(path)) = (target, path) else {
        return Cli::Fail(
            "`profile export-file` requires a profile name/id and output path".to_owned(),
        );
    };
    Cli::Command(CliCommand::ProfileExportFile {
        target,
        path,
        include_gameinfo,
        include_crosshair,
    })
}

fn parse_profile_import(args: &[String]) -> Cli {
    let mut source: Option<String> = None;
    let mut name: Option<String> = None;
    let mut idx = 0;
    while idx < args.len() {
        match args[idx].as_str() {
            "--name" => {
                idx += 1;
                let Some(val) = args.get(idx) else {
                    return Cli::Fail("--name requires a value".to_owned());
                };
                if val.trim().is_empty() {
                    return Cli::Fail("--name requires a non-empty value".to_owned());
                }
                name = Some(val.clone());
            }
            arg if arg.starts_with("--name=") => {
                let val = &arg["--name=".len()..];
                if val.trim().is_empty() {
                    return Cli::Fail("--name requires a non-empty value".to_owned());
                }
                name = Some(val.to_owned());
            }
            "-h" | "--help" => return Cli::Print(USAGE.to_owned()),
            other if other.starts_with('-') => {
                return Cli::Fail(format!("unknown option for `profile import`: {other}"));
            }
            other if !other.trim().is_empty() && source.is_none() => {
                source = Some(other.to_owned());
            }
            other => {
                return Cli::Fail(format!("unexpected argument to `profile import`: {other}"));
            }
        }
        idx += 1;
    }
    let Some(source) = source else {
        return Cli::Fail(
            "`profile import` requires an mp1: share code or .modprofile(.json) path".to_owned(),
        );
    };
    Cli::Command(CliCommand::ProfileImport { source, name })
}

fn parse_launch_with_command(args: &[String]) -> Cli {
    let Some(sep) = args.iter().position(|a| a == "--") else {
        return Cli::Fail(format!(
            "--launch-with-command requires `-- <command>`\n\n{USAGE}"
        ));
    };
    let cmd = args[sep + 1..].to_vec();
    if cmd.is_empty() {
        return Cli::Fail(format!(
            "--launch-with-command requires a command after `--`\n\n{USAGE}"
        ));
    }
    Cli::Command(CliCommand::LaunchWithCommand(cmd))
}

#[cfg(test)]
mod tests {
    use super::{Cli, CliCommand, parse};

    #[test]
    fn no_args_runs_gui() {
        assert_eq!(parse::<[&str; 0], _>([], "0.1.0"), Cli::Run { uri: None });
        assert_eq!(parse(["-psn_0_12345"], "0.1.0"), Cli::Run { uri: None });
    }

    #[test]
    fn uri_arg_runs_gui_with_uri() {
        assert_eq!(
            parse(["gb1click://Mod,42,1"], "0.1.0"),
            Cli::Run {
                uri: Some("gb1click://Mod,42,1".to_owned())
            }
        );
    }

    #[test]
    fn help_and_version_print() {
        assert!(matches!(parse(["--help"], "0.1.0"), Cli::Print(s) if s.contains("USAGE")));
        assert!(matches!(parse(["-h"], "0.1.0"), Cli::Print(s) if s.contains("USAGE")));
        assert_eq!(
            parse(["--version"], "0.1.0"),
            Cli::Print("shiv 0.1.0".to_owned())
        );
        assert_eq!(parse(["-V"], "0.1.0"), Cli::Print("shiv 0.1.0".to_owned()));
    }

    #[test]
    fn subcommands_parse() {
        assert_eq!(
            parse(["launch", "--profile", "comp", "--no-fix"], "0.1.0"),
            Cli::Command(CliCommand::Launch {
                profile: Some("comp".to_owned()),
                vanilla: false,
                no_fix: true,
            })
        );
        assert_eq!(
            parse(["launch", "--vanilla"], "0.1.0"),
            Cli::Command(CliCommand::Launch {
                profile: None,
                vanilla: true,
                no_fix: false,
            })
        );
        assert_eq!(parse(["status"], "0.1.0"), Cli::Command(CliCommand::Status));
        assert_eq!(
            parse(["repair", "--apply"], "0.1.0"),
            Cli::Command(CliCommand::Repair { apply: true })
        );
        assert_eq!(parse(["update"], "0.1.0"), Cli::Command(CliCommand::Update));
        assert_eq!(
            parse(["profiles", "list"], "0.1.0"),
            Cli::Command(CliCommand::ProfilesList)
        );
        assert_eq!(
            parse(["profiles", "switch", "sweat"], "0.1.0"),
            Cli::Command(CliCommand::ProfilesSwitch {
                target: "sweat".to_owned()
            })
        );
        assert_eq!(parse(["rpc"], "0.1.0"), Cli::Command(CliCommand::Rpc));
        assert_eq!(parse(["--rpc"], "0.1.0"), Cli::Command(CliCommand::Rpc));
        assert_eq!(
            parse(
                ["--launch-with-command", "--", "deadlock", "-novid"],
                "0.1.0"
            ),
            Cli::Command(CliCommand::LaunchWithCommand(vec![
                "deadlock".to_owned(),
                "-novid".to_owned(),
            ]))
        );
    }

    #[test]
    fn unknown_flag_fails() {
        assert!(matches!(parse(["--bogus"], "0.1.0"), Cli::Fail(_)));
        assert!(matches!(parse(["--help", "extra"], "0.1.0"), Cli::Fail(_)));
        assert!(matches!(
            parse(["launch", "--profile"], "0.1.0"),
            Cli::Fail(_)
        ));
        assert!(matches!(
            parse(["--launch-with-command"], "0.1.0"),
            Cli::Fail(_)
        ));
        assert!(matches!(
            parse(["--launch-with-command", "--"], "0.1.0"),
            Cli::Fail(_)
        ));
    }

    #[test]
    fn profile_export_and_import_parse() {
        assert_eq!(
            parse(["profile", "export-code", "comp"], "0.1.0"),
            Cli::Command(CliCommand::ProfileExportCode {
                target: "comp".to_owned(),
                include_gameinfo: false,
                include_crosshair: false,
            })
        );
        assert_eq!(
            parse(
                ["profile", "export-file", "comp", "out.modprofile.json"],
                "0.1.0"
            ),
            Cli::Command(CliCommand::ProfileExportFile {
                target: "comp".to_owned(),
                path: std::path::PathBuf::from("out.modprofile.json"),
                include_gameinfo: false,
                include_crosshair: false,
            })
        );
        assert_eq!(
            parse(
                [
                    "profile",
                    "import",
                    "mp1:H4sIAAAAAAAA",
                    "--name",
                    "Imported"
                ],
                "0.1.0"
            ),
            Cli::Command(CliCommand::ProfileImport {
                source: "mp1:H4sIAAAAAAAA".to_owned(),
                name: Some("Imported".to_owned()),
            })
        );
        assert!(matches!(
            parse(["profile", "export-code"], "0.1.0"),
            Cli::Fail(_)
        ));
        assert!(matches!(
            parse(["profile", "export-file", "comp"], "0.1.0"),
            Cli::Fail(_)
        ));
        assert!(matches!(
            parse(["profile", "import"], "0.1.0"),
            Cli::Fail(_)
        ));
        assert!(matches!(
            parse(["profile", "import", "mp1:abc", "--name"], "0.1.0"),
            Cli::Fail(_)
        ));
    }

    #[test]
    fn mod_management_self_update_and_complock_parse() {
        assert_eq!(
            parse(["list"], "0.1.0"),
            Cli::Command(CliCommand::List { conflicts: false })
        );
        assert_eq!(
            parse(["list", "--conflicts"], "0.1.0"),
            Cli::Command(CliCommand::List { conflicts: true })
        );
        assert!(matches!(parse(["list", "--bogus"], "0.1.0"), Cli::Fail(_)));

        assert_eq!(
            parse(["enable", "hud-mod"], "0.1.0"),
            Cli::Command(CliCommand::Enable {
                target: "hud-mod".to_owned(),
            })
        );
        assert_eq!(
            parse(["disable", "hud-mod"], "0.1.0"),
            Cli::Command(CliCommand::Disable {
                target: "hud-mod".to_owned(),
            })
        );
        assert_eq!(
            parse(["remove", "hud-mod"], "0.1.0"),
            Cli::Command(CliCommand::Remove {
                target: "hud-mod".to_owned(),
            })
        );
        assert_eq!(
            parse(["uninstall", "hud-mod"], "0.1.0"),
            Cli::Command(CliCommand::Remove {
                target: "hud-mod".to_owned(),
            })
        );
        assert!(matches!(parse(["enable"], "0.1.0"), Cli::Fail(_)));
        assert!(matches!(parse(["remove", "a", "b"], "0.1.0"), Cli::Fail(_)));

        assert_eq!(
            parse(["install", "./mod.vpk"], "0.1.0"),
            Cli::Command(CliCommand::Install {
                source: "./mod.vpk".to_owned(),
                file: None,
            })
        );
        assert_eq!(
            parse(
                [
                    "install",
                    "https://gamebanana.com/mods/12345",
                    "--file",
                    "2"
                ],
                "0.1.0"
            ),
            Cli::Command(CliCommand::Install {
                source: "https://gamebanana.com/mods/12345".to_owned(),
                file: Some("2".to_owned()),
            })
        );
        assert_eq!(
            parse(
                ["install", "https://example.com/a.zip", "--file=main.zip"],
                "0.1.0"
            ),
            Cli::Command(CliCommand::Install {
                source: "https://example.com/a.zip".to_owned(),
                file: Some("main.zip".to_owned()),
            })
        );
        assert!(matches!(parse(["install"], "0.1.0"), Cli::Fail(_)));
        assert!(matches!(
            parse(["install", "a.vpk", "--file"], "0.1.0"),
            Cli::Fail(_)
        ));

        assert_eq!(
            parse(["self-update"], "0.1.0"),
            Cli::Command(CliCommand::SelfUpdate { check: false })
        );
        assert_eq!(
            parse(["self-update", "--check"], "0.1.0"),
            Cli::Command(CliCommand::SelfUpdate { check: true })
        );
        assert!(matches!(
            parse(["self-update", "--bogus"], "0.1.0"),
            Cli::Fail(_)
        ));

        assert_eq!(
            parse(["complock", "status"], "0.1.0"),
            Cli::Command(CliCommand::ComplockStatus)
        );
        assert_eq!(
            parse(["complock", "update"], "0.1.0"),
            Cli::Command(CliCommand::ComplockUpdate)
        );
        assert!(matches!(parse(["complock"], "0.1.0"), Cli::Fail(_)));
        assert!(matches!(
            parse(["complock", "bogus"], "0.1.0"),
            Cli::Fail(_)
        ));

        assert!(matches!(
            parse(["--help"], "0.1.0"),
            Cli::Print(s) if s.contains("self-update") && s.contains("complock") && s.contains("install")
        ));
    }
}
