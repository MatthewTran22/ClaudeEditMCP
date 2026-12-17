//! Runs one of Claude's scripts in QuickJS, inside our program. The script can reach nothing but the
//! commands in `prelude.js`: no files, no network, no clock, no random numbers, no imports.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use editor_core::{Refused, refused};
use rquickjs::{
    CaughtError, Context, Ctx, Function, Runtime, Value as JsValue, context::EvalOptions,
    promise::MaybePromise,
};
use serde_json::{Value, json};

use crate::host::Session;

/// Time the script itself may use. Waiting for words, pictures or exports is not counted.
pub const SCRIPT_TIME: Duration = Duration::from_secs(5);
pub const MEMORY: usize = 64 * 1024 * 1024;
pub const LONGEST_SCRIPT: usize = 20_000;

const PRELUDE: &str = include_str!("prelude.js");

/// Runs the script and gives back what it returned, as plain lines.
pub fn run(
    session: &Rc<RefCell<Session>>,
    code: &str,
    abort: Arc<AtomicBool>,
) -> Result<String, Refused> {
    if code.len() > LONGEST_SCRIPT {
        return Err(refused(
            "script_too_long",
            format!(
                "The script is too long: at most {LONGEST_SCRIPT} letters. Do less per script."
            ),
        ));
    }
    let start = || -> rquickjs::Result<(Runtime, Context)> {
        let runtime = Runtime::new()?;
        runtime.set_memory_limit(MEMORY);
        runtime.set_max_stack_size(512 * 1024);
        let context = Context::full(&runtime)?;
        Ok((runtime, context))
    };
    let (runtime, context) = start().map_err(|e| refused("cannot_run", e.to_string()))?;
    let stop_at = Instant::now() + SCRIPT_TIME;
    let reason = Rc::new(Cell::new(0u8));
    let why = reason.clone();
    // Called by QuickJS every few thousand steps, so a loop that never ends is caught.
    runtime.set_interrupt_handler(Some(Box::new(move || {
        let stopped = abort.load(Ordering::Relaxed);
        let slow = Instant::now() > stop_at;
        if stopped || slow {
            why.set(if stopped { 2 } else { 1 });
        }
        stopped || slow
    })));
    // Some write the whole script as one function. Then run that function.
    let trimmed = code.trim().trim_end_matches(';');
    let is_function = [
        "async () =>",
        "async ()=>",
        "async()=>",
        "() =>",
        "()=>",
        "async function",
    ]
    .iter()
    .any(|s| trimmed.starts_with(s))
        && trimmed.ends_with('}');
    let wrapped = if is_function {
        format!("({trimmed}\n)()")
    } else {
        format!("(async()=>{{{code}\n}})()")
    };
    let answer = context.with(|ctx| {
        let attempt = || -> rquickjs::Result<String> {
            let commands = session.clone();
            let call = Function::new(ctx.clone(), move |name: String, args: String| {
                let args: Vec<Value> = serde_json::from_str(&args).unwrap_or_default();
                let result = commands.borrow_mut().call(&name, &args);
                match result {
                    Ok(v) => json!({ "ok": v }),
                    // Whatever a command failed on, nothing but our own words goes into the script.
                    Err(e) => {
                        json!({ "error": format!("{}: {}", e.code, crate::clean::for_claude(&e.code, &e.message)) })
                    }
                }
                .to_string()
            })?;
            let prelude: Function = ctx.eval_with_options(PRELUDE, named("editor"))?;
            let show: Function = prelude.call((call,))?;
            let result: MaybePromise = ctx.eval_with_options(wrapped.as_str(), named("script"))?;
            show.call((result.finish::<JsValue>()?,))
        };
        attempt().map_err(|e| explain(&ctx, e, if is_function { trimmed } else { code }))
    });
    match reason.get() {
        1 => Err(refused(
            "too_slow",
            format!(
                "The script ran for more than {} seconds and was stopped. Look for a loop that never ends, or do less per script. Nothing was changed.",
                SCRIPT_TIME.as_secs()
            ),
        )),
        2 => Err(refused(
            "stopped",
            "The person pressed Stop. Nothing was changed.",
        )),
        _ => answer,
    }
}

fn named(file: &str) -> EvalOptions {
    let mut options = EvalOptions::default();
    options.filename = Some(file.into());
    options
}

/// Says which line broke, and how to put it right.
fn explain(ctx: &Ctx, error: rquickjs::Error, code: &str) -> Refused {
    if matches!(error, rquickjs::Error::WouldBlock) {
        return refused(
            "script_waits",
            "The script waits for something that never comes. No command needs await, and there are no timers.",
        );
    }
    let (message, stack) = match CaughtError::from_error(ctx, error) {
        CaughtError::Exception(e) => {
            let kind: String = e.as_object().get("name").unwrap_or_default();
            let text = e.message().unwrap_or_default();
            let text = if kind.is_empty() || kind == "Error" {
                text
            } else {
                format!("{kind}: {text}")
            };
            (text, e.stack().unwrap_or_default())
        }
        CaughtError::Value(v) if v.is_null() => ("out of memory".into(), String::new()),
        CaughtError::Value(v) => (
            v.as_string()
                .and_then(|s| s.to_string().ok())
                .unwrap_or_else(|| "The script threw something that is not an Error.".into()),
            String::new(),
        ),
        CaughtError::Error(e) => (e.to_string(), String::new()),
    };
    let message: String = message.chars().take(2000).collect();
    let line = stack.split("script:").nth(1).and_then(|s| {
        s.split(|c: char| !c.is_ascii_digit())
            .next()?
            .parse::<usize>()
            .ok()
    });
    let place = line.map_or(String::new(), |n| {
        let n = n.clamp(1, code.lines().count().max(1));
        let text: String = code
            .lines()
            .nth(n - 1)
            .unwrap_or("")
            .trim()
            .chars()
            .take(120)
            .collect();
        format!("Line {n}: {text}\n")
    });
    let near = message
        .split(" is not defined")
        .next()
        .filter(|_| message.contains(" is not defined"))
        .and_then(|name| name.split_whitespace().last())
        .and_then(crate::commands::nearest);
    let (code_word, hint) = if message.contains("out of memory") {
        (
            "too_much_memory",
            "\nA script may use 64 MB. Keep less at once.".to_string(),
        )
    } else if message.contains("is not defined") {
        (
            "not_defined",
            match near {
                Some(sentence) => format!("\n{sentence}"),
                None => "\nThere is no network, file access or require. Use search to find the right command.".to_string(),
            },
        )
    } else if message.contains("not a function") {
        (
            "script_failed",
            "\nSomething you called is not a command, or is not what you think. items(), clips(), sounds(), history() and project() give lists: use .map, .filter, .join on them, not text methods like .split. A misspelled command name does the same. search lists the commands.".to_string(),
        )
    } else if message.contains("is not initialized") {
        (
            "not_defined",
            "\nA variable may not have the same name as a command. Rename the variable.".to_string(),
        )
    } else {
        ("script_failed", String::new())
    };
    refused(code_word, format!("{place}{message}{hint}"))
}
