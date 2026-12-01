//! Steam Play compatibility tools on Linux (Proton and friends): which ones
//! are installed, which one a game is set to use, and the Steam Linux
//! Runtime a tool asks to run inside. Read from the Steam install, the same
//! files Steam itself uses.

use model::AppId;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub struct CompatTool {
    /// Internal name, as in config.vdf's CompatToolMapping (`proton_11`,
    /// `GE-Proton10-34`, `proton-cachyos-native`).
    pub name: String,
    /// Name to show (`Proton 11.0`).
    pub display: String,
    /// Folder holding the `proton` script.
    pub dir: PathBuf,
    /// Steam Linux Runtime app the tool asks to run inside (toolmanifest.vdf
    /// `require_tool_appid`), if any.
    pub runtime_app: Option<AppId>,
}

impl CompatTool {
    pub fn script(&self) -> PathBuf {
        self.dir.join("proton")
    }
}

fn read_vdf(path: &Path) -> Option<vdf::Obj> {
    vdf::parse(&std::fs::read_to_string(path).ok()?).ok()
}

fn runtime_of(dir: &Path) -> Option<AppId> {
    let m = read_vdf(&dir.join("toolmanifest.vdf"))?;
    m.obj("manifest")?.u64("require_tool_appid").map(|v| v as AppId)
}

/// Every installed tool: Valve's Proton apps in the Steam libraries, then
/// custom tools in `compatibilitytools.d` (the user's and the system's) and
/// in the folders `STEAM_EXTRA_COMPAT_TOOLS_PATHS` lists.
pub fn compat_tools(root: &Path) -> Vec<CompatTool> {
    compat_tools_with(root, std::env::var_os("STEAM_EXTRA_COMPAT_TOOLS_PATHS").as_deref())
}

fn compat_tools_with(root: &Path, extra_paths: Option<&OsStr>) -> Vec<CompatTool> {
    let mut out = valve_tools(root);
    for base in tool_search_dirs(root, extra_paths) {
        push_search_dir(&base, &mut out);
    }
    out
}

/// Where Steam looks for custom tools, in its order: a tool replaces an
/// earlier one of the same name, so the Steam install's folder wins
/// (ValveSoftware/steam-for-linux#6310).
fn tool_search_dirs(root: &Path, extra_paths: Option<&OsStr>) -> Vec<PathBuf> {
    let mut dirs = vec![PathBuf::from("/usr/share/steam/compatibilitytools.d"), PathBuf::from("/usr/local/share/steam/compatibilitytools.d")];
    // Relative entries would depend on Aurora's working directory.
    dirs.extend(extra_paths.map(std::env::split_paths).into_iter().flatten().filter(|p| p.is_absolute()));
    dirs.push(root.join("compatibilitytools.d"));
    dirs
}

/// Valve's own Proton apps installed in the Steam libraries.
fn valve_tools(root: &Path) -> Vec<CompatTool> {
    let mut out = Vec::new();
    for lib in crate::library_folders(root).unwrap_or_default() {
        let apps = lib.join("steamapps");
        let Ok(entries) = std::fs::read_dir(&apps) else { continue };
        for e in entries.flatten() {
            let file = e.file_name().to_string_lossy().to_string();
            if !(file.starts_with("appmanifest_") && file.ends_with(".acf")) {
                continue;
            }
            let Some(m) = read_vdf(&e.path()) else { continue };
            let Some(state) = m.obj("AppState") else { continue };
            let name = state.str("name").unwrap_or_default();
            let Some(internal) = valve_internal_name(name) else { continue };
            let Some(installdir) = state.str("installdir").filter(|s| crate::is_valid_folder_name(s)) else { continue };
            let dir = apps.join("common").join(installdir);
            if dir.join("proton").is_file() {
                out.push(CompatTool { name: internal, display: name.to_string(), runtime_app: runtime_of(&dir), dir });
            }
        }
    }
    out
}

/// The manifests in a search folder: any `*.vdf` directly in it (Nix points
/// the variable at a tool's own folder; a standalone manifest may name an
/// absolute install path), then each subfolder's `compatibilitytool.vdf`.
fn push_search_dir(base: &Path, out: &mut Vec<CompatTool>) {
    let Ok(entries) = std::fs::read_dir(base) else { return };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else { continue };
        if name.ends_with(".vdf") && path.is_file() {
            push_manifest_tools(&path, base, true, out);
        } else if crate::is_valid_folder_name(name) && path.is_dir() {
            push_manifest_tools(&path.join("compatibilitytool.vdf"), &path, false, out);
        }
    }
}

