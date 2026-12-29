use crate::compiler::Compiler;
use crate::error::DadResult;
use crate::lexer::Lexer;
use crate::parser::Parser;
use crate::vm::Vm;

const SOURCE: &str = include_str!("../lib/prelude.dad");

pub fn install(vm: &mut Vm) -> DadResult<()> {
    let tokens = Lexer::new(SOURCE).scan()?;
    let mut parser = Parser::new(tokens);
    let ast = parser.parse()?;
    let chunk = Compiler::new().compile(&ast)?;
    vm.execute(&chunk)?;
    Ok(())
}
