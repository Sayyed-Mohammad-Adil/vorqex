//! Sandboxed `XScript` interpreter and infrastructure standard library.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::ast::{BinOp, ConfigValue, Expr, Program, Stmt};
use crate::{Result, XScriptError};

/// Default sandbox step budget preventing infinite-loop denial-of-service attacks.
pub const DEFAULT_MAX_STEPS: usize = 50_000;

/// Runtime value in `XScript`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Value {
    /// Null / unit value.
    Null,
    /// Boolean.
    Bool(bool),
    /// Number.
    Number(f64),
    /// String.
    Str(String),
}

impl Value {
    fn is_truthy(&self) -> bool {
        match self {
            Self::Null => false,
            Self::Bool(b) => *b,
            Self::Number(n) => *n != 0.0,
            Self::Str(s) => !s.is_empty(),
        }
    }
}

/// Infrastructure action recorded when `XScript` invokes stdlib calls (`deploy()`, `scale()`, etc.).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScriptAction {
    /// Action name (`deploy`, `recover`, `rollback`, `scale`, `log`).
    pub action: String,
    /// Arguments passed to the action.
    pub args: Vec<Value>,
}

/// Complete output of evaluating an `XScript` program in the sandbox.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExecutionOutput {
    /// Declarative `project` definitions parsed from the script.
    pub projects: BTreeMap<String, BTreeMap<String, ConfigValue>>,
    /// Registered `on <event>` handler names.
    pub registered_handlers: Vec<String>,
    /// Ordered infrastructure actions invoked during execution.
    pub actions: Vec<ScriptAction>,
    /// Total VM steps consumed.
    pub steps_executed: usize,
}

/// Sandboxed `XScript` interpreter with bounded execution steps and event dispatch.
pub struct Interpreter {
    max_steps: usize,
    steps: usize,
    vars: BTreeMap<String, Value>,
    functions: BTreeMap<String, (Vec<String>, Vec<Stmt>)>,
    projects: BTreeMap<String, BTreeMap<String, ConfigValue>>,
    handlers: BTreeMap<String, Vec<Stmt>>,
    actions: Vec<ScriptAction>,
}

impl Default for Interpreter {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_STEPS)
    }
}

impl Interpreter {
    /// Creates a new sandboxed [`Interpreter`] bounded to `max_steps` statements/expressions.
    #[must_use]
    pub fn new(max_steps: usize) -> Self {
        Self {
            max_steps: max_steps.max(1),
            steps: 0,
            vars: BTreeMap::new(),
            functions: BTreeMap::new(),
            projects: BTreeMap::new(),
            handlers: BTreeMap::new(),
            actions: Vec::new(),
        }
    }

    /// Executes a parsed [`Program`] and returns its [`ExecutionOutput`].
    pub fn eval_program(&mut self, program: &Program) -> Result<ExecutionOutput> {
        for stmt in &program.statements {
            let _ = self.exec_stmt(stmt)?;
        }
        Ok(self.snapshot())
    }

    /// Triggers a registered `on <event>` handler (e.g., `"crash"`, `"deployment_failed"`).
    pub fn trigger_event(&mut self, event: &str) -> Result<Vec<ScriptAction>> {
        let Some(body) = self.handlers.get(event).cloned() else {
            return Ok(Vec::new());
        };
        let before = self.actions.len();
        for stmt in &body {
            let _ = self.exec_stmt(stmt)?;
        }
        Ok(self.actions[before..].to_vec())
    }

    /// Returns a snapshot of current projects, handlers, actions, and step count.
    #[must_use]
    pub fn snapshot(&self) -> ExecutionOutput {
        ExecutionOutput {
            projects: self.projects.clone(),
            registered_handlers: self.handlers.keys().cloned().collect(),
            actions: self.actions.clone(),
            steps_executed: self.steps,
        }
    }

    fn tick(&mut self) -> Result<()> {
        self.steps = self.steps.saturating_add(1);
        if self.steps > self.max_steps {
            return Err(XScriptError::StepLimitExceeded(self.max_steps));
        }
        Ok(())
    }

