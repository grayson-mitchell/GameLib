//! The list rules of the persisted queue and finished history, ported from the TS
//! `downloadmanager/finishedList.ts` and `downloadqueue.ts` (`pruneUnknownRunnerElements`). Pure:
//! nothing here reads or writes the store or logs.

use gamelib_store::json::{js_number_text, Json, Num};

use crate::element::{self, DmStatus};

/// The runners an element may name (the TS `Runner` union, what `isRunner` accepts).
pub const KNOWN_RUNNERS: [&str; 5] = ["legendary", "gog", "sideload", "nile", "steam"];

/// Whether `element` names a known runner in `params.runner`.
pub fn is_known_runner(element: &Json) -> bool {
    element::runner(element).is_some_and(|r| KNOWN_RUNNERS.contains(&r))
}

/// Records `element` in the finished history: the entry for the same `params.appName` and
/// `params.runner` is replaced in place with `status` (`abort` when there is none), otherwise the
/// element is appended with `status` as given (no `status` key for `None`).
///
/// The match is the queue's own ([`element::same_entry`]). The TS matched on `appName` alone, so a
/// download from one store overwrote another store's entry for the same app name. An element that
/// names no app or no runner matches nothing and is appended.
pub fn upsert_finished(elements: &mut Vec<Json>, mut element: Json, status: Option<DmStatus>) {
    let existing = elements
        .iter()
        .position(|e| element::same_entry(e, &element));
    match existing {
        Some(index) => {
            element::set_status(&mut element, Some(status.unwrap_or(DmStatus::Abort)));
            elements[index] = element;
        }
        None => {
            element::set_status(&mut element, status);
            elements.push(element);
        }
    }
}

/// The elements of `list` whose runner is a known store, in order (the TS `keepKnownRunnerElements`).
pub fn keep_known_runner_elements(list: &[Json]) -> Vec<Json> {
    list.iter()
        .filter(|e| is_known_runner(e))
        .cloned()
        .collect()
}

/// What [`prune_unknown_runners`] took out, per persisted key. A key with no dropped elements did
/// not change and needs no write.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pruned {
    pub queue: Vec<Json>,
    pub finished: Vec<Json>,
}

impl Pruned {
    /// The dropped elements, queue first, then finished.
    pub fn dropped(&self) -> impl Iterator<Item = &Json> {
        self.queue.iter().chain(self.finished.iter())
    }

    /// The warning the TS logs, naming every dropped element's `params.appName`; `None` when
    /// nothing was dropped.
    pub fn warning(&self) -> Option<String> {
        let names: Vec<String> = self
            .dropped()
            .map(|e| js_string(element::params(e).and_then(|p| p.get("appName"))))
            .collect();
        if names.is_empty() {
            return None;
        }
        Some(format!(
            "Dropped {} persisted download element(s) with an unknown runner: {}",
            names.len(),
            names.join(", ")
        ))
    }
}

/// Removes from `queue` and `finished` every element whose runner is not a known store (for
/// example `zoom`, written by a build that still shipped that store) and returns what it removed.
pub fn prune_unknown_runners(queue: &mut Vec<Json>, finished: &mut Vec<Json>) -> Pruned {
    Pruned {
        queue: prune(queue),
        finished: prune(finished),
    }
}

fn prune(list: &mut Vec<Json>) -> Vec<Json> {
    let (kept, dropped) = std::mem::take(list).into_iter().partition(is_known_runner);
    *list = kept;
    dropped
}

