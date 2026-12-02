//! Building the Java command line for a profile and supervising the process:
//! streaming its console into the launcher, keeping a log file, and shutting it
//! down cleanly.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use crate::accounts::Account;
use crate::error::{AppError, Result};
use crate::logs;
use crate::mc::install;
use crate::mc::version_json::{self, Library, VersionJson};
use crate::paths;
use crate::profiles::Profile;
use crate::progress::{GAME_LOG_EVENT, GAME_STATE_EVENT};
use crate::settings::Settings;
use crate::state::{lock, AppState, GameSession};

#[derive(Debug, Clone)]
pub struct PreparedLaunch {
    pub java: PathBuf,
    pub args: Vec<String>,
    pub main_class: String,
    pub game_dir: PathBuf,
    pub natives_dir: PathBuf,
    pub log_config: Option<PathBuf>,
}

pub struct LaunchInput<'a> {
    pub settings: &'a Settings,
    pub profile: &'a Profile,
    pub account: &'a Account,
    pub version: &'a VersionJson,
    pub version_id: &'a str,
    pub mc_root: &'a Path,
    pub game_dir: &'a Path,
    pub java_path: &'a Path,
    pub server_address: Option<&'a str>,
}

fn substitute(template: &str, vars: &HashMap<&str, String>) -> String {
    let mut output = template.to_string();
    for (key, value) in vars {
        output = output.replace(&format!("${{{key}}}"), value);
    }
    output
}

