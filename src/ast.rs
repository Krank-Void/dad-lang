#[derive(Debug, Clone)]
pub enum Expr {
    Literal(Literal), Variable(String), Assign(String, Box<Expr>),
    Binary(Box<Expr>, String, Box<Expr>), Unary(String, Box<Expr>),
    Call(Box<Expr>, Vec<Expr>), Index(Box<Expr>, Box<Expr>),
    SetIndex(Box<Expr>, Box<Expr>, Box<Expr>), Array(Vec<Expr>), Map(Vec<(String, Expr)>),
    FnExpr { params: Vec<String>, body: Vec<Stmt>, line: usize },
}
#[derive(Debug, Clone)]
pub enum Literal { Number(f64), String(String), Bool(bool), Null }
#[derive(Debug, Clone)]
pub enum Stmt {
    Var { name: String, value: Expr, constant: bool },
    Function { name: String, params: Vec<String>, body: Vec<Stmt>, line: usize },
    Block(Vec<Stmt>),
    If { condition: Expr, then_branch: Box<Stmt>, else_branch: Option<Box<Stmt>> },
    While { condition: Expr, body: Box<Stmt> },
    For { name: String, iterable: Expr, body: Box<Stmt> },
    TryCatch { body: Box<Stmt>, error_name: String, handler: Box<Stmt> },
    Throw(Expr), Break, Continue, Return(Option<Expr>), Import(String), Expr(Expr),
}
