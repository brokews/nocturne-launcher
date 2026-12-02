//! The Mojang version JSON format (v2), the rules that decide which libraries
//! and arguments apply to Windows, and the merge used to fold a mod-loader
//! profile into its parent Minecraft version.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct VersionJson {
    pub id: String,
    #[serde(rename = "type")]
    pub version_type: String,
    pub main_class: String,
    pub inherits_from: Option<String>,
    pub asset_index: Option<AssetIndexRef>,
    pub assets: Option<String>,
    pub downloads: HashMap<String, DownloadInfo>,
    pub libraries: Vec<Library>,
    pub arguments: Option<Arguments>,
    pub minecraft_arguments: Option<String>,
    pub java_version: Option<JavaVersion>,
    pub logging: Option<Logging>,
    pub release_time: Option<String>,
    pub time: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct DownloadInfo {
    pub url: String,
    pub sha1: Option<String>,
    pub size: Option<u64>,
    pub path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AssetIndexRef {
    pub id: String,
    pub sha1: Option<String>,
    pub size: Option<u64>,
    pub total_size: Option<u64>,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Library {
    pub name: String,
    pub downloads: Option<LibraryDownloads>,
    pub natives: HashMap<String, String>,
    /// Fabric and Quilt metadata place hashes directly on the library entry.
    pub sha1: Option<String>,
    pub size: Option<u64>,
    pub rules: Vec<Rule>,
    pub extract: Option<Extract>,
    /// Present on loader-supplied libraries that have no `downloads` block.
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct LibraryDownloads {
    pub artifact: Option<Artifact>,
    pub classifiers: HashMap<String, Artifact>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Artifact {
    pub url: String,
    pub sha1: Option<String>,
    pub size: Option<u64>,
    pub path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Extract {
    pub exclude: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Rule {
    pub action: String,
    pub os: Option<OsRule>,
    pub features: Option<HashMap<String, bool>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct OsRule {
    pub name: Option<String>,
    pub arch: Option<String>,
    pub version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Arguments {
    pub game: Vec<serde_json::Value>,
    pub jvm: Vec<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct JavaVersion {
    pub component: Option<String>,
    pub major_version: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Logging {
    pub client: Option<LoggingClient>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct LoggingClient {
    pub argument: String,
    pub file: DownloadInfo,
    #[serde(rename = "type")]
    pub log_type: String,
}

/// Values for the optional `features` block. NOCTURNE never enables demo mode
/// or quick play, so every feature is simply off.
pub fn features() -> HashMap<String, bool> {
    let mut map = HashMap::new();
    for key in [
        "is_demo_user",
        "has_custom_resolution",
        "has_quick_plays_support",
        "is_quick_play_singleplayer",
        "is_quick_play_multiplayer",
        "is_quick_play_realms",
    ] {
        map.insert(key.to_string(), false);
    }
    map
}

fn rule_matches(rule: &Rule, features: &HashMap<String, bool>) -> bool {
    if let Some(os) = &rule.os {
        if let Some(name) = &os.name {
            if name != "windows" {
                return false;
            }
        }
        if let Some(arch) = &os.arch {
            let current = if cfg!(target_pointer_width = "64") {
                "x86_64"
            } else {
                "x86"
            };
            if arch != current && arch != "x86" {
                return false;
            }
        }
        if os.version.is_some() {
            // Windows version predicates are only used by a handful of old
            // libraries; treating them as satisfied keeps them on the classpath.
        }
    }
    if let Some(rule_features) = &rule.features {
        for (key, expected) in rule_features {
            let actual = features.get(key).copied().unwrap_or(false);
            if actual != *expected {
                return false;
            }
        }
    }
    true
}

/// Evaluates a rule list: the last matching rule wins, empty means allowed.
pub fn rules_allow(rules: &[Rule], features: &HashMap<String, bool>) -> bool {
    if rules.is_empty() {
        return true;
    }
    let mut allowed = false;
    for rule in rules {
        if rule_matches(rule, features) {
            allowed = rule.action == "allow";
        }
    }
    allowed
}

/// `group:artifact:version[:classifier][@extension]` -> maven repository path.
pub fn maven_path(name: &str) -> Option<String> {
    let (coords, extension) = match name.split_once('@') {
        Some((coords, ext)) => (coords, ext),
        None => (name, "jar"),
    };
    let parts: Vec<&str> = coords.split(':').collect();
    if parts.len() < 3 {
        return None;
    }
    let group = parts[0].replace('.', "/");
    let artifact = parts[1];
    let version = parts[2];
    let classifier = parts.get(3).copied();
    let file = match classifier {
        Some(classifier) => format!("{artifact}-{version}-{classifier}.{extension}"),
        None => format!("{artifact}-{version}.{extension}"),
    };
    Some(format!("{group}/{artifact}/{version}/{file}"))
}

/// Folds an inheritance chain (oldest parent first) into one version object.
pub fn resolve(chain: &[VersionJson]) -> VersionJson {
    let mut resolved = match chain.first() {
        Some(base) => base.clone(),
        None => VersionJson::default(),
    };
    for next in chain.iter().skip(1) {
        resolved.id = next.id.clone();
        if !next.main_class.is_empty() {
            resolved.main_class = next.main_class.clone();
        }
        if next.asset_index.is_some() {
            resolved.asset_index = next.asset_index.clone();
        }
        if next.assets.is_some() {
            resolved.assets = next.assets.clone();
        }
        if !next.downloads.is_empty() {
            for (key, value) in &next.downloads {
                resolved.downloads.insert(key.clone(), value.clone());
            }
        }
        if next.minecraft_arguments.is_some() {
            resolved.minecraft_arguments = next.minecraft_arguments.clone();
        }
        if next.java_version.is_some() {
            resolved.java_version = next.java_version.clone();
        }
        if next.logging.is_some() {
            resolved.logging = next.logging.clone();
        }
        resolved.libraries.extend(next.libraries.iter().cloned());

        let merged_arguments = match (resolved.arguments.take(), next.arguments.clone()) {
            (None, None) => None,
            (Some(base), None) => Some(base),
            (None, Some(child)) => Some(child),
            (Some(mut base), Some(child)) => {
                base.game.extend(child.game);
                base.jvm.extend(child.jvm);
                Some(base)
            }
        };
        resolved.arguments = merged_arguments;
        resolved.inherits_from = None;
    }
    resolved
}

/// Extracts the platform condition of a `natives` entry, e.g.
/// `natives-windows-${arch}` for `windows`.
pub fn natives_classifier(template: &str) -> String {
    let arch = if cfg!(target_pointer_width = "64") {
        "64"
    } else {
        "32"
    };
    template.replace("${arch}", arch)
}
