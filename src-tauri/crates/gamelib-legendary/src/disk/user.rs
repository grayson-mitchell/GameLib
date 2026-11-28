//! Whether an Epic account is signed in: the TypeScript `LegendaryUser.isLoggedIn`, which is
//! `existsSync(<config>/user.json)`.

use crate::ctx::LegendaryPaths;

/// True when `<config>/user.json` exists (a directory of that name counts, like `existsSync`).
pub fn is_logged_in(paths: &LegendaryPaths) -> bool {
    paths.user_json.exists()
}
