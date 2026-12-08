//! Thin front end over `gamelib_steambridge`. No bridge logic, no environment reads, no file reads.
//!
//! `--list`             print the op names as a JSON array, sorted
//! `<op> <json-object>` run one op; result on stdout (exit 0), error on stderr (exit 2)
//! anything else        usage on stderr (exit 64)
//!
//! The one op, `verdict_parse`, reads `{ record }` (a raw `.bridge` JSON value) and prints what
//! `gamelib_steambridge::verdict::parse_bridge_verdict` makes of it, serialised, or `null` when the record fails the
//! shape. The bridge census (95-12) reads persisted verdicts through it, so it sees Rust's reading, not a second one.
//!
//! A bad argument is one fixed word on stderr (`<op>:bad-args`, `<op>:unknown-op`), never the argument or a path.

use gamelib_steambridge::verdict::parse_bridge_verdict;
use serde_json::{Map, Value};
use std::process::exit;

const USAGE: &str = "usage: gamelib-steambridge-cli --list | <op> <json-object>";

/// Every op the CLI runs, sorted.
const CLI_OPS: &[&str] = &["verdict_parse"];

/// `verdict_parse`: the one `{ record }` member, any JSON value; every other member is refused.
fn verdict_parse(args: &Map<String, Value>) -> Result<Value, String> {
    let bad = || "verdict_parse:bad-args".to_string();
    let record = match (args.len(), args.get("record")) {
        (1, Some(record)) => record,
        _ => return Err(bad()),
    };
    match parse_bridge_verdict(record) {
        Some(verdict) => serde_json::to_value(&verdict).map_err(|_| bad()),
        None => Ok(Value::Null),
    }
}

/// Runs `op` over its one argument value.
fn run(op: &str, arg: &Value) -> Result<Value, String> {
    if !CLI_OPS.contains(&op) {
        return Err(format!("{op}:unknown-op"));
    }
    let Value::Object(args) = arg else {
        return Err(format!("{op}:bad-args"));
    };
    match op {
        "verdict_parse" => verdict_parse(args),
        _ => Err(format!("{op}:unknown-op")),
    }
}

fn usage() -> ! {
    eprintln!("{USAGE}");
    exit(64)
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    match argv.as_slice() {
        [flag] if flag == "--list" => {
            let mut ops = CLI_OPS.to_vec();
            ops.sort_unstable();
            println!("{}", serde_json::to_string(&ops).unwrap_or_default());
        }
        [op, json_arg] if !op.starts_with("--") => {
            let Ok(value) = serde_json::from_str::<Value>(json_arg) else {
                usage()
            };
            match run(op, &value) {
                Ok(result) => println!("{}", serde_json::to_string(&result).unwrap_or_default()),
                Err(error) => {
                    eprintln!("{error}");
                    exit(2)
                }
            }
        }
        _ => usage(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_op_list_is_sorted() {
        let mut sorted = CLI_OPS.to_vec();
        sorted.sort_unstable();
        assert_eq!(sorted, CLI_OPS);
    }

    #[test]
    fn run_refuses_an_unknown_op_and_a_non_object() {
        assert_eq!(run("nope", &json!({})), Err("nope:unknown-op".to_string()));
        assert_eq!(
            run("verdict_parse", &json!([])),
            Err("verdict_parse:bad-args".to_string())
        );
    }
}
