//! Runtime and compiler components for the Arabic Dad programming language.
//! This library exposes the VM and host extension API for Rust applications.

pub mod ast;
pub mod compiler;
pub mod error;
pub mod json;
pub mod lexer;
pub mod package;
pub mod parser;
pub mod prelude;
pub mod stdlib;
pub mod token;
pub mod vm;

pub use error::{DadError, DadResult};
pub use vm::{HostContext, HostFunctionDoc, HostFn, NativeFn, Value, Vm};
pub mod gui;