/// The tools a manifest declares, each replacing an earlier tool of its name.
fn push_manifest_tools(manifest: &Path, folder: &Path, allow_absolute: bool, out: &mut Vec<CompatTool>) {
    let Some(m) = read_vdf(manifest) else { return };
    let Some(tools) = m.obj("compatibilitytools").and_then(|c| c.obj("compat_tools")) else { return };
    for (name, v) in tools.iter() {
        let Some(t) = v.as_obj() else { continue };
        let Some(dir) = tool_dir(folder, t.str("install_path"), allow_absolute) else { continue };
        if !dir.join("proton").is_file() {
            continue;
        }
        out.retain(|x| x.name != name);
        out.push(CompatTool { name: name.to_string(), display: t.str("display_name").unwrap_or(name).to_string(), runtime_app: runtime_of(&dir), dir });
    }
}

fn tool_dir(folder: &Path, install_path: Option<&str>, allow_absolute: bool) -> Option<PathBuf> {
    use std::path::Component;
    match install_path {
        None | Some(".") => Some(folder.to_path_buf()),
        Some(sub) if crate::is_valid_folder_name(sub) => Some(folder.join(sub)),
        Some(abs) if allow_absolute => {
            let path = Path::new(abs);
            let plain = path.components().all(|c| matches!(c, Component::RootDir | Component::Normal(_)));
            (path.is_absolute() && plain).then(|| path.to_path_buf())
        }
        Some(_) => None,
    }
}

/// Steam's internal name for one of its own Proton apps, from the app name:
/// "Proton 11.0" -> proton_11, "Proton - Experimental" -> proton_experimental,
/// "Proton 9.0 (Beta)" -> proton_9, "Proton Hotfix" -> proton_hotfix.
fn valve_internal_name(app_name: &str) -> Option<String> {
    let rest = app_name.strip_prefix("Proton")?.trim();
    let lower = rest.trim_start_matches('-').trim().to_lowercase();
    if lower.starts_with("experimental") {
        return Some("proton_experimental".into());
    }
    if lower.starts_with("hotfix") {
        return Some("proton_hotfix".into());
    }
    let major: String = lower.chars().take_while(|c| c.is_ascii_digit()).collect();
    if major.is_empty() {
        return None;
    }
    // Proton 3.x and 4.x used dotted names (proton_316, proton_411).
    let minor: String = lower[major.len()..].trim_start_matches('.').chars().take_while(|c| c.is_ascii_digit()).collect();
    match major.parse::<u32>() {
        Ok(m) if m < 5 && !minor.is_empty() => Some(format!("proton_{major}{minor}")),
        _ => Some(format!("proton_{major}")),
    }
}

/// The tool set for `app` in Steam (Properties -> Compatibility), and
/// whether it was chosen for this game specifically (`false` = the global
/// default for all games).
fn mapped_tool(root: &Path, app: AppId) -> Option<(String, bool)> {
    let cfg = read_vdf(&root.join("config").join("config.vdf"))?;
    let map = cfg.path(&["InstallConfigStore", "Software", "Valve", "Steam", "CompatToolMapping"])?;
    let name_of = |key: &str| map.obj(key).and_then(|o| o.str("name")).filter(|n| !n.is_empty()).map(String::from);
    name_of(&app.to_string()).map(|n| (n, true)).or_else(|| name_of("0").map(|n| (n, false)))
}

/// Whether the player forced a tool on this game in Steam (e.g. Proton for
/// a game that also has a Linux version).
pub fn forced_tool(root: &Path, app: AppId) -> bool {
    mapped_tool(root, app).is_some_and(|(_, own)| own)
}

