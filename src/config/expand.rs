//! `${VAR}` expansion of the config text, before the YAML parse.

use anyhow::{Result, bail};
use std::collections::BTreeMap;
use std::path::Path;

const CONFIG_DIR_VAR: &str = "BDDKIT_CONFIG_DIR";
const APP_ENV_VAR: &str = "APP_ENV";

/// The value of `${BDDKIT_CONFIG_DIR}`: the config's folder, absolute (a
/// relative one would be useless to a command that runs elsewhere). Forward
/// slashes on Windows too: expansion is textual, so a backslash inside a
/// double-quoted YAML scalar would be read as an escape. `None` for a folder
/// that cannot be written into the config text, which then reads as unset.
pub(super) fn config_dir_value(config_dir: &Path) -> Option<String> {
    // `--config bddkit.yaml` has the parent "", which `absolute` rejects.
    let dir = if config_dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        config_dir
    };
    let dir = std::path::absolute(dir)
        .ok()?
        .into_os_string()
        .into_string()
        .ok()?;
    Some(if cfg!(windows) {
        dir.replace('\\', "/")
    } else {
        dir
    })
}

fn lookup(
    name: &str,
    env_map: &BTreeMap<String, String>,
    config_dir: Option<&str>,
    app_env: Option<&str>,
) -> Option<String> {
    if name == CONFIG_DIR_VAR {
        return config_dir.map(str::to_string);
    }
    if name == APP_ENV_VAR
        && let Some(app_env) = app_env
    {
        return Some(app_env.to_string());
    }
    std::env::var(name)
        .ok()
        .or_else(|| env_map.get(name).cloned())
}

/// What `${VAR}` reads, kept after the load for `@requires(env:NAME)`.
#[derive(Default)]
pub struct Environment {
    pub(super) layers: BTreeMap<String, String>,
    pub(super) config_dir: Option<String>,
    /// The resolved environment, the one whose layers were read.
    pub(super) app_env: Option<String>,
}

impl Environment {
    /// The value of `name`; an empty one counts as unset.
    pub fn get(&self, name: &str) -> Option<String> {
        lookup(
            name,
            &self.layers,
            self.config_dir.as_deref(),
            self.app_env.as_deref(),
        )
        .filter(|value| !value.is_empty())
    }
}

/// Says nothing: the layers hold secrets.
impl std::fmt::Debug for Environment {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Environment(..)")
    }
}

/// Expands environment variables docker-compose style:
/// `$VAR`/`${VAR}` (error if unset), `${VAR:-def}` (value, or def if
/// unset/empty), `${VAR-def}` (def only if unset), `${VAR:?msg}`/`${VAR?msg}`
/// (error with message msg, symmetric to `-`), `${VAR:+alt}`/`${VAR+alt}`
/// (alt if set, symmetric to `-`), `$$` as a literal `$`. Value lookup: the
/// process's real environment variable, then `env_map` (the `.env` layers) —
/// the real one always wins. Two names are exceptions: `BDDKIT_CONFIG_DIR` is
/// `config_dir` and `APP_ENV` is `app_env` (the environment whose layers were
/// read, the `dev` default included), and nothing a user sets can replace
/// either. `app_env` is `None` only where no environment was resolved (tests).
///
/// ponytail: `arg` (the default/alt/msg text) is taken as-is, without
/// recursively expanding `${...}` inside it (docker compose can do this,
/// this project's configs never needed it). Upgrade if needed: recursively
/// run `expand_env` over the extracted `arg` before use.
pub(super) fn expand_env(
    src: &str,
    env_map: &BTreeMap<String, String>,
    config_dir: Option<&str>,
    app_env: Option<&str>,
) -> Result<String> {
    let re = crate::constant::regex(
        r"\$\$|\$\{(?P<name>[A-Za-z_][A-Za-z0-9_]*)(?:(?P<op>:-|-|:\?|\?|:\+|\+)(?P<arg>[^}]*))?\}|\$(?P<bare>[A-Za-z_][A-Za-z0-9_]*)",
    );

    let lookup = |name: &str| lookup(name, env_map, config_dir, app_env);

    let mut out = String::with_capacity(src.len());
    let mut last = 0usize;
    for c in re.captures_iter(src) {
        let m = c.get_match();
        out.push_str(&src[last..m.start()]);
        last = m.end();

        if m.as_str() == "$$" {
            out.push('$');
            continue;
        }

        let Some(name) = c
            .name("name")
            .or_else(|| c.name("bare"))
            .map(|m| m.as_str())
        else {
            unreachable!("`$$` is handled above, every other alternative names the variable");
        };
        let op = c.name("op").map(|o| o.as_str());
        let arg = c.name("arg").map_or("", |a| a.as_str());
        let value = lookup(name);

        let resolved = match op {
            None => match value {
                Some(v) => v,
                None => {
                    bail!("environment variable {name} is not set but is referenced in the config")
                }
            },
            Some(":-") => match value {
                Some(v) if !v.is_empty() => v,
                _ => arg.to_string(),
            },
            Some("-") => value.unwrap_or_else(|| arg.to_string()),
            Some(":?") => match value {
                Some(v) if !v.is_empty() => v,
                _ => bail!("{}", default_missing_message(name, arg)),
            },
            Some("?") => match value {
                Some(v) => v,
                None => bail!("{}", default_missing_message(name, arg)),
            },
            Some(":+") => match value {
                Some(v) if !v.is_empty() => arg.to_string(),
                _ => String::new(),
            },
            Some("+") => match value {
                Some(_) => arg.to_string(),
                None => String::new(),
            },
            Some(other) => {
                unreachable!("the regex only captures known operators, got {other:?}")
            }
        };
        out.push_str(&resolved);
    }
    out.push_str(&src[last..]);
    Ok(out)
}

/// Error message for `:?`/`?`: the custom text if given, otherwise the
/// standard wording (symmetric to the message for bare `${VAR}`).
fn default_missing_message(name: &str, custom: &str) -> String {
    if custom.is_empty() {
        format!("environment variable {name} is not set but is referenced in the config")
    } else {
        custom.to_string()
    }
}
