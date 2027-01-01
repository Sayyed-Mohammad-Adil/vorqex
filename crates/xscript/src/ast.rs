//! Abstract Syntax Tree (AST) for `XScript`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// A parsed `XScript` program.
#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    /// Top-level statements.
    pub statements: Vec<Stmt>,
}

/// Top-level or block statement.
#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
    /// Declarative `project "name" { ... }` block.
    ProjectDecl {
        /// Project name.
        name: String,
        /// Nested declarative properties and sub-blocks.
        fields: BTreeMap<String, ConfigValue>,
    },
    /// Event hook `on <event> { ... }`.
    EventHandler {
        /// Event name (e.g., `crash`, `deployment_failed`).
        event: String,
        /// Handler body statements.
        body: Vec<Stmt>,
    },
    /// Variable binding `let x = expr`.
    Let {
        /// Variable name.
        name: String,
        /// Initializer expression.
        value: Expr,
    },
    /// Assignment `x = expr`.
    Assign {
        /// Variable name.
        name: String,
        /// New value expression.
        value: Expr,
    },
    /// Function definition `fn name(a, b) { ... }`.
    FnDecl {
        /// Function name.
        name: String,
        /// Parameter names.
        params: Vec<String>,
        /// Function body.
        body: Vec<Stmt>,
    },
    /// Conditional `if cond { ... } else { ... }`.
    If {
        /// Condition expression.
        cond: Expr,
        /// Then branch.
        then_body: Vec<Stmt>,
        /// Optional else branch.
        else_body: Vec<Stmt>,
    },
    /// Loop `while cond { ... }`.
    While {
        /// Loop condition.
        cond: Expr,
        /// Loop body.
        body: Vec<Stmt>,
    },
    /// Return statement `return expr`.
    Return(Option<Expr>),
    /// Expression statement (e.g., `deploy()`).
    ExprStmt(Expr),
}

/// Declarative value inside `project "..." { ... }` blocks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ConfigValue {
    /// String value.
    Str(String),
    /// Number value.
    Number(f64),
    /// Boolean value.
    Bool(bool),
    /// Nested block (`resources { cpu: "2" memory: "2GB" }`).
    Block(BTreeMap<String, ConfigValue>),
}

/// Binary operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    /// `+`
    Add,
    /// `-`
    Sub,
    /// `*`
    Mul,
    /// `/`
    Div,
    /// `==`
    Eq,
    /// `!=`
    Neq,
    /// `<`
    Lt,
    /// `<=`
    Lte,
    /// `>`
    Gt,
    /// `>=`
    Gte,
}

/// Expression node.
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    /// String literal.
    Str(String),
    /// Number literal.
    Number(f64),
    /// Boolean literal.
    Bool(bool),
    /// Variable lookup.
    Ident(String),
    /// Function call `name(arg1, arg2)`.
    Call {
        /// Function name.
        callee: String,
        /// Argument expressions.
        args: Vec<Expr>,
    },
    /// Binary operation.
    Binary {
        /// Left operand.
        left: Box<Expr>,
        /// Operator.
        op: BinOp,
        /// Right operand.
        right: Box<Expr>,
    },
}