    fn exec_stmt(&mut self, stmt: &Stmt) -> Result<Option<Value>> {
        self.tick()?;
        match stmt {
            Stmt::ProjectDecl { name, fields } => {
                self.projects.insert(name.clone(), fields.clone());
                Ok(None)
            }
            Stmt::EventHandler { event, body } => {
                self.handlers.insert(event.clone(), body.clone());
                Ok(None)
            }
            Stmt::Let { name, value } | Stmt::Assign { name, value } => {
                let v = self.eval_expr(value)?;
                self.vars.insert(name.clone(), v);
                Ok(None)
            }
            Stmt::FnDecl { name, params, body } => {
                self.functions
                    .insert(name.clone(), (params.clone(), body.clone()));
                Ok(None)
            }
            Stmt::If {
                cond,
                then_body,
                else_body,
            } => {
                let branch = if self.eval_expr(cond)?.is_truthy() {
                    then_body
                } else {
                    else_body
                };
                for s in branch {
                    if let Some(ret) = self.exec_stmt(s)? {
                        return Ok(Some(ret));
                    }
                }
                Ok(None)
            }
            Stmt::While { cond, body } => {
                while self.eval_expr(cond)?.is_truthy() {
                    self.tick()?;
                    for s in body {
                        if let Some(ret) = self.exec_stmt(s)? {
                            return Ok(Some(ret));
                        }
                    }
                }
                Ok(None)
            }
            Stmt::Return(expr_opt) => {
                let v = match expr_opt {
                    Some(e) => self.eval_expr(e)?,
                    None => Value::Null,
                };
                Ok(Some(v))
            }
            Stmt::ExprStmt(expr) => {
                let _ = self.eval_expr(expr)?;
                Ok(None)
            }
        }
    }

    fn eval_expr(&mut self, expr: &Expr) -> Result<Value> {
        self.tick()?;
        match expr {
            Expr::Str(s) => Ok(Value::Str(s.clone())),
            Expr::Number(n) => Ok(Value::Number(*n)),
            Expr::Bool(b) => Ok(Value::Bool(*b)),
            Expr::Ident(name) => self
                .vars
                .get(name)
                .cloned()
                .ok_or_else(|| XScriptError::Runtime(format!("undefined variable '{name}'"))),
            Expr::Call { callee, args } => {
                let mut evaluated = Vec::with_capacity(args.len());
                for a in args {
                    evaluated.push(self.eval_expr(a)?);
                }
                self.invoke_call(callee, evaluated)
            }
            Expr::Binary { left, op, right } => {
                let l = self.eval_expr(left)?;
                let r = self.eval_expr(right)?;
                eval_binary(&l, *op, &r)
            }
        }
    }

    fn invoke_call(&mut self, callee: &str, args: Vec<Value>) -> Result<Value> {
        // Built-in infrastructure standard library
        if matches!(
            callee,
            "deploy" | "recover" | "rollback" | "scale" | "restart" | "stop" | "log"
        ) {
            self.actions.push(ScriptAction {
                action: callee.to_owned(),
                args,
            });
            return Ok(Value::Bool(true));
        }

        // User-defined function
        let (params, body) = self
            .functions
            .get(callee)
            .cloned()
            .ok_or_else(|| XScriptError::Runtime(format!("unknown function '{callee}'")))?;

        let saved_vars = self.vars.clone();
        for (param, arg) in params.iter().zip(args) {
            self.vars.insert(param.clone(), arg);
        }
        let mut ret_val = Value::Null;
        for stmt in &body {
            if let Some(v) = self.exec_stmt(stmt)? {
                ret_val = v;
                break;
            }
        }
        self.vars = saved_vars;
        Ok(ret_val)
    }
}

fn eval_binary(left: &Value, op: BinOp, right: &Value) -> Result<Value> {
    match (left, right) {
        (Value::Number(a), Value::Number(b)) => Ok(match op {
            BinOp::Add => Value::Number(a + b),
            BinOp::Sub => Value::Number(a - b),
            BinOp::Mul => Value::Number(a * b),
            BinOp::Div => {
                if *b == 0.0 {
                    return Err(XScriptError::Runtime("division by zero".to_owned()));
                }
                Value::Number(a / b)
            }
            BinOp::Eq => Value::Bool((a - b).abs() < f64::EPSILON),
            BinOp::Neq => Value::Bool((a - b).abs() >= f64::EPSILON),
            BinOp::Lt => Value::Bool(a < b),
            BinOp::Lte => Value::Bool(a <= b),
            BinOp::Gt => Value::Bool(a > b),
            BinOp::Gte => Value::Bool(a >= b),
        }),
        (Value::Str(a), Value::Str(b)) if op == BinOp::Add => Ok(Value::Str(format!("{a}{b}"))),
        _ => match op {
            BinOp::Eq => Ok(Value::Bool(left == right)),
            BinOp::Neq => Ok(Value::Bool(left != right)),
            _ => Err(XScriptError::Runtime(format!(
                "invalid operands for {op:?}: {left:?} and {right:?}"
            ))),
        },
    }
}