/// JS `String(value)`, for the warning text; `None` is `undefined`.
fn js_string(value: Option<&Json>) -> String {
    match value {
        None => "undefined".to_string(),
        Some(Json::Null) => "null".to_string(),
        Some(Json::Bool(b)) => b.to_string(),
        Some(Json::Str(s)) => s.clone(),
        Some(Json::Num(Num::U(n))) => js_number_text(*n as f64),
        Some(Json::Num(Num::I(n))) => js_number_text(*n as f64),
        Some(Json::Num(Num::F(n))) => js_number_text(*n),
        // `Array.prototype.toString` joins with `,` and renders null as the empty string.
        Some(Json::Arr(items)) => items
            .iter()
            .map(|item| match item {
                Json::Null => String::new(),
                other => js_string(Some(other)),
            })
            .collect::<Vec<_>>()
            .join(","),
        Some(Json::Obj(_)) => "[object Object]".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_store::json;

    fn parse(text: &str) -> Json {
        json::parse(text.as_bytes()).expect("fixture parses")
    }

    fn element(app: &str, runner: &str) -> Json {
        parse(&format!(
            r#"{{"type":"install","params":{{"appName":"{app}","runner":"{runner}"}},"addToQueueTime":1,"startTime":2,"endTime":3}}"#
        ))
    }

    fn apps(list: &[Json]) -> Vec<&str> {
        list.iter().filter_map(element::app_name).collect()
    }

    fn summary(list: &[Json]) -> Vec<String> {
        list.iter()
            .map(|e| {
                format!(
                    "{}:{}",
                    element::app_name(e).unwrap_or("?"),
                    element::status(e).map_or("none", DmStatus::as_str)
                )
            })
            .collect()
    }

    // The cases of `downloadqueueFinished.test.ts`, one for one (its C1 is a TS store-policy check).

    #[test]
    fn keeps_every_known_runner_and_drops_only_unknown_ones() {
        let list = [
            element("a", "legendary"),
            element("b", "gog"),
            element("c", "nile"),
            element("d", "steam"),
            element("e", "sideload"),
            element("f", "zoom"),
        ];
        assert_eq!(
            apps(&keep_known_runner_elements(&list)),
            ["a", "b", "c", "d", "e"]
        );
    }

    #[test]
    fn keeps_a_valid_list_and_tolerates_malformed_elements() {
        let valid = [element("d", "steam")];
        assert_eq!(keep_known_runner_elements(&valid), valid);
        let malformed = [Json::Null, parse("{}")];
        assert!(keep_known_runner_elements(&malformed).is_empty());
    }

    #[test]
    fn appends_a_steam_element_with_its_status() {
        let mut list = Vec::new();
        upsert_finished(&mut list, element("d", "steam"), Some(DmStatus::Done));
        assert_eq!(summary(&list), ["d:done"]);
    }

    #[test]
    fn replaces_the_same_app_in_place_and_keeps_the_others() {
        let mut list = Vec::new();
        upsert_finished(&mut list, element("d", "steam"), Some(DmStatus::Abort));
        upsert_finished(&mut list, element("x", "gog"), Some(DmStatus::Done));
        upsert_finished(&mut list, element("d", "steam"), Some(DmStatus::Done));
        assert_eq!(summary(&list), ["d:done", "x:done"]);
    }

    #[test]
    fn a_replacement_with_no_status_is_an_abort() {
        let mut list = Vec::new();
        upsert_finished(&mut list, element("d", "gog"), Some(DmStatus::Done));
        upsert_finished(&mut list, element("d", "gog"), None);
        assert_eq!(summary(&list), ["d:abort"]);
    }

    #[test]
    fn an_append_with_no_status_carries_no_status_key() {
        let mut stale = element("d", "gog");
        element::set_status(&mut stale, Some(DmStatus::Error));
        let mut list = Vec::new();
        upsert_finished(&mut list, stale, None);
        assert_eq!(list, [element("d", "gog")]);
    }

    #[test]
    fn the_same_app_name_in_another_store_is_another_entry() {
        let mut list = Vec::new();
        upsert_finished(&mut list, element("d", "gog"), Some(DmStatus::Done));
        upsert_finished(&mut list, element("d", "nile"), Some(DmStatus::Error));
        assert_eq!(summary(&list), ["d:done", "d:error"]);
        upsert_finished(&mut list, element("d", "gog"), Some(DmStatus::Abort));
        assert_eq!(summary(&list), ["d:abort", "d:error"]);
    }

    #[test]
    fn an_element_without_an_app_name_matches_nothing() {
        let nameless = parse(r#"{"params":{"runner":"gog"}}"#);
        let mut list = vec![nameless.clone()];
        upsert_finished(&mut list, nameless, Some(DmStatus::Done));
        assert_eq!(list.len(), 2);
    }

    #[test]
    fn prune_drops_from_both_lists_and_words_the_warning_like_the_ts() {
        let mut queue = vec![element("z1", "zoom"), element("g", "gog")];
        let mut finished = vec![
            element("s", "steam"),
            element("z2", "zoom"),
            Json::Null,
            parse(r#"{"params":{"appName":42,"runner":"zoom"}}"#),
        ];
        let pruned = prune_unknown_runners(&mut queue, &mut finished);
        assert_eq!(apps(&queue), ["g"]);
        assert_eq!(apps(&finished), ["s"]);
        assert_eq!(pruned.dropped().count(), 4);
        assert_eq!(
            pruned.warning().as_deref(),
            Some("Dropped 4 persisted download element(s) with an unknown runner: z1, z2, undefined, 42")
        );
    }

    #[test]
    fn prune_of_known_runners_drops_nothing_and_has_no_warning() {
        let mut queue = vec![element("g", "gog")];
        let mut finished = Vec::new();
        let pruned = prune_unknown_runners(&mut queue, &mut finished);
        assert_eq!(pruned, Pruned::default());
        assert_eq!(pruned.warning(), None);
        assert_eq!(queue, [element("g", "gog")]);
    }
}