/// The tool to run `app` with: its own choice in Steam, else Steam's
/// default, else the best installed Proton (Experimental, then the newest).
pub fn tool_for(root: &Path, app: AppId) -> Option<CompatTool> {
    let tools = compat_tools(root);
    if let Some((name, _)) = mapped_tool(root, app) {
        if let Some(t) = tools.iter().find(|t| t.name.eq_ignore_ascii_case(&name)) {
            return Some(t.clone());
        }
    }
    let rank = |t: &CompatTool| -> (u8, u32) {
        if t.name == "proton_experimental" {
            return (2, 0);
        }
        let n = t.name.strip_prefix("proton_").and_then(|v| v.parse().ok()).unwrap_or(0);
        (u8::from(n > 0), n)
    };
    tools.into_iter().max_by_key(rank)
}

/// Install folder of any app (e.g. a Steam Linux Runtime), from its
/// appmanifest in whichever library holds it.
pub fn app_dir(root: &Path, app: AppId) -> Option<PathBuf> {
    crate::library_folders(root).unwrap_or_default().into_iter().find_map(|lib| {
        let apps = lib.join("steamapps");
        let m = read_vdf(&apps.join(format!("appmanifest_{app}.acf")))?;
        let installdir = m.obj("AppState")?.str("installdir").filter(|s| crate::is_valid_folder_name(s))?;
        let dir = apps.join("common").join(installdir);
        dir.is_dir().then_some(dir)
    })
}

/// The game's Proton prefix folder, `<library>/steamapps/compatdata/<app>`
/// (Steam keeps it in the library the game is installed in).
pub fn compat_data(install_dir: &Path, app: AppId) -> Option<PathBuf> {
    let leaf = install_dir.file_name()?.to_str()?;
    if !crate::is_valid_folder_name(leaf) {
        return None;
    }
    if !install_dir.components().all(|c| matches!(c, std::path::Component::Prefix(_) | std::path::Component::RootDir | std::path::Component::Normal(_))) {
        return None;
    }
    let common = install_dir.parent()?;
    let steamapps = common.parent()?;
    Some(steamapps.join("compatdata").join(app.to_string()))
}

/// The game's Wine/Proton prefix folder (`<library>/steamapps/compatdata/<app>/pfx`),
/// falling back to `compatdata/<app>` if `pfx` doesn't exist yet, when either
/// exists on disk.
pub fn prefix_dir(install_dir: &Path, app: AppId) -> Option<PathBuf> {
    let data = compat_data(install_dir, app)?;
    let pfx = data.join("pfx");
    if pfx.is_dir() {
        Some(pfx)
    } else if data.is_dir() {
        Some(data)
    } else {
        None
    }
}

