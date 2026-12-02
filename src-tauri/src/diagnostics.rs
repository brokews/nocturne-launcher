//! Error Helper: pattern-based diagnosis of a Minecraft log. Every result says
//! how confident it is, and none of them claim certainty they do not have.

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Diagnosis {
    pub rule: String,
    pub title: String,
    /// "critical" | "warning" | "info"
    pub severity: String,
    pub matches: usize,
    pub what_happened: String,
    pub likely_cause: String,
    pub checks: Vec<String>,
    pub fixes: Vec<String>,
    /// "strong" | "likely" | "possible"
    pub confidence: String,
}

struct Rule {
    id: &'static str,
    title: &'static str,
    severity: &'static str,
    confidence: &'static str,
    patterns: &'static [&'static str],
    what_happened: &'static str,
    cause: &'static str,
    checks: &'static [&'static str],
    fixes: &'static [&'static str],
}

const RULES: &[Rule] = &[
    Rule {
        id: "java-too-old",
        title: "The selected Java is too old for this version",
        severity: "critical",
        confidence: "strong",
        patterns: &[
            "UnsupportedClassVersionError",
            "Unsupported class file major version",
            "has been compiled by a more recent version of the Java Runtime",
        ],
        what_happened: "Java refused to load the game because its class files were built for a newer Java.",
        cause: "Minecraft 1.18+ needs Java 17 and 1.20.5+ needs Java 21, but an older runtime was used.",
        checks: &[
            "Open Settings -> Java and look at the detected version",
            "Compare it with the required version shown for this profile",
        ],
        fixes: &[
            "Install the required runtime from Settings -> Java (the official Mojang build)",
            "Or point the profile at a newer Java executable",
        ],
    },
    Rule {
        id: "java-too-new",
        title: "The selected Java may be too new",
        severity: "warning",
        confidence: "possible",
        patterns: &[
            "java.lang.NoSuchMethodError: sun.security",
            "IllegalAccessError: class sun.",
        ],
        what_happened: "Java reported an internal incompatibility while starting.",
        cause: "Some old Minecraft versions and loaders do not run on the newest Java releases.",
        checks: &["Check which Java version the profile is using"],
        fixes: &[
            "Use the Java version this Minecraft release was built for (Java 8 for 1.16 and older)",
        ],
    },
    Rule {
        id: "out-of-memory",
        title: "Not enough memory allocated",
        severity: "critical",
        confidence: "strong",
        patterns: &["java.lang.OutOfMemoryError", "Java heap space", "GC overhead limit exceeded"],
        what_happened: "The JVM ran out of heap memory and stopped.",
        cause: "The maximum RAM for the profile is too low for the mods or the render distance in use.",
        checks: &[
            "Look at the profile's RAM setting",
            "Compare it with the mod count and the modpack requirements",
        ],
        fixes: &[
            "Raise the maximum RAM for this profile",
            "Lower render distance or remove heavy mods if the machine has little memory",
        ],
    },
    Rule {
        id: "cannot-reserve-memory",
        title: "The JVM could not reserve the requested memory",
        severity: "critical",
        confidence: "strong",
        patterns: &[
            "Could not reserve enough space for object heap",
            "Invalid maximum heap size",
            "Error occurred during initialization of VM",
        ],
        what_happened: "Java could not allocate the heap size in the profile.",
        cause: "The requested maximum RAM is larger than the free memory of this computer, or the value is malformed.",
        checks: &["Compare the RAM slider with the total memory shown in the launcher"],
        fixes: &[
            "Lower the maximum RAM to at most half of the installed memory",
            "Also raise the minimum RAM only up to the same value",
        ],
    },
    Rule {
        id: "mod-conflict",
        title: "Mods are conflicting",
        severity: "critical",
        confidence: "likely",
        patterns: &[
            "Incompatible mod set",
            "Mod resolution encountered an incompatible mod set",
            "Missing or unsupported mandatory dependencies",
            "Duplicate mods",
            "duplicate mod",
        ],
        what_happened: "The loader refused to start because the installed mods cannot work together.",
        cause: "Mods for a different Minecraft or loader version are installed, a required dependency is missing, or two mods replace the same thing.",
        checks: &[
            "Every mod must match the profile's Minecraft version and loader",
            "Check whether a dependency named in the log is installed",
        ],
        fixes: &[
            "Disable the mods mentioned in the log one at a time",
            "Install the dependency the log asks for",
            "Remove duplicates of the same mod",
        ],
    },
    Rule {
        id: "mixin-failure",
        title: "A mod failed while patching the game",
        severity: "critical",
        confidence: "likely",
        patterns: &[
            "Mixin apply failed",
            "MixinApplyError",
            "org.spongepowered.asm.mixin.transformer.throwables",
            "Critical injection failure",
        ],
        what_happened: "A mixin from one of the mods could not be applied to the game code.",
        cause: "Two mods patch the same code, or the mod was built for a different game version.",
        checks: &["Read the log line after 'Mixin apply failed' — it names the mod"],
        fixes: &[
            "Remove or update the mod named in the log",
            "Check the mod page for the exact Minecraft version it supports",
        ],
    },
    Rule {
        id: "missing-main-class",
        title: "The game main class could not be found",
        severity: "critical",
        confidence: "likely",
        patterns: &[
            "Could not find or load main class",
            "ClassNotFoundException: net.minecraft",
        ],
        what_happened: "Java started but could not find the class that begins the game.",
        cause: "The installation is incomplete, or the loader version does not match the Minecraft version.",
        checks: &[
            "Verify the files of this version",
            "Check that the profile points at the version the loader built",
        ],
        fixes: &[
            "Run Verify files on the version and repair anything broken",
            "Reinstall the loader for the correct Minecraft version",
        ],
    },
    Rule {
        id: "missing-library",
        title: "A library is missing or damaged",
        severity: "critical",
        confidence: "likely",
        patterns: &[
            "NoClassDefFoundError",
            "java.lang.ClassNotFoundException",
            "Failed to load library",
            "UnsatisfiedLinkError",
            "The specified module could not be found",
        ],
        what_happened: "A library the game needs was missing or could not be loaded.",
        cause: "A download was interrupted, a file was deleted, or native libraries were blocked by antivirus.",
        checks: &["Run Verify files on the installed version"],
        fixes: &[
            "Repair the version to re-download missing files",
            "If an antivirus quarantined a file, allow it and repair again",
        ],
    },
    Rule {
        id: "graphics",
        title: "The graphics driver could not create a window",
        severity: "critical",
        confidence: "likely",
        patterns: &[
            "GLFW error",
            "Pixel format not accelerated",
            "Failed to create window",
            "OpenGL",
            "WGL",
        ],
        what_happened: "Minecraft started but the graphics subsystem refused to create an OpenGL context.",
        cause: "The graphics driver is outdated, the game is running on a remote desktop session, or the GPU is too old for the requested OpenGL version.",
        checks: &["Update the graphics driver from the card manufacturer"],
        fixes: &[
            "Update the GPU driver",
            "Avoid running the game inside a remote desktop session",
            "For very old hardware, use a version of Minecraft that supports OpenGL 2.1",
        ],
    },
    Rule {
        id: "auth",
        title: "The session was rejected by the game",
        severity: "warning",
        confidence: "likely",
        patterns: &[
            "Invalid session",
            "Failed to verify username",
            "Authentication is required",
            "401 Unauthorized",
        ],
        what_happened: "The account session was not accepted.",
        cause: "A Microsoft session expired, or the server requires a licensed account while an offline profile is selected.",
        checks: &["Check which account the profile uses"],
        fixes: &[
            "Sign in with Microsoft again to refresh the session",
            "For online-mode servers, a Microsoft account that owns Minecraft is required",
        ],
    },
    Rule {
        id: "network",
        title: "A download failed",
        severity: "warning",
        confidence: "likely",
        patterns: &[
            "DownloadError",
            "Failed to download",
            "Connection reset",
            "timed out",
            "checksum mismatch",
        ],
        what_happened: "A file could not be fetched or did not match its checksum.",
        cause: "The connection dropped, a proxy interfered, or the file source was unavailable.",
        checks: &["Check that the computer is online and no firewall blocks Java"],
        fixes: &[
            "Repair the version to fetch the files again",
            "Lower the number of simultaneous downloads in Settings -> Downloads",
        ],
    },
    Rule {
        id: "world-corrupt",
        title: "A world could not be loaded",
        severity: "critical",
        confidence: "possible",
        patterns: &[
            "Failed to load world",
            "Exception loading chunk",
            "corrupt",
            "World gen settings",
        ],
        what_happened: "Minecraft reported a problem while reading a world.",
        cause: "The world was saved by a newer version, a mod that added blocks is missing, or the save was interrupted.",
        checks: &["Open the world folder and check for a level.dat_old file"],
        fixes: &[
            "Restore a backup of this profile",
            "Reinstall the mods the world was created with",
        ],
    },
];

pub fn analyze(text: &str) -> Vec<Diagnosis> {
    let mut out = Vec::new();
    for rule in RULES {
        let mut matches = 0usize;
        for pattern in rule.patterns {
            matches += text.matches(pattern).count();
        }
        if matches == 0 {
            continue;
        }
        out.push(Diagnosis {
            rule: rule.id.to_string(),
            title: rule.title.to_string(),
            severity: rule.severity.to_string(),
            matches,
            what_happened: rule.what_happened.to_string(),
            likely_cause: rule.cause.to_string(),
            checks: rule.checks.iter().map(|s| s.to_string()).collect(),
            fixes: rule.fixes.iter().map(|s| s.to_string()).collect(),
            confidence: rule.confidence.to_string(),
        });
    }
    out.sort_by(|a, b| b.matches.cmp(&a.matches));
    out
}
