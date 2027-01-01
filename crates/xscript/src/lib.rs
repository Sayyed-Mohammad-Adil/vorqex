//! **VORQEX `XScript` Language** (`vorqex-xscript`).
//!
//! Complete zero-dependency Lexer, AST, Recursive-Descent Parser, and Sandboxed Interpreter
//! for infrastructure automation and application lifecycle scripting.

pub mod ast;
pub mod interpreter;
pub mod lexer;
pub mod parser;

pub use ast::{BinOp, ConfigValue, Expr, Program, Stmt};
pub use interpreter::{DEFAULT_MAX_STEPS, ExecutionOutput, Interpreter, ScriptAction, Value};
pub use lexer::{Token, TokenKind, tokenize};
pub use parser::parse;

/// Language specification version.
pub const XSCRIPT_VERSION: &str = "1.0.0";

/// Result alias using [`XScriptError`].
pub type Result<T> = std::result::Result<T, XScriptError>;

/// Errors returned by `XScript` lexing, parsing, and sandboxed execution.
#[derive(Debug, thiserror::Error)]
pub enum XScriptError {
    /// Lexical tokenization error.
    #[error("xscript lex error at line {line}: {message}")]
    Lex {
        /// 1-indexed line number.
        line: usize,
        /// Details.
        message: String,
    },

    /// Syntax parsing error.
    #[error("xscript parse error at line {line}: {message}")]
    Parse {
        /// 1-indexed line number.
        line: usize,
        /// Details.
        message: String,
    },

    /// Runtime evaluation error.
    #[error("xscript runtime error: {0}")]
    Runtime(String),

    /// Script exceeded its sandboxed execution step budget (infinite-loop protection).
    #[error("xscript sandbox step limit exceeded (max {0} steps)")]
    StepLimitExceeded(usize),
}

/// Convenience helper that parses and evaluates `source` in a default sandboxed [`Interpreter`].
pub fn run_source(source: &str) -> Result<ExecutionOutput> {
    let program = parse(source)?;
    let mut interp = Interpreter::default();
    interp.eval_program(&program)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn executes_master_spec_xscript_example_and_event_hooks() {
        let script = r#"
project "my-application" {
    runtime: "auto"
    instances: 3
    resources {
        cpu: "2"
        memory: "2GB"
    }
    restart: true
    health_check {
        enabled: true
    }
    scaling {
        min: 2
        max: 10
        cpu: 75
    }
}

on crash {
    recover()
}

on deployment_failed {
    rollback()
}

let count = 1
while count < 3 {
    count = count + 1
}
if count == 3 {
    deploy()
}
"#;
        let program = parse(script).expect("parse master spec xscript");
        let mut interp = Interpreter::default();
        let out = interp.eval_program(&program).expect("eval xscript");

        assert!(out.projects.contains_key("my-application"));
        assert_eq!(out.actions.len(), 1);
        assert_eq!(out.actions[0].action, "deploy");

        let crash_actions = interp.trigger_event("crash").expect("trigger crash");
        assert_eq!(crash_actions.len(), 1);
        assert_eq!(crash_actions[0].action, "recover");

        let fail_actions = interp
            .trigger_event("deployment_failed")
            .expect("trigger deployment_failed");
        assert_eq!(fail_actions[0].action, "rollback");
    }

    #[test]
    fn security_sandbox_terminates_infinite_loops() {
        let program = parse("while true { log(\"spin\") }").expect("parse");
        let mut interp = Interpreter::new(100);
        let err = interp
            .eval_program(&program)
            .expect_err("infinite loop must hit step limit");
        assert!(matches!(err, XScriptError::StepLimitExceeded(100)));
    }
}