/// The Windows user folder inside a game's Proton prefix, where its saves
/// go (`…/pfx/drive_c/users/steamuser`), if the prefix exists.
pub fn prefix_user_dir(install_dir: &Path, app: AppId) -> Option<PathBuf> {
    let dir = compat_data(install_dir, app)?.join("pfx").join("drive_c").join("users").join("steamuser");
    dir.is_dir().then_some(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valve_names() {
        assert_eq!(valve_internal_name("Proton 11.0").as_deref(), Some("proton_11"));
        assert_eq!(valve_internal_name("Proton 9.0 (Beta)").as_deref(), Some("proton_9"));
        assert_eq!(valve_internal_name("Proton - Experimental").as_deref(), Some("proton_experimental"));
        assert_eq!(valve_internal_name("Proton Hotfix").as_deref(), Some("proton_hotfix"));
        assert_eq!(valve_internal_name("Proton 3.16").as_deref(), Some("proton_316"));
        assert_eq!(valve_internal_name("Proton EasyAntiCheat Runtime"), None);
        assert_eq!(valve_internal_name("Steam Linux Runtime 3.0 (sniper)"), None);
    }

    #[test]
    fn rejects_unsafe_installdir_and_install_path() {
        let root = std::env::temp_dir().join(format!("sir-compat-unsafe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let apps = root.join("steamapps");
        let common = apps.join("common");
        std::fs::create_dir_all(&common).unwrap();
        // Plant `proton` in `steamapps/` so `common/..` would match `dir.join("proton").is_file()`!
        std::fs::write(apps.join("proton"), b"#!/bin/sh\n").unwrap();
        std::fs::write(
            apps.join("appmanifest_1493710.acf"),
            "\"AppState\"\n{\n\t\"appid\"\t\"1493710\"\n\t\"name\"\t\"Proton - Experimental\"\n\t\"installdir\"\t\"..\"\n}\n",
        )
        .unwrap();
        std::fs::write(
            apps.join("appmanifest_1628350.acf"),
            "\"AppState\"\n{\n\t\"appid\"\t\"1628350\"\n\t\"name\"\t\"SteamLinuxRuntime_sniper\"\n\t\"installdir\"\t\"..\"\n}\n",
        )
        .unwrap();

        let custom = root.join("compatibilitytools.d");
        let escape_tool = custom.join("escape");
        std::fs::create_dir_all(&escape_tool).unwrap();
        std::fs::write(custom.join("proton"), b"#!/bin/sh\n").unwrap();
        std::fs::write(
            escape_tool.join("compatibilitytool.vdf"),
            "\"compatibilitytools\"\n{\n\t\"compat_tools\"\n\t{\n\t\t\"EscapeProton\"\n\t\t{\n\t\t\t\"install_path\"\t\"..\"\n\t\t}\n\t}\n}\n",
        )
        .unwrap();

        let empty_tool = custom.join("empty-path");
        std::fs::create_dir_all(&empty_tool).unwrap();
        std::fs::write(empty_tool.join("proton"), b"#!/bin/sh\n").unwrap();
        std::fs::write(
            empty_tool.join("compatibilitytool.vdf"),
            "\"compatibilitytools\"\n{\n\t\"compat_tools\"\n\t{\n\t\t\"EmptyPathProton\"\n\t\t{\n\t\t\t\"install_path\"\t\"\"\n\t\t}\n\t}\n}\n",
        )
        .unwrap();

        let valid_tool = custom.join("ge-proton");
        std::fs::create_dir_all(&valid_tool).unwrap();
        std::fs::write(valid_tool.join("proton"), b"#!/bin/sh\n").unwrap();
        std::fs::write(
            valid_tool.join("compatibilitytool.vdf"),
            "\"compatibilitytools\"\n{\n\t\"compat_tools\"\n\t{\n\t\t\"GE-Proton-Test\"\n\t\t{\n\t\t\t\"install_path\"\t\".\"\n\t\t}\n\t}\n}\n",
        )
        .unwrap();

        let tools: Vec<_> = compat_tools(&root)
            .into_iter()
            .filter(|t| matches!(t.name.as_str(), "proton_experimental" | "EscapeProton" | "EmptyPathProton" | "GE-Proton-Test"))
            .collect();
        assert_eq!(tools.len(), 1, "accepted unsafe compat tools: {tools:?}");
        assert_eq!(tools[0].name, "GE-Proton-Test");
        assert!(app_dir(&root, 1628350).is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    fn manifest(name: &str, install_path: &str) -> String {
        format!("\"compatibilitytools\"\n{{\n\t\"compat_tools\"\n\t{{\n\t\t\"{name}\"\n\t\t{{\n\t\t\t\"install_path\"\t\"{install_path}\"\n\t\t\t\"display_name\"\t\"{name} display\"\n\t\t}}\n\t}}\n}}\n")
    }

    fn write_tool(dir: &Path, name: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("proton"), b"#!/bin/sh\n").unwrap();
        std::fs::write(dir.join("compatibilitytool.vdf"), manifest(name, ".")).unwrap();
    }

    #[test]
    fn finds_tools_in_steam_extra_compat_tools_paths() {
        let root = std::env::temp_dir().join(format!("sir-compat-extra-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        // Nix and similar packagers point the variable straight at a tool's folder.
        let direct = root.join("store").join("ge-proton");
        write_tool(&direct, "Direct-Proton");
        // Steam also accepts a folder laid out like compatibilitytools.d.
        let parent = root.join("tools");
        write_tool(&parent.join("nested"), "Nested-Proton");
        // Relative entries depend on the working directory, so they're skipped.
        let relative = PathBuf::from("relative-tools");
        let var = std::env::join_paths([direct.clone(), parent, relative]).unwrap();

        let tools = compat_tools_with(&root, Some(&var));
        let direct_tool = tools.iter().find(|t| t.name == "Direct-Proton").expect("tool in the variable's own folder");
        assert_eq!(direct_tool.dir, direct);
        assert_eq!(direct_tool.display, "Direct-Proton display");
        assert!(tools.iter().any(|t| t.name == "Nested-Proton"), "tool below a listed folder: {tools:?}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn searches_in_steams_order_and_skips_relative_entries() {
        let root = Path::new("/steam");
        let var = std::env::join_paths(["/opt/a", "relative", "/opt/b"]).unwrap();
        let dirs = tool_search_dirs(root, Some(&var));
        let expected: Vec<PathBuf> = ["/usr/share/steam/compatibilitytools.d", "/usr/local/share/steam/compatibilitytools.d", "/opt/a", "/opt/b", "/steam/compatibilitytools.d"].iter().map(PathBuf::from).collect();
        assert_eq!(dirs, expected);
    }

    #[test]
    fn a_later_tool_replaces_an_earlier_one_of_the_same_name() {
        let root = std::env::temp_dir().join(format!("sir-compat-dup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (first, second) = (root.join("first"), root.join("second"));
        write_tool(&first, "Dup-Proton");
        write_tool(&second, "Dup-Proton");
        let var = std::env::join_paths([first, second.clone()]).unwrap();
        let found = |tools: Vec<CompatTool>| tools.into_iter().filter(|t| t.name == "Dup-Proton").map(|t| t.dir).collect::<Vec<_>>();
        assert_eq!(found(compat_tools_with(&root, Some(&var))), vec![second]);

        let user = root.join("compatibilitytools.d").join("dup");
        write_tool(&user, "Dup-Proton");
        assert_eq!(found(compat_tools_with(&root, Some(&var))), vec![user], "the Steam install's folder wins");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn reads_standalone_manifests_with_absolute_install_paths() {
        let root = std::env::temp_dir().join(format!("sir-compat-named-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dist = root.join("dist");
        std::fs::create_dir_all(&dist).unwrap();
        std::fs::write(dist.join("proton"), b"#!/bin/sh\n").unwrap();
        let search = root.join("search");
        std::fs::create_dir_all(&search).unwrap();
        std::fs::write(search.join("proton-package.vdf"), manifest("Named-Proton", &dist.to_string_lossy())).unwrap();
        let sneaky = format!("{}/../dist", search.display());
        std::fs::write(search.join("sneaky.vdf"), manifest("Sneaky-Proton", &sneaky)).unwrap();
        let var = std::env::join_paths([search]).unwrap();

        let tools = compat_tools_with(&root, Some(&var));
        assert_eq!(tools.iter().find(|t| t.name == "Named-Proton").map(|t| t.dir.clone()), Some(dist));
        assert!(!tools.iter().any(|t| t.name == "Sneaky-Proton"), "absolute paths with .. are rejected");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn prefix_dir_prefers_pfx_and_falls_back_to_compatdata() {
        let root = std::env::temp_dir().join(format!("sir-compat-prefix-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let install_dir = root.join("steamapps").join("common").join("SomeGame");
        std::fs::create_dir_all(&install_dir).unwrap();

        assert_eq!(prefix_dir(&install_dir, 420), None);

        let compat = root.join("steamapps").join("compatdata").join("420");
        std::fs::create_dir_all(&compat).unwrap();
        assert_eq!(prefix_dir(&install_dir, 420), Some(compat.clone()));

        // A non-directory `pfx` file must fall back to `compatdata/<app>`.
        let pfx = compat.join("pfx");
        std::fs::write(&pfx, b"").unwrap();
        assert_eq!(prefix_dir(&install_dir, 420), Some(compat.clone()));
        std::fs::remove_file(&pfx).unwrap();

        std::fs::create_dir_all(&pfx).unwrap();
        assert_eq!(prefix_dir(&install_dir, 420), Some(pfx));

        // Unsafe traversal components in `install_dir` are rejected.
        assert_eq!(prefix_dir(&root.join("steamapps").join("common").join(".."), 420), None);

        let _ = std::fs::remove_dir_all(&root);
    }

    /// Reads this machine's Steam install when there is one (no assertions
    /// that depend on what's installed).
    #[test]
    #[ignore]
    fn lists_installed_tools() {
        let Some(root) = crate::find_steam_root() else { return };
        for t in compat_tools(&root) {
            println!("{} | {} | {} | runtime {:?}", t.name, t.display, t.dir.display(), t.runtime_app);
        }
        println!("default for 0: {:?}", tool_for(&root, 0).map(|t| t.name));
    }
}
