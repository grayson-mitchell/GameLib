//! The shell's half of the destructive-path guard (98.2-03): the one place the protected roots are built for a Rust removal,
//! move or reset.

use std::path::Path;

use gamelib_engine::config::global_settings_merged;
use gamelib_engine::ctx::EngineCtx;
use gamelib_safety::{protected_roots_for, RootInputs};
use serde_json::Value;

use crate::legendary_dispatch;

/// The protected roots over the given folders and global settings (`None` when there are none). A removal driven by a test
/// passes a temporary directory here.
///
/// Both folders come from the app's paths and `settings` is the global settings object: none of them may come from the thing
/// being removed. A setting that is absent or not text drops only its own entry.
pub(crate) fn protected_roots_from(
    user_home: &Path,
    app_folder: &Path,
    settings: Option<&Value>,
) -> Vec<String> {
    let setting = |key: &str| {
        settings
            .and_then(|settings| settings.get(key))
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    protected_roots_for(&RootInputs {
        user_home: user_home.to_path_buf(),
        app_folder: app_folder.to_path_buf(),
        default_install_path: setting("defaultInstallPath"),
        shared_wine_prefix: setting("sharedWinePrefix"),
    })
}

/// [`protected_roots_from`] over the shell's own app paths and merged global settings. It does not wait for pending settings
/// writes: a removal the renderer asks for awaits `settings_native::settings_barrier` first.
pub(crate) fn protected_roots_now(engine: &EngineCtx) -> Vec<String> {
    let facts = legendary_dispatch::settings_facts(&|key| std::env::var(key).ok());
    let settings = Value::Object(global_settings_merged(engine, &facts));
    protected_roots_from(
        &engine.paths.user_home,
        &engine.paths.app_folder,
        Some(&settings),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::legendary_dispatch::tests::launch_over;
    use gamelib_testutil::FakeHome;
    use serde_json::json;
    use std::path::PathBuf;

    /// The entries that come from the app paths alone, in the list's order, with the settings entries at `settings`.
    fn expected(home: &Path, app_folder: &Path, settings: &[&Path]) -> Vec<String> {
        let games = home.join("Games").join("GameLib");
        let prefixes = games.join("Prefixes");
        let mut folders: Vec<PathBuf> = vec![
            home.to_path_buf(),
            app_folder.to_path_buf(),
            games,
            prefixes.clone(),
            prefixes.join("default"),
            prefixes.join("shared"),
        ];
        folders.extend(settings.iter().map(|path| path.to_path_buf()));
        folders.extend(
            ["Desktop", "Documents", "Downloads", "Applications"]
                .iter()
                .map(|name| home.join(name)),
        );
        folders
            .iter()
            .map(|folder| folder.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn the_roots_are_the_full_list_in_order_over_the_given_folders() {
        let fake = FakeHome::new("safety-native-");
        let home = fake.root().join("home");
        let app_folder = fake.root().join("appdata");
        let install = fake.root().join("installs");
        let prefix = fake.root().join("prefix");
        let settings = json!({
            "defaultInstallPath": install.to_string_lossy(),
            "sharedWinePrefix": prefix.to_string_lossy(),
        });
        let roots = protected_roots_from(&home, &app_folder, Some(&settings));
        assert_eq!(roots, expected(&home, &app_folder, &[&install, &prefix]));
        assert!(roots
            .iter()
            .all(|root| Path::new(root).starts_with(fake.root())));
    }

    #[test]
    fn settings_that_are_absent_or_not_text_drop_only_their_own_entries() {
        let fake = FakeHome::new("safety-native-");
        let home = fake.root().join("home");
        let app_folder = fake.root().join("appdata");
        for settings in [
            None,
            Some(json!({})),
            Some(json!({ "defaultInstallPath": 5, "sharedWinePrefix": null })),
            Some(json!("not an object")),
        ] {
            assert_eq!(
                protected_roots_from(&home, &app_folder, settings.as_ref()),
                expected(&home, &app_folder, &[]),
                "{settings:?}"
            );
        }
    }

    #[test]
    fn the_shells_roots_read_its_app_paths_and_global_settings() {
        let fake = FakeHome::new("safety-native-");
        let launch = launch_over(fake.root());
        let paths = &launch.engine.paths;
        let install = fake.root().join("installs");
        let prefix = fake.root().join("prefix");
        std::fs::write(
            fake.root().join("config.json"),
            json!({ "version": "v0", "defaultSettings": {
                "defaultInstallPath": install.to_string_lossy(),
                "sharedWinePrefix": prefix.to_string_lossy(),
            } })
            .to_string(),
        )
        .unwrap();
        assert_eq!(
            protected_roots_now(&launch.engine),
            expected(&paths.user_home, &paths.app_folder, &[&install, &prefix])
        );
    }

    #[test]
    fn unreadable_global_settings_still_leave_every_app_path_root() {
        let fake = FakeHome::new("safety-native-");
        let launch = launch_over(fake.root());
        let paths = &launch.engine.paths;
        std::fs::write(fake.root().join("config.json"), "{ not json").unwrap();
        assert_eq!(
            protected_roots_now(&launch.engine),
            expected(&paths.user_home, &paths.app_folder, &[])
        );
    }
}