fn flatten_arguments(
    values: &[serde_json::Value],
    features: &HashMap<String, bool>,
) -> Vec<String> {
    let mut out = Vec::new();
    for value in values {
        if let Some(text) = value.as_str() {
            out.push(text.to_string());
            continue;
        }
        let allowed = value
            .get("rules")
            .and_then(|rules| serde_json::from_value::<Vec<version_json::Rule>>(rules.clone()).ok())
            .map(|rules| version_json::rules_allow(&rules, features))
            .unwrap_or(true);
        if !allowed {
            continue;
        }
        match value.get("value") {
            Some(serde_json::Value::String(text)) => out.push(text.clone()),
            Some(serde_json::Value::Array(items)) => {
                for item in items {
                    if let Some(text) = item.as_str() {
                        out.push(text.to_string());
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// Splits a legacy `minecraftArguments` string, honouring quotes.
fn split_legacy_arguments(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for ch in raw.chars() {
        match ch {
            '"' => quoted = !quoted,
            ' ' if !quoted => {
                if !current.is_empty() {
                    out.push(std::mem::take(&mut current));
                }
            }
            _ => current.push(ch),
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

fn strip_memory_flags(args: &[String]) -> Vec<String> {
    args.iter()
        .filter(|arg| !arg.starts_with("-Xmx") && !arg.starts_with("-Xms"))
        .cloned()
        .collect()
}

fn parse_server_address(address: &str) -> Result<(String, String)> {
    let mut parts = address.split(':');
    let host = parts.next().unwrap_or_default();
    let port = parts.next();
    if parts.next().is_some() || host.is_empty() || host.len() > 253 || address.trim() != address {
        return Err(AppError::msg("The server address is invalid"));
    }
    let valid_host = host.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && label.as_bytes()[0].is_ascii_alphanumeric()
            && label.as_bytes()[label.len() - 1].is_ascii_alphanumeric()
            && label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    });
    if !valid_host {
        return Err(AppError::msg("The server address is invalid"));
    }
    let port = match port {
        Some(value) => {
            let parsed = value
                .parse::<u16>()
                .ok()
                .filter(|port| *port > 0)
                .ok_or_else(|| AppError::msg("The server port must be between 1 and 65535"))?;
            parsed.to_string()
        }
        None => "25565".to_string(),
    };
    Ok((host.to_string(), port))
}

/// Resolves library metadata into its local Maven-repository path. Fabric and
/// Quilt metadata commonly publish a repository URL and Maven coordinates
/// without Mojang's `downloads.artifact` object.
fn library_classpath_path(library: &Library) -> Option<String> {
    library
        .downloads
        .as_ref()
        .and_then(|downloads| downloads.artifact.as_ref())
        .and_then(|artifact| artifact.path.clone())
        .or_else(|| version_json::maven_path(&library.name))
}

pub fn prepare(input: LaunchInput<'_>) -> Result<PreparedLaunch> {
    if input.version.main_class.trim().is_empty() {
        return Err(AppError::msg(
            "This version has no main class, so it cannot be launched",
        ));
    }

    let features = version_json::features();
    let natives_dir = install::natives_dir(input.mc_root, input.version_id);
    if !natives_dir.exists() {
        paths::ensure_dir(&natives_dir)?;
    }

    // Classpath: every allowed library plus the game jar. Loader metadata often
    // has no `downloads` block, so derive its Maven path from the coordinates.
    let libraries_root = input.mc_root.join("libraries");
    let mut classpath_entries: Vec<String> = Vec::new();
    for library in &input.version.libraries {
        if !version_json::rules_allow(&library.rules, &features) {
            continue;
        }
        let Some(relative) = library_classpath_path(library) else {
            continue;
        };
        let full = paths::ensure_within(&libraries_root, Path::new(&relative))?;
        if full.is_file() {
            classpath_entries.push(full.to_string_lossy().to_string());
        }
    }
    if input.version.main_class.starts_with("net.fabricmc.loader.")
        && !classpath_entries.iter().any(|entry| {
            entry.replace('\\', "/").contains("/net/fabricmc/fabric-loader/")
        })
    {
        return Err(AppError::msg(
            "The Fabric loader library is missing from this installation. Open Versions → Installed and choose Repair for this Fabric version.",
        ));
    }
    let client_jar = install::version_dir(input.mc_root, input.version_id)
        .join(format!("{}.jar", paths::sanitize_segment(input.version_id)));
    classpath_entries.push(client_jar.to_string_lossy().to_string());
    let separator = if cfg!(windows) { ";" } else { ":" };
    let classpath = classpath_entries.join(separator);

    let assets_root = input.mc_root.join("assets");
    let assets_index_name = input
        .version
        .asset_index
        .as_ref()
        .map(|index| index.id.clone())
        .or_else(|| input.version.assets.clone())
        .unwrap_or_else(|| "legacy".to_string());

    let log_config = input
        .version
        .logging
        .as_ref()
        .and_then(|logging| logging.client.as_ref())
        .and_then(|client| {
            let name = client
                .file
                .path
                .clone()
                .unwrap_or_else(|| format!("{}.xml", client.log_type));
            let path = assets_root
                .join("log_configs")
                .join(paths::sanitize_segment(&name));
            if path.exists() {
                Some(path)
            } else {
                None
            }
        });

    let min_ram = if input.profile.min_ram_mb > 0 {
        input.profile.min_ram_mb
    } else {
        input.settings.min_ram_mb
    };
    let max_ram = if input.profile.max_ram_mb > 0 {
        input.profile.max_ram_mb
    } else {
        input.settings.max_ram_mb
    };

    let mut vars: HashMap<&str, String> = HashMap::new();
    vars.insert("auth_player_name", input.account.name.clone());
    vars.insert("version_name", input.version_id.to_string());
    vars.insert(
        "game_directory",
        input.game_dir.to_string_lossy().to_string(),
    );
    vars.insert("assets_root", assets_root.to_string_lossy().to_string());
    vars.insert("game_assets", assets_root.join("virtual").to_string_lossy().to_string());
    vars.insert("assets_index_name", assets_index_name);
    vars.insert(
        "auth_uuid",
        input.account.uuid.replace('-', "").to_lowercase(),
    );
    vars.insert(
        "auth_access_token",
        input
            .account
            .access_token
            .clone()
            .filter(|token| !token.is_empty())
            .unwrap_or_else(|| "0".to_string()),
    );
    vars.insert("clientid", "nocturne".to_string());
    vars.insert(
        "auth_xuid",
        input.account.xuid.clone().unwrap_or_else(|| "0".to_string()),
    );
    vars.insert(
        "user_type",
        if input.account.kind == "microsoft" {
            "msa".to_string()
        } else {
            "legacy".to_string()
        },
    );
    vars.insert(
        "version_type",
        if input.version.version_type.is_empty() {
            "release".to_string()
        } else {
            input.version.version_type.clone()
        },
    );
    vars.insert(
        "natives_directory",
        natives_dir.to_string_lossy().to_string(),
    );
    vars.insert("launcher_name", "NOCTURNE".to_string());
    vars.insert(
        "launcher_version",
        env!("CARGO_PKG_VERSION").to_string(),
    );
    vars.insert("classpath", classpath.clone());
    vars.insert("resolution_width", "1280".to_string());
    vars.insert("resolution_height", "720".to_string());

    // JVM arguments
    let mut jvm_args: Vec<String> = vec![
        format!("-Xms{min_ram}M"),
        format!("-Xmx{max_ram}M"),
        format!("-Djava.library.path={}", natives_dir.to_string_lossy()),
    ];
    if let Some(config) = &log_config {
        jvm_args.push(format!(
            "-Dlog4j.configurationFile={}",
            config.to_string_lossy()
        ));
    }

    let modern_arguments = input.version.arguments.as_ref();
    let has_classpath_argument = modern_arguments
        .map(|args| {
            args.jvm
                .iter()
                .any(|value| value.as_str().map(|s| s.contains("${classpath}")).unwrap_or(false))
        })
        .unwrap_or(false);

    if let Some(arguments) = modern_arguments {
        for raw in flatten_arguments(&arguments.jvm, &features) {
            jvm_args.push(substitute(&raw, &vars));
        }
    }
    if !has_classpath_argument {
        jvm_args.push("-cp".to_string());
        jvm_args.push(classpath);
    }

    let user_jvm = split_legacy_arguments(&input.profile.jvm_args);
    let settings_jvm = if input.profile.jvm_args.trim().is_empty() {
        split_legacy_arguments(&input.settings.jvm_args)
    } else {
        Vec::new()
    };
    jvm_args.extend(strip_memory_flags(&user_jvm));
    jvm_args.extend(strip_memory_flags(&settings_jvm));

    // Game arguments
    let mut game_args: Vec<String> = match modern_arguments {
        Some(arguments) => flatten_arguments(&arguments.game, &features)
            .into_iter()
            .map(|raw| substitute(&raw, &vars))
            .collect(),
        None => split_legacy_arguments(
            input.version.minecraft_arguments.as_deref().unwrap_or_default(),
        )
        .into_iter()
        .map(|raw| substitute(&raw, &vars))
        .collect(),
    };
    let extra = if input.profile.extra_args.trim().is_empty() {
        input.settings.extra_game_args.clone()
    } else {
        input.profile.extra_args.clone()
    };
    for token in split_legacy_arguments(&extra) {
        game_args.push(substitute(&token, &vars));
    }
    if let Some(address) = input.server_address {
        let (host, port) = parse_server_address(address)?;
        game_args.extend(["--server".to_string(), host, "--port".to_string(), port]);
    }

    let mut args = jvm_args;
    args.push(input.version.main_class.clone());
    args.extend(game_args);

    Ok(PreparedLaunch {
        java: input.java_path.to_path_buf(),
        args,
        main_class: input.version.main_class.clone(),
        game_dir: input.game_dir.to_path_buf(),
        natives_dir,
        log_config,
    })
}

/// Launches the profile's Minecraft and streams its output.
pub async fn launch(
    app: &AppHandle,
    state: &AppState,
    profile_id: Option<&str>,
    server_address: Option<&str>,
) -> Result<u32> {
    let profile = match profile_id {
        Some(id) => {
            let store = lock(&state.profiles);
            store
                .profiles
                .iter()
                .find(|p| p.id == id)
                .cloned()
                .ok_or_else(|| AppError::msg("That profile no longer exists"))?
        }
        None => state
            .active_profile()
            .ok_or_else(|| AppError::msg("Create a profile before launching"))?,
    };
    launch_profile(app, state, profile, server_address).await
}

/// Launches a selected version without creating or changing a saved profile.
pub async fn launch_quick(app: &AppHandle, state: &AppState, version_id: &str) -> Result<u32> {
    if version_id.is_empty()
        || version_id.len() > 160
        || !version_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
    {
        return Err(AppError::msg("The Minecraft version id is invalid"));
    }
    let mc_version = crate::java::parse_mc_version(version_id)
        .map(|(major, minor, patch)| format!("{major}.{minor}.{patch}"))
        .unwrap_or_else(|| version_id.to_string());
    let profile = Profile {
        id: "quick-launch".into(),
        name: "Quick play".into(),
        mc_version,
        loader: "vanilla".into(),
        installed_version: Some(version_id.to_string()),
        isolated: false,
        ..Default::default()
    };
    launch_profile(app, state, profile, None).await
}

async fn launch_profile(
    app: &AppHandle,
    state: &AppState,
    profile: Profile,
    server_address: Option<&str>,
) -> Result<u32> {
    if state.is_game_running() {
        return Err(AppError::msg("Minecraft is already running"));
    }
    let settings = state.settings_snapshot();
    let version_id = profile
        .installed_version
        .clone()
        .unwrap_or_else(|| profile.mc_version.clone());
    if version_id.trim().is_empty() {
        return Err(AppError::msg("This profile has no Minecraft version"));
    }

    let mc_root = paths::minecraft_root(app, &settings)?;
    let jar = install::version_dir(&mc_root, &version_id)
        .join(format!("{}.jar", paths::sanitize_segment(&version_id)));
    if !jar.exists() {
        return Err(AppError::msg(format!(
            "Version {version_id} is not installed yet. Install it from the Versions page."
        )));
    }

    // Refresh online account sessions before launching.
    let mut account = state
        .active_account(profile.account_id.as_deref())
        .ok_or_else(|| {
            AppError::msg(
                "No account selected. Add a Microsoft, Ely.by or offline account on the Accounts page.",
            )
        })?;
    if account.kind == "microsoft" || account.kind == "elyby" {
        if account.kind == "elyby" {
            crate::elyby::refresh(&state.http, &mut account).await?;
        } else {
            crate::accounts::ensure_valid(&state.http, &settings.ms_client_id, &mut account).await?;
        }
        {
            let mut store = lock(&state.accounts);
            if let Some(existing) = store.accounts.iter_mut().find(|a| a.id == account.id) {
                *existing = account.clone();
            }
        }
        let _ = state.save_accounts(app);
    }
    let authlib_injector = if account.kind == "elyby" {
        Some(crate::elyby::ensure_authlib_injector(app, &state.http).await?)
    } else {
        None
    };

    let chain = install::resolve_chain(app, &settings, &state.http, &version_id).await?;
    let version = version_json::resolve(&chain);

    // Prefer the exact Java major published in Mojang's version metadata.
    let required = version
        .java_version
        .as_ref()
        .and_then(|java| java.major_version)
        .unwrap_or_else(|| crate::java::required_major(&profile.mc_version));
    let java_path = resolve_java(app, &settings, &profile, required).await?;

    let game_dir = crate::profiles::game_dir(app, &settings, &profile)?;
    paths::ensure_dir(&game_dir)?;

    let mut prepared = prepare(LaunchInput {
        settings: &settings,
        profile: &profile,
        account: &account,
        version: &version,
        version_id: &version_id,
        mc_root: &mc_root,
        game_dir: &game_dir,
        java_path: &java_path,
        server_address,
    })?;
    if let Some(injector) = authlib_injector {
        prepared.args.insert(
            0,
            format!("-javaagent:{}=ely.by", injector.to_string_lossy()),
        );
    }

    let log_path = logs::new_game_log_path(app, &profile.name)?;

    let mut command = tokio::process::Command::new(&prepared.java);
    command
        .args(&prepared.args)
        .current_dir(&prepared.game_dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(Stdio::null());
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);

    let mut child = command.spawn().map_err(|e| {
        AppError::msg(format!(
            "Java could not be started ({}): {e}",
            prepared.java.display()
        ))
    })?;

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let pid = child.id().unwrap_or_default();

    *state.child.lock().await = Some(child);
    *lock(&state.session) = Some(GameSession {
        profile_id: profile.id.clone(),
        profile_name: profile.name.clone(),
        pid,
        started_at: chrono::Utc::now().timestamp(),
        log_path: log_path.to_string_lossy().to_string(),
    });

    // Log pump: readers -> channel -> (buffer, file, UI), batched.
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<(String, String)>();
    if let Some(pipe) = stdout {
        let tx = tx.clone();
        tokio::spawn(pump_pipe(pipe, "stdout", tx));
    }
    if let Some(pipe) = stderr {
        let tx = tx.clone();
        tokio::spawn(pump_pipe(pipe, "stderr", tx));
    }
    drop(tx);

    {
        let app = app.clone();
        let store = state.logs.clone();
        let log_path = log_path.clone();
        tokio::spawn(async move {
            let mut file = tokio::fs::File::create(&log_path).await.ok();
            let mut pending: Vec<(String, String)> = Vec::new();
            let mut ticker = tokio::time::interval(Duration::from_millis(160));
            loop {
                tokio::select! {
                    received = rx.recv() => {
                        match received {
                            Some((stream, line)) => {
                                let safe = logs::redact(&line);
                                store.push(safe.clone());
                                if let Some(handle) = file.as_mut() {
                                    let _ = handle
                                        .write_all(format!("[{stream}] {safe}\n").as_bytes())
                                        .await;
                                }
                                pending.push((stream, safe));
                                if pending.len() >= 200 {
                                    flush_lines(&app, &mut pending);
                                }
                            }
                            None => break,
                        }
                    }
                    _ = ticker.tick() => {
                        flush_lines(&app, &mut pending);
                        if let Some(handle) = file.as_mut() {
                            let _ = handle.flush().await;
                        }
                    }
                }
            }
            flush_lines(&app, &mut pending);
            if let Some(mut handle) = file {
                let _ = handle.flush().await;
            }
        });
    }

    // Watcher: reports the exit code and clears the session.
    {
        let app = app.clone();
        let child_slot = state.child.clone();
        let session = state.session.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(800)).await;
                let mut guard = child_slot.lock().await;
                let Some(child) = guard.as_mut() else {
                    break;
                };
                match child.try_wait() {
                    Ok(Some(status)) => {
                        *guard = None;
                        *lock(&session) = None;
                        let _ = app.emit(
                            GAME_STATE_EVENT,
                            serde_json::json!({
                                "state": "stopped",
                                "code": status.code(),
                                "success": status.success(),
                            }),
                        );
                        break;
                    }
                    Ok(None) => {}
                    Err(_) => {
                        *guard = None;
                        *lock(&session) = None;
                        break;
                    }
                }
            }
        });
    }

    let _ = app.emit(
        GAME_STATE_EVENT,
        serde_json::json!({ "state": "running", "pid": pid }),
    );

    // Remember when a saved profile was last played; quick launches stay ephemeral.
    let saved_profile = {
        let mut store = lock(&state.profiles);
        if let Some(existing) = store.profiles.iter_mut().find(|p| p.id == profile.id) {
            existing.last_played = Some(chrono::Utc::now().to_rfc3339());
            true
        } else {
            false
        }
    };
    if saved_profile {
        let _ = state.save_profiles(app);
    }

    Ok(pid)
}

fn flush_lines(app: &AppHandle, pending: &mut Vec<(String, String)>) {
    if pending.is_empty() {
        return;
    }
    let payload: Vec<serde_json::Value> = std::mem::take(pending)
        .into_iter()
        .map(|(stream, line)| serde_json::json!({ "stream": stream, "line": line }))
        .collect();
    let _ = app.emit(GAME_LOG_EVENT, payload);
}

/// Reads one of the game's pipes line by line into the log channel. Kept
/// generic so stdout and stderr can be pumped by the same code.
async fn pump_pipe<R>(reader: R, stream: &'static str, sink: tokio::sync::mpsc::UnboundedSender<(String, String)>)
where
    R: tokio::io::AsyncRead + Unpin,
{
    let mut lines = BufReader::new(reader).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        if sink.send((stream.to_string(), line)).is_err() {
            break;
        }
    }
}

async fn resolve_java(
    app: &AppHandle,
    settings: &Settings,
    profile: &Profile,
    required: u32,
) -> Result<PathBuf> {
    let explicit = profile
        .java_path
        .clone()
        .or_else(|| settings.java_path.clone())
        .filter(|value| !value.trim().is_empty());
    if let Some(path) = &explicit {
        let candidate = PathBuf::from(path);
        let candidate = if candidate.is_dir() {
            candidate.join("bin").join(if cfg!(windows) { "java.exe" } else { "java" })
        } else {
            candidate
        };
        if candidate.exists() {
            let info = crate::java::probe(&candidate).await?;
            if info.major < required {
                return Err(AppError::msg(format!(
                    "Java {} is selected, but this Minecraft version needs Java {required} or newer.",
                    info.major
                )));
            }
            return Ok(candidate);
        }
        return Err(AppError::msg(format!(
            "The Java path configured for this profile does not exist: {}",
            candidate.display()
        )));
    }

    let detected = crate::java::detect(app, settings, None).await;
    if let Some(matching) = detected.iter().find(|info| info.major == required) {
        return Ok(PathBuf::from(&matching.path));
    }
    if let Some(any) = detected.first() {
        if any.major >= required {
            return Ok(PathBuf::from(&any.path));
        }
    }
    Err(AppError::msg(format!(
        "No Java {required} was found on this computer. Open Settings -> Java and install or select a runtime."
    )))
}

#[cfg(test)]
mod tests {
    use super::{library_classpath_path, parse_server_address};
    use crate::mc::version_json::{Artifact, Library, LibraryDownloads};

    #[test]
    fn parses_server_address_and_default_port() {
        assert_eq!(
            parse_server_address("mc.hypixel.net").unwrap(),
            ("mc.hypixel.net".into(), "25565".into())
        );
        assert_eq!(
            parse_server_address("play.example.org:25570").unwrap(),
            ("play.example.org".into(), "25570".into())
        );
    }

    #[test]
    fn rejects_unsafe_or_invalid_server_addresses() {
        assert!(parse_server_address("example.org:0").is_err());
        assert!(parse_server_address("example.org:65536").is_err());
        assert!(parse_server_address("example.org --server evil.org").is_err());
        assert!(parse_server_address("example.org/path").is_err());
        assert!(parse_server_address("example.org:").is_err());
    }

    #[test]
    fn loader_library_without_downloads_uses_maven_coordinates() {
        let library = Library {
            name: "net.fabricmc:fabric-loader:0.16.9".into(),
            ..Library::default()
        };
        assert_eq!(
            library_classpath_path(&library).as_deref(),
            Some("net/fabricmc/fabric-loader/0.16.9/fabric-loader-0.16.9.jar")
        );
    }

    #[test]
    fn explicit_artifact_path_takes_precedence_over_maven_coordinates() {
        let library = Library {
            name: "net.fabricmc:fabric-loader:0.16.9".into(),
            downloads: Some(LibraryDownloads {
                artifact: Some(Artifact {
                    path: Some("custom/fabric-loader.jar".into()),
                    ..Artifact::default()
                }),
                ..LibraryDownloads::default()
            }),
            ..Library::default()
        };
        assert_eq!(
            library_classpath_path(&library).as_deref(),
            Some("custom/fabric-loader.jar")
        );
    }
}
